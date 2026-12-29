import type { WorkspaceApi } from './workspace';
import { type CoreSnapshot, pairedSnapshot, workspaceKey, workspaceRef } from './workspaceSnapshot';
import { nativeMobile, pairedStorageScope } from './host';
import { scopedKey } from './offline';
import { operations as routes } from '../../workspace-routes.cjs';
import { uiText } from '../i18n';

type Node = { host_id: string; name: string; available: boolean; via?: string; paired?: boolean };
type Directory = Node & { personal: boolean; phone?: boolean; default_host?: string; targets: Node[] };
type Args = Record<string, any>;
type Cursor = Record<string, number>;

let current: Directory | undefined;
let loading: Promise<Directory | undefined> | undefined;
let scope = '';
let expires = 0;
const contacted = new Set<string>();

// The phone pins the Core that accepts writes. The timeline spans all
// authorized computers, independently of this choice and the current gateway.
const botListeners = new Set<() => void>();
export function subscribeBotHost(listener: () => void) {
  botListeners.add(listener);
  return () => { botListeners.delete(listener); };
}
export function phoneBotHost() {
  return nativeMobile?.scope ? localStorage.getItem(scopedKey('bot.host')) || '' : '';
}
export function selectBotHost(id: string) {
  const node = current?.targets.find((t) => t.host_id === id);
  if (!current?.phone || !node || !nativeMobile?.scope) return;
  localStorage.setItem(scopedKey('bot.host'), id);
  localStorage.setItem(scopedKey('bot.name'), node.name || id);
  for (const notify of botListeners) notify();
}
export function botDevices(): Node[] {
  const nodes = current?.targets ?? [];
  const id = phoneBotHost();
  if (!id || nodes.some((t) => t.host_id === id)) return nodes;
  return [{ host_id: id, name: localStorage.getItem(scopedKey('bot.name')) || id, available: false }, ...nodes];
}

export function invalidateDirectory() {
  loading = undefined;
  expires = 0;
}

export function meshTarget(host: string) {
  return current?.targets.some((t) => t.host_id === host && t.available) ?? false;
}
const computers = (d: Directory) => d.phone ? d.targets : [d, ...d.targets];
export const defaultHost = () => current?.default_host ?? '';
export const entryName = () => current?.name;
export const meshDevices = () => current?.phone ? current.targets : [
  {host_id: '', name: entryName() || uiText('executionDevice'), available: current?.available !== false},
  ...(current?.targets ?? []),
];
export function ownerOf(ref?: string) {
  const pos = ref?.indexOf('~') ?? -1;
  return pos > 0 ? ref!.slice(0, pos) : '';
}
const native = (ref: string) => (ownerOf(ref) ? ref.slice(ref.indexOf('~') + 1) : ref);
export function offlineOwner(ref?: string) {
  const owner = ownerOf(ref);
  return current?.targets.find((t) => t.host_id === owner && !t.available)?.name;
}

// A directory is valid only for this pairing. Never forward an unqualified write
// to a different host just because the old one stopped responding.
async function directory(api: WorkspaceApi) {
  const active = pairedStorageScope();
  if (scope !== active) {
    current = undefined;
    loading = undefined;
    expires = 0;
    contacted.clear();
    scope = active;
  }
  if (Date.now() < expires) return current;
  if (!loading) {
    const request = api<Directory>('mesh')
      .then((d) => {
        if (loading === request) {
          current = d;
          expires = Date.now() + 5000;
          if (d.phone && !phoneBotHost() && d.default_host) selectBotHost(d.default_host);
        }
        return d;
      })
      .catch(() => {
        if (loading === request) expires = Date.now() + 1500;
        return current;
      })
      .finally(() => {
        if (loading === request) loading = undefined;
      });
    loading = request;
  }
  return loading;
}

