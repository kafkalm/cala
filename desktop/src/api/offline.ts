import {uiText} from '../i18n';
import { pairedStorageScope, nativeMobile } from './host'
import type { SessionEvent } from '../shared/session/transcript'

// Only a paired native host has a persistent offline store. Read it again after pairing.
export function offlineScope() { return nativeMobile?.scope }

export function offlineDrafts() { return offlineScope() ? localStorage : undefined }

export function scopedKey(key: string) {
  const scope = pairedStorageScope()
  return scope ? 'cala.mobile.' + scope + '.' + key : key
}
const connections = new Map<string, Promise<IDBDatabase>>()
function database(scope: string) {
  let pending = connections.get(scope)
  if (!pending) {
    pending = new Promise<IDBDatabase>((resolve, reject) => {
      const open = indexedDB.open('cala.mobile.' + scope, 2)
      open.onupgradeneeded = () => {
        if (!open.result.objectStoreNames.contains('workspace')) open.result.createObjectStore('workspace')
        const entries = open.result.createObjectStore('entries', { keyPath: ['task', 'id'] })
        entries.createIndex('task', 'task')
        open.result.createObjectStore('inventory', { keyPath: ['task', 'id'] })
        if (open.result.objectStoreNames.contains('pages')) open.result.deleteObjectStore('pages')
        open.transaction!.objectStore('workspace').put(0, 'size')
      }
      open.onsuccess = () => {
        const db = open.result
        db.onversionchange = () => {
          db.close()
          connections.delete(scope)
        }
        resolve(db)
      }
      open.onerror = () => reject(open.error)
    })
    connections.set(scope, pending)
    pending.catch(() => connections.delete(scope))
  }
  return pending
}
function read<T>(request: IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}
function committed(tx: IDBTransaction) {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(tx.error || Error(uiText('cacheWriteAborted')))
  })
}
async function connection(scope: string | undefined) {
  if (!scope || offlineScope() !== scope) return
  const db = await database(scope)
  if (offlineScope() === scope) return db
}
export async function readWorkspace<T>(key: string) {
  const db = await connection(offlineScope())
  if (!db) return
  return read<T | undefined>(db.transaction('workspace').objectStore('workspace').get(key))
}
async function withDiskRecovery(db: IDBDatabase, write: () => Promise<void>) {
  try {
    await write()
  } catch (error) {
    if (!(error instanceof DOMException) || error.name !== 'QuotaExceededError') throw error
    const tx = db.transaction(['entries', 'inventory', 'workspace'], 'readwrite')
    const done = committed(tx),
      meta = tx.objectStore('workspace'),
      inventory = tx.objectStore('inventory')
    const items = await read<Item[]>(inventory.getAll())
    let size = (await read<number>(meta.get('size'))) || 0
    const release = Math.max(4 * 1024 * 1024, Math.floor(size / 8))
    let freed = 0
    for (const item of items.sort((a, b) => Number(b.detail) - Number(a.detail) || a.at - b.at)) {
      const key = [item.task, item.id]
      tx.objectStore('entries').delete(key)
      inventory.delete(key)
      freed += item.bytes
      if (freed >= release) break
    }
    meta.put(Math.max(0, size - freed), 'size')
    await done
    await write()
  }
}
export async function saveWorkspace(key: string, value: unknown, scope: string | undefined) {
  const db = await connection(scope)
  if (!db) return
  await withDiskRecovery(db, async () => {
    const tx = db.transaction('workspace', 'readwrite')
    tx.objectStore('workspace').put(value, key)
    await committed(tx)
  })
}
type Item = { task: string; id: number; bytes: number; at: number; detail: boolean }
const budget = 256 * 1024 * 1024,
  target = 224 * 1024 * 1024
