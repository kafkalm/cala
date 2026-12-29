import {uiText} from '../i18n';
import { pairedStorageScope, nativeMobile } from './host'
import type { SessionRequestData } from '../shared/session/SessionRequest'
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
      const open = indexedDB.open('cala.mobile.' + scope, 3)
      open.onupgradeneeded = ({ oldVersion }) => {
        const db = open.result, tx = open.transaction!
        if (oldVersion < 2) {
          if (!db.objectStoreNames.contains('workspace')) db.createObjectStore('workspace')
          db.createObjectStore('entries', { keyPath: ['task', 'id'] })
          db.createObjectStore('inventory', { keyPath: ['task', 'id'] })
          if (db.objectStoreNames.contains('pages')) db.deleteObjectStore('pages')
          tx.objectStore('workspace').put(0, 'size')
        }
        // Session pages use the existing [task, id] primary key.
        if (oldVersion === 2) tx.objectStore('entries').deleteIndex('task')
        tx.objectStore('inventory').createIndex('oldest', ['at', 'task', 'id'])
        // V2 tracked every visit forever. This hint can be rebuilt on demand.
        tx.objectStore('workspace').delete('visits')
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
    const done = committed(tx), meta = tx.objectStore('workspace')
    const size = (await read<number>(meta.get('size'))) || 0
    const release = Math.max(4 * 1024 * 1024, Math.floor(size / 8))
    meta.put(await trim(tx, size, Math.max(0, size - release), undefined), 'size')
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
const batchSize = 512
const recentLimit = 200

// Walk the index in bounded pages, including when thousands of items were
// written in the same millisecond. Keep the byte counter and removals atomic.
async function trim(tx: IDBTransaction, total: number, limit: number, current: string | undefined) {
  const meta = tx.objectStore('workspace'), entries = tx.objectStore('entries')
  const inventory = tx.objectStore('inventory'), oldest = inventory.index('oldest')
  const recent = new Set(await read<string[] | undefined>(meta.get('visits')))
  if (current) recent.add(current)
  for (const pass of ['details', 'cold', 'recent'] as const) {
    let range: IDBKeyRange | undefined
    while (total > limit) {
      const items = await read<Item[]>(oldest.getAll(range, batchSize))
      for (const item of items) {
        if (total <= limit) break
        const key = [item.task, item.id]
        if (pass === 'details') {
          if (!item.detail) continue
          // At the OS quota even a replacement write can fail. Free space
          // by deleting reloadable output before retrying the failed write.
          if (current) {
            const row = await read(entries.get(key))
            const event = summarized(row.event), bytes = byteCount(event)
            entries.put({ ...row, event })
            inventory.put({ ...item, detail: false, bytes })
            total -= item.bytes - bytes
            continue
          }
        } else if (pass === 'cold' && recent.has(item.task)) continue
        entries.delete(key)
        inventory.delete(key)
        meta.delete('history.' + item.task)
        total -= item.bytes
      }
      if (items.length < batchSize) break
      const last = items[items.length-1]
      range = IDBKeyRange.lowerBound([last.at, last.task, last.id], true)
    }
    if (total <= limit) break
  }
  return Math.max(0, total)
}
async function touchSession(task: string, scope: string | undefined) {
  const db = await connection(scope)
  if (!db) return
  const tx = db.transaction('workspace', 'readwrite'), meta = tx.objectStore('workspace')
  const done = committed(tx)
  const visits = await read<string[] | undefined>(meta.get('visits')) ?? []
  if (visits[0] === task) return done
  const next = [task, ...visits.filter(id => id !== task)]
  const evicted = next.splice(recentLimit)
  meta.put(next, 'visits')
  for (const id of evicted) meta.delete('requests.' + id)
  await done
  if (offlineScope() === scope)
    for (const id of evicted) localStorage.removeItem(scopedKey('reading.' + id))
}
async function clearHistory(task: string, scope: string | undefined) {
  const db = await connection(scope)
  if (!db) return
  const tx = db.transaction(['workspace', 'entries', 'inventory'], 'readwrite'), done = committed(tx)
  const range = IDBKeyRange.bound([task, 0], [task, Number.MAX_SAFE_INTEGER])
  const inventory = tx.objectStore('inventory'), meta = tx.objectStore('workspace')
  let size = (await read<number>(meta.get('size'))) || 0
  // Drain a page at a time even for a reset of a very long session.
  for (;;) {
    const page = await read<Item[]>(inventory.getAll(range, batchSize))
    for (const item of page) size -= item.bytes
    if (page.length < batchSize) break
    inventory.delete(IDBKeyRange.bound([task,0],[task,page[page.length-1].id]))
  }
  inventory.delete(range)
  tx.objectStore('entries').delete(range)
  meta.delete('history.' + task)
  meta.put(Math.max(0, size), 'size')
  await done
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
    if (checkpoint) meta.put(checkpoint, 'history.' + task)
    if (total > budget) total = await trim(tx, total, target, task)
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
      ...pick(t, ['id', 'title', 'topic_id', 'status', 'orchestrate', 'orchestration_id', 'parent_task_id', 'race_state', 'attention', 'timing', 'usage']),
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

// The visible session owns its loaded pages. Only paired iOS clients persist
// pages between visits. New clients never request the host-wide event stream.
export function sessionHistory(
  task: string,
  api: <T>(op: string, args?: unknown) => Promise<T>,
  show: (rows: SessionEvent[]) => void,
  alive: () => boolean,
  hasEarlier: (value: boolean) => void = () => {},
  anchorEvent?: number,
  hasLater: (value: boolean) => void = () => {},
  cacheKey = task,
  atBottom: () => boolean = () => true) {
  const scope = offlineScope()
  let rows: SessionEvent[] = []
  let cursor = 0,
    before = 0,
    older = false,
    laterBoundary: number | undefined,
    started = false,
    resume = false,
    generation = 0,
    legacy = false
  function merge(events: SessionEvent[]) {
    if (!events.length || !alive()) return
    // Most pages append/prepend without overlapping. Only detailed reloads
    // or cached pages that overlap a network page need replacement by ID.
    if (!rows.length || rows.at(-1)!.id < events[0].id) rows = rows.concat(events)
    else if (events.at(-1)!.id < rows[0].id) rows = events.concat(rows)
    else {
      const byId = new Map(rows.map(row => [row.id, row]))
      for (const row of events) byId.set(row.id, row)
      rows = [...byId.values()].sort((a,b) => a.id - b.id)
    }
    show(rows)
  }
  type Batch = {
    events: SessionEvent[]
    next_cursor: number
    task_id?: string
    reset?: boolean
    rebased?: boolean
    requests?: SessionRequestData[]
  }
  async function accept(batch: Batch, saveCursor = false, display = true) {
    const matching = batch.events.filter((e) => e.task_id === task)
    if (!alive()) return
    if (display) merge(matching)
    if (!scope) return
    await savePage(
      cacheKey,
      matching,
      scope,
      saveCursor ? { cursor: batch.next_cursor, before, older, legacy } : undefined).catch(() => {})
  }
  return {
    async hydrate() {
      if (!scope) return
      // First visits also participate, even before their first event arrives.
      void touchSession(cacheKey, scope).catch(() => {})
      const [saved, checkpoint] = await Promise.all([
        (anchorEvent ? Promise.all([
          cachedWindow(cacheKey, anchorEvent + 1),
          cachedWindow(cacheKey, anchorEvent, true),
        ]).then(pages => pages.flat()) : cachedWindow(cacheKey)).catch(() => []),
        readWorkspace<{ cursor: number; legacy: boolean; before: number; older: boolean }>(
          'history.' + cacheKey).catch(() => undefined),
      ])
      if (!alive() || !saved.length) return
      hasEarlier(saved.length >= 100 || Boolean(checkpoint?.older))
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
        resume = !anchorEvent && !legacy
        started = true
        hasEarlier(older)
      }
    },
    async refresh(onRequests?: (items: SessionRequestData[]) => void): Promise<void> {
      if (!alive()) return
      // One request carries both the first event page and the live approvals.
      // Backfill and detail reads must never overwrite newer approval state.
      async function current(query: {after?: number; tail?: boolean; resume?: boolean}) {
        const batch = await api<Batch>('events', {
          task_id: task, ...query, ...(onRequests ? {requests: true} : {})
        })
        if (alive() && onRequests && batch.requests && batch.task_id === task)
          onRequests(batch.requests)
        onRequests = undefined
        return batch
      }
      if (!started) {
        const batch = await current({ tail: true })
        if (!alive()) return
        // Without a valid checkpoint the offline preview may have gaps.
        // The first authoritative page replaces it, including on host changes.
        generation++
        rows = []
        if (!batch.events.length) show(rows)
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
            const end = following.events.at(-1)?.id ?? anchorEvent
            if (end < cursor) {
              laterBoundary = end
              hasLater(true)
            }
            // Publish both sides together. Otherwise the anchor briefly looks
            // like the end of the session while iOS persists the first page.
            await accept({ ...following, events: preceding.events.concat(following.events) })
          }
        }
        await accept(batch, true, laterBoundary === undefined)
        started = true
        // A native tail is already current. A legacy host returns its first page.
        if (!legacy || batch.events.length < 500) return
      }
      let more = true
      while (more && alive()) {
        const version = generation
        const batch = await current({ after: cursor, ...(resume && atBottom() ? {resume: true} : {}) })
        if (!alive() || generation !== version) return
        if (batch.rebased) {
          // A scroll during the round trip takes priority. Continue from
          // the original cursor instead of replacing what is being read.
          const follow = resume && atBottom()
          resume = false
          if (!follow) continue
          generation++
          rows = []
          before = batch.events[0].id
          older = true
          hasEarlier(true)
          cursor = batch.next_cursor
          await accept(batch, true)
          return
        }
        resume = false
        if (batch.reset) {
          generation++
          await clearHistory(cacheKey, scope)
          if (!alive()) return
          laterBoundary = undefined
          hasLater(false)
          rows = []
          show(rows)
          started = false
          return this.refresh()
        }
        if ((batch.task_id !== task) !== legacy) {
          started = false
          return this.refresh()
        }
        if (batch.events.length) await accept(batch, true, laterBoundary === undefined)
        if (generation !== version) return
        cursor = batch.next_cursor
        more = batch.events.length === (legacy ? 500 : 100)
      }
    },
    async detail(id: number) {
      if (!alive()) return
      const version = generation
      const batch = await api<Batch>('events', { task_id: task, after: id - 1 })
      const event = batch.events.find((e) => e.task_id === task && e.id === id)
      if (event && alive() && generation === version) merge([event])
    },
    async latest() {
      if (laterBoundary === undefined || !alive()) return
      const version = generation
      const batch = await api<Batch>('events', { task_id: task, tail: true })
      if (!alive() || version !== generation || laterBoundary === undefined) return
      // Discard the disconnected window and invalidate pending page reads.
      generation++
      laterBoundary = undefined
      rows = []
      cursor = batch.next_cursor
      before = batch.events[0]?.id || 0
      older = batch.events.length === 100
      hasEarlier(older)
      hasLater(false)
      if (!batch.events.length) show(rows)
      await accept(batch, true)
    },
    async later() {
      if (laterBoundary === undefined || !alive()) return
      const boundary = laterBoundary, version = generation
      try {
        const batch = await api<Batch>('events', { task_id: task, after: boundary })
        if (!alive() || generation !== version || laterBoundary !== boundary) return
        await accept(batch)
        if (!alive() || generation !== version || laterBoundary !== boundary) return
        if (batch.events.length === (legacy ? 500 : 100)) {
          laterBoundary = batch.next_cursor
        } else {
          cursor = Math.max(cursor, batch.next_cursor)
          laterBoundary = undefined
          hasLater(false)
        }
      } catch (error) {
        const local = await cachedWindow(cacheKey, boundary, true).catch(() => [])
        if (!alive() || generation !== version || laterBoundary !== boundary) return
        if (!local.length) throw error
        merge(local)
        laterBoundary = local[local.length - 1].id
      }
    },
    async earlier() {
      if (!older || !alive()) return
      resume = false
      older = false
      const boundary = before, version = generation
      if (legacy) {
        const local = await cachedWindow(cacheKey, boundary).catch(() => [])
        if (!alive() || generation !== version) return
        merge(local)
        before = local[0]?.id || 0
        older = local.length === 100
        hasEarlier(older)
        return
      }
      try {
        const batch = await api<Batch>('events', { task_id: task, before: boundary })
        if (!alive() || generation !== version) return
        // Rendering an expanded partial turn may immediately request the next page.
        before = batch.events[0]?.id || 0
        older = batch.events.length === 100
        hasEarlier(older)
        await accept(batch)
        if (!alive() || generation !== version) return
        if (scope)
          await saveWorkspace('history.' + cacheKey, { cursor, legacy, before, older }, scope).catch(() => {})
      } catch (error) {
        const local = await cachedWindow(cacheKey, boundary).catch(() => [])
        if (!alive() || generation !== version) return
        merge(local)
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