// Flow, item and delivery IDs live in a Core's namespace. Keep session targets
// in the same representation as the project board. Never rewrite message text.
function qualify(row: Args, src: Node, home: string) {
  const host = src.host_id === home ? '' : src.host_id;
  const ref = (id: string) => (id ? src.host_id + '~' + id : id);
  const key = (id: string) => (id ? workspaceKey(host, id) : id);
  for (const k of ['id', 'flow', 'parent', 'forward', 'result', 'anchor', 'schedule', 'series'])
    if (typeof row[k] === 'string') row[k] = ref(row[k]);
  for (const k of ['task', 'topic', 'project']) if (row[k]) row[k] = key(row[k]);
  row.owner = src.host_id;
  row.ownerName = src.name;
  for (const task of row.tasks ?? []) {
    const executor = task.host || src.host_id;
    task.id = workspaceKey(executor === home ? '' : executor, task.id);
    task.name =
      executor === home ? current?.name : current?.targets.find((t) => t.host_id === executor)?.name;
  }
  if (row.effect?.action === 'connect' || row.effect?.action === 'bot_agent') row.hostId = host;
  if (row.effect?.action === 'reveal' || row.effect?.action === 'navigate') {
    for (const k of ['project', 'topic', 'task']) if (row.effect[k]) row.effect[k] = key(row.effect[k]);
  }
  const data = row.data;
  if (data) {
    for (const k of ['reference', 'forward', 'schedule']) if (data[k]) data[k] = ref(data[k]);
    if (row.kind === 'file') for (const k of ['id', 'series', 'flow']) if (data[k]) data[k] = ref(data[k]);
    const surface = data.createSurface;
    if (surface) {
      surface.surfaceId = ref(surface.surfaceId);
      for (const n of surface.components) {
        const event = n.action?.event;
        if (event?.name === 'reveal')
          for (const k of ['projectId', 'topicId', 'taskId'])
            if (event.context[k]) event.context[k] = key(event.context[k]);
      }
    }
  }
  return row;
}

function qualifyMemory(row: Args, src: Node, home: string) {
  row.source = src.host_id;
  row.sourceName = src.name;
  row.id = src.host_id + '~' + row.revision;
  if (row.flow) row.flow = src.host_id + '~' + row.flow;
  if (row.scope === 'project') row.project = workspaceKey(src.host_id === home ? '' : src.host_id, row.owner);
}

// Apply the same owner IDs to filtered results and merged pages.
function qualifyPage(op: string, page: Args, source: Node, local: string) {
  if (op === 'botMemory') {
    for (const row of page.items) qualifyMemory(row, source, local);
    return;
  }
  for (const rows of [page.items, page.jobs, page.active, page.changes, page.watches]) {
    if (Array.isArray(rows)) for (const row of rows) qualify(row, source, local);
  }
}

function compare(a: Args, b: Args) {
  return a.at - b.at || a.owner.localeCompare(b.owner) || a.seq - b.seq;
}
function accessLost(error: unknown) {
  const status = (error as {status?:number})?.status;
  return status === 401 || status === 403 || status === 404;
}

const lists = new Set(['botActivity', 'botFiles', 'botSchedules', 'botClientActions', 'botJobs', 'botWatches', 'botMemory']);
const details = new Set([
  'botFile',
  'botSchedule',
  'botRuns',
  'botOperations',
  'botStop',
  'botDeleteSchedule',
  'botRun',
  'botClientResult',
  'botSaveSchedule',
]);