const byteCount = (value: unknown) => new Blob([JSON.stringify(value)]).size
function withoutBinary(event: SessionEvent): SessionEvent {
  return JSON.parse(
    JSON.stringify(event, function (this: Record<string, unknown>, key, value) {
      if (typeof value !== 'string') return value
      const imageData =
        key === 'data' &&
        (this.type === 'image' || this.type === 'base64' || typeof this.mimeType === 'string')
      const generated = key === 'result' && this.type === 'imageGeneration'
      const embedded = ['src', 'url'].includes(key) && value.startsWith('data:')
      return imageData || generated || embedded || key === 'blob' ? '' : value
    }))
}
function summarized(event: SessionEvent): SessionEvent {
  return {
    ...event,
    cacheDetail: true,
    payload: JSON.parse(
      JSON.stringify(event.payload ?? {}, (_key, value) =>
        typeof value === 'string' && value.length > 300 ? value.slice(0, 300) + '…' : value)),
  }
}
function isDetail(event: SessionEvent) {
  const params = event.payload?.params
  return (
    event.kind === 'agent.frame' &&
    (/commandExecution|fileChange|toolCall|diff/i.test(
      [event.payload.method, params?.item?.type].join(' ')) ||
      params?.event?.message?.content?.some?.((c: any) => c.type === 'tool_result'))
  )
}
async function touchSession(task: string, scope: string | undefined) {
  const db = await connection(scope)
  if (!db) return
  const tx = db.transaction('workspace', 'readwrite'),
    meta = tx.objectStore('workspace')
  const done = committed(tx),
    visits = (await read(meta.get('visits'))) || {}
  visits[task] = Date.now()
  meta.put(visits, 'visits')
  await done
}
async function clearHistory(task: string, scope: string | undefined) {
  const db = await connection(scope)
  if (!db) return
  const tx = db.transaction(['workspace', 'entries', 'inventory'], 'readwrite'),
    done = committed(tx)
  const range = IDBKeyRange.bound([task, 0], [task, Number.MAX_SAFE_INTEGER])
  const inventory = tx.objectStore('inventory'),
    meta = tx.objectStore('workspace')
  const [items, size] = await Promise.all([
    read<Item[]>(inventory.getAll(range)),
    read<number>(meta.get('size')),
  ])
  inventory.delete(range)
  tx.objectStore('entries').delete(range)
  meta.delete('history.' + task)
  meta.put(Math.max(0, (size || 0) - items.reduce((n, item) => n + item.bytes, 0)), 'size')
  await done
}
export async function storedHistory(task: string) {
  const db = await connection(offlineScope())
  if (!db) return []
  const entries = await read<{ event: SessionEvent }[]>(
    db.transaction('entries').objectStore('entries').index('task').getAll(task))
  return entries.map((row) => row.event)
}
async function cachedWindow(task: string, before = Number.MAX_SAFE_INTEGER, forward = false) {
  const db = await connection(offlineScope())
  if (!db) return []
  const range = IDBKeyRange.bound(
    [task, forward ? before : 0],
    [task, forward ? Number.MAX_SAFE_INTEGER : before],
    forward,
    !forward)
  const tx = db.transaction('entries')
  return new Promise<SessionEvent[]>((resolve, reject) => {
    const result: SessionEvent[] = []
    const request = tx.objectStore('entries').openCursor(range, forward ? 'next' : 'prev')
    request.onerror = () => reject(request.error)
    request.onsuccess = () => {
      const cursor = request.result
      if (!cursor || result.length === 100) {
        resolve(forward ? result : result.reverse())
        return
      }
      result.push(cursor.value.event)
      cursor.continue()
    }
  })
}
export async function savePage(
  task: string,
  events: SessionEvent[],
  scope: string | undefined,
  checkpoint?: { cursor: number; legacy: boolean; before: number; older: boolean }) {
  const db = await connection(scope)
  if (!db || (!events.length && !checkpoint)) return
  await withDiskRecovery(db, async () => {
    const tx = db.transaction(['entries', 'inventory', 'workspace'], 'readwrite')
    const entries = tx.objectStore('entries'),
      inventory = tx.objectStore('inventory'),
      meta = tx.objectStore('workspace')
    const done = committed(tx)
    const keys = events.map((e) => [task, e.id])
    const previous = await Promise.all([
      read<number | undefined>(meta.get('size')),
      ...keys.map((key) => read<Item | undefined>(inventory.get(key)).then((item) => item?.bytes)),
    ])
    let total = previous[0] || 0
    const at = Date.now()
    events.forEach((raw, i) => {
      let event = withoutBinary(raw),
        bytes = byteCount(event)
      const detail = isDetail(event)
      if (detail && bytes > budget - target) {
        event = summarized(event)
        bytes = byteCount(event)
      }
      const item: Item = { task, id: event.id, bytes, at, detail: detail && bytes > 1024 }
      entries.put({ task, id: event.id, event })
      inventory.put(item)
      total += bytes - (previous[i + 1] || 0)
    })
    if (total > budget) {
      const items = await read<Item[]>(inventory.getAll())
      const visits = (await read<Record<string, number> | undefined>(meta.get('visits'))) || {}
      const inCurrentPage = (item: Item) => item.task === task && item.at === at
      const order = items.sort((a, b) => Number(inCurrentPage(a)) - Number(inCurrentPage(b))
        || (visits[a.task] || a.at) - (visits[b.task] || b.at) || a.id - b.id)
      // Drop reloadable output before messages, including output in the active Session.
      for (const item of order) {
        if (total <= target) break
        if (!item.detail) continue
        const key = [item.task, item.id],
          row = await read(entries.get(key))
        const event = summarized(row.event),
          bytes = byteCount(event)
        entries.put({ ...row, event })
        inventory.put({ ...item, detail: false, bytes })
        total -= item.bytes - bytes
        item.bytes = bytes
      }
      for (const item of order) {
        if (total <= target) break
        const key = [item.task, item.id]
        entries.delete(key)
        inventory.delete(key)
        total -= item.bytes
      }
    }
    if (checkpoint) meta.put(checkpoint, 'history.' + task)
    meta.put(total, 'size')
    await done
  })
}