async function bot(api: WorkspaceApi, d: Directory, op: string, args: Args) {
  const local = d.host_id;
  const bound = d.phone ? phoneBotHost() : '';
  const hosts = computers(d);
  const sources = hosts.filter((t) => t.available !== false);
  const input = { ...args };
  // The composer captured the binding before awaiting client capabilities.
  // A quoted Flow can have a different owner.
  const phoneSend = bound && op === 'botSend';
  if (phoneSend && input.source && input.source !== bound) throw Error(uiText('botMissing'));
  if (bound && (op === 'getBotAgent' || op === 'saveBotAgent') && input.hostId && input.hostId !== bound)
    throw Error(uiText('botMissing'));
  let target = phoneSend ? '' : input.source || (bound && input.hostId) || '';
  delete input.source;
  function useOwner(owner: string) {
    if (target && owner !== target) throw Error(uiText('botMissing'));
    target = owner;
  }
  function use(id: string) {
    const owner = ownerOf(id);
    if (owner) useOwner(owner);
    return native(id);
  }
  function useWorkspaceRef(key: string) {
    if (!input[key]) return;
    const ref = workspaceRef(input[key]);
    useOwner(ref.hostId || bound || local);
    input[key] = ref.id;
  }
  if (op === 'botAction' && input.action)
    input.action = { ...input.action, surfaceId: use(input.action.surfaceId) };
  if (op === 'botRead') input.ids = input.ids.map(use);
  if (op === 'botSchedules' || op === 'botSaveSchedule') {
    useWorkspaceRef('task');
    useWorkspaceRef('topic');
  }
  if (op === 'botWatch') useWorkspaceRef('topic');
  if (details.has(op) && input.id) input.id = use(input.id);
  for (const k of ['flow', 'reference', 'series', 'anchor']) if (input[k]) input[k] = use(input[k]);
  if (op !== 'botSend') useWorkspaceRef('project');
  if (op === 'botSend' && input.flow) {
    // The project's original context stays on the Flow.
    delete input.project;
    delete input.space;
    delete input.host;
  }
  if (op === 'botSend') {
    if (bound) {
      // The project is context for the selected Core. Only that Core can
      // resolve a remote project and dispatch work through its own Mesh.
      if (input.host === bound) delete input.host;
    } else if (!input.flow && !target && input.host) {
      if (!meshTarget(input.host)) throw Error(uiText('deviceOffline'));
      target = input.host;
      delete input.host;
    }
    if (input.id) input.idempotencyKey = input.id;
  }
  if (target || !lists.has(op)) {
    const write = !!bound && (routes[op](input)[1] ?? 'GET') !== 'GET';
    const receiver = write ? sources.find((s) => s.host_id === bound) : undefined;
    if (write && !receiver) throw Error(uiText('deviceOffline'));
    const source = sources.find((s) => s.host_id === (target || bound || d.default_host || local));
    if (!source) throw Error(uiText('deviceOffline'));
    const hostId = source.host_id === local ? '' : source.host_id;
    if (hostId && ['botAction', 'botSend'].includes(op)) contacted.add(hostId);
    const forwarded = receiver && hostId !== bound;
    const destination = forwarded ? { hostId: bound, botOwner: hostId } : { hostId };
    const data = await api<Args>(op, { ...input, ...destination }).catch((error) => {
      if (forwarded && (error.status === 403 || error.status === 404))
        throw Object.assign(Error(uiText('botHostUnreachable', { host: receiver.name, owner: source.name })), {
          status: error.status,
        });
      throw error;
    });
    if (lists.has(op) || op === 'botRuns') qualifyPage(op, data, source, local);
    else if (op === 'botFile' || op === 'botSchedule' || op === 'botSaveSchedule')
      qualify(data, source, local);
    return data;
  }
  const cursors: Cursor | undefined = typeof input.before === 'string' ? JSON.parse(input.before) : undefined;
  const next: Cursor = {};
  const revoked = new Set<string>();
  const pages = await Promise.all(
    sources.map(async (src) => {
      const hostId = src.host_id === local ? '' : src.host_id;
      if (cursors && !(src.host_id in cursors)) return;
      if (op === 'botClientActions' && hostId && !contacted.has(hostId)) return;
      const req: Args = { ...input, hostId };
      delete req.lastSeen;
      if (cursors) req.before = cursors[src.host_id];
      if (input.track)
        req.track = input.track
          .split(',')
          .filter((id: string) => ownerOf(id) === src.host_id)
          .map(native)
          .join(',');
      if (input.changes) {
        const after = input.changes[src.host_id];
        if (after != null) req.changes = after;
        else delete req.changes;
      }
      if (op === 'botClientActions' && contacted.size) req.wait = false;
      let page: Args;
      try {
        page = await api<Args>(op, req);
      } catch (e) {
        if (cursors) throw e;
        const denied = accessLost(e);
        if (!hostId && (denied || op !== 'botActivity' || sources.length === 1)) throw e;
        if (denied) revoked.add(src.host_id);
        return;
      }
      // Fill each independent gap before advancing that source's watermark.
      const last = input.lastSeen?.[src.host_id];
      if (op === 'botActivity' && last && !cursors) {
        const visited = new Set<number>();
        while (page.next && page.next > last && !visited.has(page.next)) {
          visited.add(page.next);
          const older = await api<Args>(op, { tab: 'chat', hostId, before: page.next, limit: 100 });
          page.items.push(...older.items);
          page.jobs.push(...older.jobs);
          page.next = older.next;
        }
      }
      if (page.next) next[src.host_id] = page.next;
      qualifyPage(op, page, src, local);
      return { ...page, owner: src.host_id } as Args;
    }),
  );
  const good = pages.filter((p): p is Args => !!p);
  if (op === 'botWatches') return {
    watches: good.flatMap((p) => p.watches),
    pending: good.reduce((sum, p) => sum + p.pending, 0),
  };
  const items = good.flatMap((p) => p.items);
  if (op === 'botClientActions') return { items, active: good.some((p) => p.active) };
  if (op === 'botMemory') items.sort((a, b) => b.updated_at - a.updated_at);
  else if (op === 'botSchedules') items.sort((a, b) => a.next - b.next);
  else items.sort((a, b) => compare(b, a));
  return {
    items,
    ...(op === 'botSchedules' ? { archivedCount: good.reduce((n, p) => n + (p.archivedCount || 0), 0) } : {}),
    next: Object.keys(next).length ? JSON.stringify(next) : undefined,
    jobs: good.flatMap((p) => p.jobs ?? []),
    active: good.flatMap((p) => p.active ?? []),
    version: good.reduce((v, p) => v + (p.version || 0), 0),
    unread: good.flatMap((p) => (p.unread ?? []).map((id: string) => p.owner + '~' + id)),
    versions: Object.fromEntries(good.map((p) => [p.owner, p.version])),
    watermarks: Object.fromEntries(good.map((p) => [p.owner, p.watermark])),
    changes: good.flatMap((p) => p.changes ?? []),
    sources: hosts.map((t) => t.host_id).filter(id => !revoked.has(id)),
  };
}

export function withMesh(api: WorkspaceApi): WorkspaceApi {
  return async <T>(op: string, args?: unknown): Promise<T> => {
    if (op === 'meshGrant' || op === 'pairCode' || op === 'removePeer' || op === 'revokeDevice') expires = 0;
    if (op === 'snapshot' || op === 'spaces') {
      const d = await directory(api);
      if (!d?.phone && (!d?.personal || op === 'snapshot')) return api<T>(op, args);
      const unavailable: Args[] = [];
      const input = (args ?? {}) as Args;
      const focus = input.git_focus && workspaceRef(input.git_focus);
      const parts = await Promise.all(
        computers(d)
          .map(async (t) => {
            const hostId = t === d ? '' : t.host_id;
            const offline = { host_id: hostId, name: t.name || t.host_id, state: 'unavailable', available: false, stale: true };
            if (t.available === false) {
              unavailable.push(offline);
              return;
            }
            try {
              if (op === 'spaces') return await api('spaces', { hostId, ...(t.via ? { meshRoute: true } : {}) });
              // A cursor on one computer cannot validate the combined snapshot.
              const query = { id: input.id, git_focus: focus?.hostId === hostId ? focus.id : undefined };
              if (t === d || t.paired) {
                const board = await api<CoreSnapshot>('snapshot', { ...query, hostId, local: true });
                return pairedSnapshot(board, t, hostId);
              }
              return await api<any>('directSnapshot', {
                ...query,
                hostId,
                ...(t.via ? { meshRoute: true } : {}),
              });
            } catch (e) {
              if (!hostId) throw e;
              if (!accessLost(e)) unavailable.push(offline);
            }
          }),
      );
      const live = parts.filter(Boolean);
      if (!live.length) throw Error(uiText('connectionFailed'));
      if (op === 'spaces') {
        const seen = new Set<string>();
        return live.flat().filter((s) => !seen.has(s.id) && seen.add(s.id)) as T;
      }
      const board: Args = { snapshot_at: Math.max(...live.map((s) => s.snapshot_at)) };
      for (const k of ['projects', 'topics', 'tasks', 'requests', 'devices', 'unavailable'])
        board[k] = live.flatMap((s) => s[k]);
      board.unavailable.push(...unavailable);
      board.devices.push(...unavailable);
      return board as T;
    }
    const agent = nativeMobile && (op === 'getBotAgent' || op === 'saveBotAgent');
    if (!op.startsWith('bot') && !agent) {
      const host = (args as Args)?.hostId;
      if (host && current?.targets.some((t) => t.host_id === host && t.via))
        return api<T>(op, { ...(args as Args), meshRoute: true });
      return api<T>(op, args);
    }
    const expected = phoneBotHost();
    const d = await directory(api);
    if (nativeMobile && !d?.phone) throw Error(uiText('deviceOffline'));
    if (expected && expected !== phoneBotHost()) throw Error(uiText('botMissing'));
    if (!d?.personal && !d?.phone) {
      const input = { ...(args as Args) };
      if (op==='botSchedules' || op==='botSaveSchedule') {
        for (const key of ['task','topic','project']) if (input[key]) {
          const ref=workspaceRef(input[key]);
          input[key]=ref.id;
          if(ref.hostId) input.hostId=ref.hostId;
        }
      }
      delete input.lastSeen;
      delete input.changes;
      if (input.source || (input.flow && ownerOf(input.flow)) || (input.id && ownerOf(input.id)))
        throw Error(uiText('deviceOffline'));
      return api<T>(op, input);
    }
    return (await bot(api, d, op, (args ?? {}) as Args)) as T;
  };
}