type RecordData = Record<string, any>
const pick = (row: RecordData, keys: string[]) =>
  Object.fromEntries(keys.filter((k) => row[k] !== undefined).map((k) => [k, row[k]]))
export function projectSnapshot(s: RecordData) {
  return {
    snapshot_at: Date.now(),
    projects: s.projects.map((p: RecordData) =>
      pick(p, ['id', 'name', 'icon', 'hostId', 'deviceName', 'space_id', 'default_agent', 'radar_pending', 'card_extensions', 'card_extension_zones']),
    ),
    topics: s.topics.map((t: RecordData) =>
      pick(t, ['id', 'title', 'project_id', 'status', 'git', 'races', 'orchestrate', 'device', 'timing', 'usage']),
    ),
    tasks: s.tasks.map((t: RecordData) => ({
      ...pick(t, ['id', 'title', 'topic_id', 'status', 'orchestrate', 'orchestration_id', 'race_state', 'attention', 'timing', 'usage']),
      session: pick(t.session || {}, ['agent', 'model', 'native_session_id', 'context_usage']),
    })),
    requests: (s.requests || [])
      .filter((r: RecordData) => r.interaction)
      .map((r: RecordData) => ({
        ...pick(r, ['id', 'task_id', 'status']),
        interaction:
          r.interaction.kind === 'question'
            ? { kind: 'question', questions: [{ text: r.interaction.questions?.[0]?.text?.slice(0, 300) }] }
            : {
                kind: 'approval',
                detail: {
                  reason: String(
                    r.interaction.detail?.reason || r.interaction.detail?.toolCall?.title || '').slice(0, 300),
                },
              },
      })),
  }
}

export function offlineHistory(
  task: string,
  api: <T>(op: string, args?: unknown) => Promise<T>,
  show: (rows: SessionEvent[]) => void,
  alive: () => boolean,
  hasEarlier: (value: boolean) => void = () => {},
  anchorEvent?: number,
  hasLater: (value: boolean) => void = () => {},
  cacheKey = task) {
  const scope = offlineScope()
  const rows = new Map<number, SessionEvent>()
  let cursor = 0,
    before = 0,
    older = false,
    laterBoundary: number | undefined,
    started = false,
    legacy = false
  function merge(events: SessionEvent[]) {
    for (const row of events) rows.set(row.id, row)
    if (events.length && alive()) show([...rows.values()].sort((a, b) => a.id - b.id))
  }
  type Batch = { events: SessionEvent[]; next_cursor: number; task_id?: string; reset?: boolean }
  async function accept(batch: Batch, saveCursor = false, display = true) {
    const matching = batch.events.filter((e) => e.task_id === task)
    if (!alive()) return
    if (display) merge(matching)
    await savePage(
      cacheKey,
      matching,
      scope,
      saveCursor ? { cursor: batch.next_cursor, before, older, legacy } : undefined).catch(() => {})
  }
  return {
    async hydrate() {
      const [saved, checkpoint] = await Promise.all([
        (anchorEvent ? Promise.all([
          cachedWindow(cacheKey, anchorEvent + 1),
          cachedWindow(cacheKey, anchorEvent, true),
        ]).then(pages => pages.flat()) : cachedWindow(cacheKey)).catch(() => []),
        readWorkspace<{ cursor: number; legacy: boolean; before: number; older: boolean }>(
          'history.' + cacheKey).catch(() => undefined),
      ])
      if (!alive() || !saved.length) return
      void touchSession(cacheKey, scope).catch(() => {})
      merge(saved)
      if (anchorEvent && !saved.some(row => row.id === anchorEvent)) return
      if (checkpoint) {
        cursor = checkpoint.cursor
        if (anchorEvent && saved[saved.length - 1].id < cursor) {
          laterBoundary = saved[saved.length - 1].id
          hasLater(true)
        }
        before = saved[0].id
        older = saved.length >= 100 || checkpoint.older
        legacy = checkpoint.legacy
        started = true
        hasEarlier(older)
      }
    },
    async refresh(): Promise<void> {
      if (!alive()) return
      if (!started) {
        const batch = await api<Batch>('events', { task_id: task, tail: true })
        if (!alive()) return
        legacy = batch.task_id !== task
        cursor = batch.next_cursor
        before = batch.events[0]?.id || 0
        older = !legacy && batch.events.length === 100
        hasEarlier(older)
        const backToAnchor = !legacy && anchorEvent && anchorEvent < before
        if (backToAnchor) {
          const [preceding, following] = await Promise.all([
            api<Batch>('events', {task_id: task, before: anchorEvent + 1}),
            api<Batch>('events', {task_id: task, after: anchorEvent}),
          ])
          if (!alive()) return
          if (preceding.events.some(row => row.id === anchorEvent && row.task_id === task)) {
            before = preceding.events[0].id
            older = preceding.events.length === 100
            hasEarlier(older)
            await accept(preceding)
            await accept(following)
            const end = following.events.at(-1)?.id ?? anchorEvent
            if (end < cursor) {
              laterBoundary = end
              hasLater(true)
            }
          }
        }
        await accept(batch, true, laterBoundary === undefined)
        started = true
      }
      let more = true
      while (more && alive()) {
        const batch = await api<Batch>('events', { task_id: task, after: cursor })
        if (batch.reset) {
          await clearHistory(cacheKey, scope)
          if (!alive()) return
          laterBoundary = undefined
          hasLater(false)
          rows.clear()
          show([])
          started = false
          return this.refresh()
        }
        if ((batch.task_id !== task) !== legacy) {
          started = false
          return this.refresh()
        }
        if (batch.events.length) await accept(batch, true, laterBoundary === undefined)
        cursor = batch.next_cursor
        more = batch.events.length === (legacy ? 500 : 100)
      }
    },
    async detail(id: number) {
      if (!alive()) return
      const batch = await api<Batch>('events', { task_id: task, after: id - 1 })
      const event = batch.events.find((e) => e.task_id === task && e.id === id)
      if (event && alive()) merge([event])
    },
    async later() {
      if (laterBoundary === undefined || !alive()) return
      const boundary = laterBoundary
      try {
        const batch = await api<Batch>('events', { task_id: task, after: boundary })
        if (!alive() || laterBoundary !== boundary) return
        await accept(batch)
        if (batch.events.length === (legacy ? 500 : 100)) {
          laterBoundary = batch.next_cursor
        } else {
          cursor = Math.max(cursor, batch.next_cursor)
          laterBoundary = undefined
          hasLater(false)
        }
      } catch (error) {
        const local = await cachedWindow(cacheKey, boundary, true).catch(() => [])
        if (!alive() || laterBoundary !== boundary) return
        if (!local.length) throw error
        merge(local)
        laterBoundary = local[local.length - 1].id
      }
    },
    async earlier() {
      if (!older || !alive()) return
      older = false
      const boundary = before
      const local = await cachedWindow(cacheKey, boundary).catch(() => [])
      if (!alive()) return
      merge(local)
      if (legacy) {
        before = local[0]?.id || 0
        older = local.length === 100
        hasEarlier(older)
        return
      }
      try {
        const batch = await api<Batch>('events', { task_id: task, before: boundary })
        await accept(batch)
        before = batch.events[0]?.id || 0
        older = batch.events.length === 100
        hasEarlier(older)
        if (alive())
          await saveWorkspace('history.' + cacheKey, { cursor, legacy, before, older }, scope).catch(() => {})
      } catch (error) {
        if (local.length) {
          before = local[0].id
          older = true
          hasEarlier(older)
          return
        }
        older = true
        throw error
      }
    },
  }
}
