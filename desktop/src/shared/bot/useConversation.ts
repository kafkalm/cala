import { displayPaused } from '../spaces/workspacePolling';
import { useEffect, useRef, useState } from 'react';
import { offlineScope, readWorkspace, saveWorkspace } from '../../api/offline';
import { ownerOf, offlineOwner } from '../../api/mesh';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import type { Entry } from './BotMessage';
import type { ChatPage, Job } from './model';
import { isActive } from './model';
import { uiText } from '../../i18n';

const page = (filter: Record<string, unknown> = {}) =>
  api<ChatPage>('botActivity', { tab: 'chat', limit: 60, ...filter });
function merge<T extends { id: string; seq: number; at: number; owner?: string }>(old: T[], incoming: T[]) {
  const map = new Map(old.map((row) => [row.id, row]));
  for (const row of incoming) map.set(row.id, row);
  return Array.from(map.values()).sort((a, b) =>
    a.owner && b.owner ? a.at - b.at || a.owner.localeCompare(b.owner) || a.seq - b.seq : a.seq - b.seq,
  );
}

// A missing version means the host is still paired but did not answer.
// A successful empty page (or a removed device) must clear its old data.
function missingSources(page: ChatPage) {
  return new Set(page.sources?.filter(id => !Object.hasOwn(page.versions ?? {}, id)));
}

export function mergeUnread(previous: string[], page: ChatPage, missing = missingSources(page)) {
  const incoming = page.unread ?? [];
  return missing.size ? incoming.concat(previous.filter(id => missing.has(ownerOf(id)))) : incoming;
}

type Conversation = {
  entries: Entry[];
  jobs: Job[];
  active: Job[];
  version: number;
  before?: number | string;
  watermarks?: Record<string, number>;
  loaded: boolean;
};
const empty: Conversation = { entries: [], jobs: [], active: [], version: 0, loaded: false };

type Reads = [string, number][];
type Signal = {
  reads?: Record<string, Reads>;
  version: number;
  stream?: number;
  replies?: Record<string, string>;
  append?: { flow: string; text: string };
};

// Live replies and job chips subscribe separately. Markdown chunks never rebuild the
// durable timeline, scroll index or offline cache.
function liveReplies() {
  let snapshot: Record<string, string> = {};
  const activity = new Map<string, Reads>();
  const listeners = new Set<() => void>();
  return {
    read: () => snapshot,
    reads: (id: string) => activity.get(id),
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    update(source: string, { replies, append, reads }: Pick<Signal, 'replies' | 'append' | 'reads'>) {
      const key = (flow: string) => source ? source + '~' + flow : flow;
      if (append) {
        const id = key(append.flow);
        snapshot = { ...snapshot, [id]: snapshot[id] + append.text };
      } else {
        const next = Object.fromEntries(Object.entries(snapshot).filter(([id]) => ownerOf(id) !== source));
        for (const [flow, text] of Object.entries(replies ?? {})) next[key(flow)] = text;
        snapshot = next;
        for (const id of activity.keys()) if (ownerOf(id) === source) activity.delete(id);
        for (const [flow, steps] of Object.entries(reads ?? {})) activity.set(key(flow), steps);
      }
      for (const listener of listeners) listener();
    },
  };
}

// The ordinary tail stays live during an excursion into older history.
// Older pages can be read in both directions without scanning intervening years.
export function useConversation(visible: boolean) {
  const [unread, setUnread] = useState<string[]>([]);
  const [tail, setTail] = useState(empty);
  const [replies] = useState(liveReplies);
  const [past, setPast] = useState<Conversation & { after?: number | string; source?: string }>();
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const wake = useRef<() => void>(() => {});
  const refresh = () => wake.current();
  const pairing = offlineScope();
  useEffect(() => {
    if (!pairing) return;
    let active = true;
    void readWorkspace<Conversation>('bot.chat.v2')
      .then((data) => {
        if (active && data) setTail((old) => (old.loaded ? old : data));
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [pairing]);
  useEffect(() => {
    if (!pairing || !tail.loaded) return;
    const entries = tail.entries.slice(-120);
    let before = tail.before;
    if (entries.length < tail.entries.length) {
      if (tail.watermarks) {
        const oldest: Record<string, number> = {};
        for (const row of entries) if (row.owner) oldest[row.owner] ??= row.seq;
        before = JSON.stringify(oldest);
      } else before = entries[0].seq;
    }
    const flows = new Set(entries.map((e) => e.flow));
    const anchors = new Set(entries.map((e) => e.id));
    const jobs = tail.jobs.filter((j) => flows.has(j.id) || anchors.has(j.anchor));
    void saveWorkspace('bot.chat.v2', { ...tail, entries, jobs, before }, pairing).catch(() => {});
  }, [pairing, tail]);
  const current = useRef(tail);
  current.current = tail;
  const history = useRef(past);
  history.current = past;
  const excursion = useRef(0);
  const pending = useRef(false);
  useEffect(() => {
    let alive = true,
      fetching = false,
      dirty = false;
    let timer: ReturnType<typeof setTimeout>;
    function schedule(delay = 0) {
      if (!alive || displayPaused()) return;
      clearTimeout(timer);
      if (fetching) dirty = true;
      else timer = setTimeout(update, delay);
    }
    // Each Core owns its own revision. A quiet or unreachable peer must
    // never delay the first chunk from another host.
    const waiting = new Set<string>();
    const cursors = new Map<string, number>();
    let versions: Record<string, number> = {};
    async function watch(source: string) {
      if (waiting.has(source)) return;
      waiting.add(source);
      try {
        while (alive && !displayPaused() && source in versions) {
          const after = versions[source];
          const stream = cursors.get(source) ?? 0;
          const signal = await api<Signal>('botUpdates', {
            ...(source ? { source } : {}), after, ...(visible ? { stream } : {}),
          });
          if (!alive || !(source in versions)) return;
          if (stream !== (cursors.get(source) ?? 0)) continue;
          if (signal.version !== versions[source]) {
            // Keep the last draft visible until its durable replacement arrives.
            schedule();
            return;
          }
          if (signal.stream != null && signal.stream !== stream) {
            cursors.set(source, signal.stream);
            replies.update(source, signal);
          } else {
            // Heartbeat or older Core. Reconcile missed changes and membership.
            schedule(150);
            return;
          }
        }
      } catch {
        schedule(1400);
      } finally {
        waiting.delete(source);
      }
    }
    function subscribe(snapshot: ChatPage) {
      const missing = missingSources(snapshot);
      setUnread(previous => mergeUnread(previous, snapshot, missing));
      versions = snapshot.versions ?? { '': snapshot.version };
      for (const source of cursors.keys()) {
        if (source in versions || missing.has(source)) continue;
        cursors.delete(source);
        replies.update(source, {});
      }
      for (const source of Object.keys(versions)) void watch(source);
      if (missing.size || !Object.keys(versions).length) timer = setTimeout(update, 2400);
    }
    async function update() {
      if (!alive || displayPaused()) return;
      fetching = true;
      dirty = false;
      try {
        // The closed trigger only needs durable IDs. Don't fetch chat, jobs or drafts.
        if (!visible) {
          const inbox = await page({ tab: 'unread' });
          if (alive) subscribe(inbox);
          return;
        }
        const old = current.current;
        const track = old.active
          .map((j) => j.id)
          .slice(-120)
          .join(',');
        const lastSeen: Record<string, number> = {};
        for (const row of old.entries)
          if (row.owner) lastSeen[row.owner] = Math.max(lastSeen[row.owner] ?? 0, row.seq);
        const latest = await page({
          ...(old.watermarks ? { lastSeen } : {}),
          ...(track ? { track } : {}),
          ...(old.watermarks ? { changes: old.watermarks } : {}),
        });
        if (!alive) return;
        const missing = missingSources(latest);
        const active = [
          ...(latest.active ?? []),
          ...old.active.filter(job => job.owner && missing.has(job.owner)),
        ];
        const pages = [latest];
        // An inactive tab can miss several entire pages. Reconnect both ends
        // before publishing the new tail so no results vanish between them.
        const last = old.entries.at(-1)?.seq;
        let cursor = latest.next;
        while (alive && last && typeof cursor === 'number' && cursor > last) {
          const gap = await page({ before: cursor });
          pages.push(gap);
          cursor = gap.next;
        }
        if (!alive) return;
        const ids = new Set(pages.flatMap((p) => p.items.map((e) => e.id)));
        const loaded = old.entries.concat(history.current?.entries ?? []);
        const stale = new Set(
          loaded
            .filter(
              (e) =>
                e.flow &&
                (!e.owner || (latest.sources?.includes(e.owner) && !missing.has(e.owner))) &&
                (e.pending || ['queued', 'next'].includes(e.data?.dispatch || '')) &&
                !ids.has(e.id) &&
                (!active.some((j) => j.id === e.flow && j.state === e.state) ||
                  (e.data?.dispatch && latest.version !== old.version)),
            )
            .map((e) => e.flow!),
        );
        const changes = latest.changes ?? [];
        const removed = new Set(changes.filter((c) => !c.seq).map((c) => c.id));
        const keep = (e: { owner?: string; id: string }) =>
          !removed.has(e.id) && (e.owner ? !!latest.sources?.includes(e.owner) : !latest.sources);
        const reloaded = changes.filter(
          (c) => c.seq && !ids.has(c.id) && loaded.some((row) => row.id === c.id),
        );
        const changed = await Promise.all([
          ...Array.from(stale)
            .filter(
              (flow) => !offlineOwner(flow) && (!ownerOf(flow) || latest.sources?.includes(ownerOf(flow))),
            )
            .map((flow) => page({ flow })),
          ...reloaded.map((c) => page({ anchor: c.id, limit: 1 })),
        ]);
        if (!alive) return;
        // A focused refresh must not pull a second, non-contiguous page from
        // an older thread into the tail. Patch the messages already on screen.
        const patch = new Map(changed.flatMap((p) => p.items).map((e) => [e.id, e]));
        const items = pages.flatMap((p) => p.items);
        const jobs = merge(
          pages.flatMap((p) => p.jobs),
          active,
        );
        const reconcile = (e: Entry) => patch.get(e.id) ?? e;
        setTail((prev) => ({
          entries: merge(prev.entries.filter(keep).map(reconcile), items),
          watermarks: latest.watermarks ? { ...prev.watermarks, ...latest.watermarks } : undefined,
          jobs: merge(prev.jobs.filter(keep), jobs),
          active,
          version: latest.version,
          before: prev.entries.length && cursor ? prev.before : cursor,
          loaded: true,
        }));
        for (const item of items) patch.set(item.id, item);
        setPast(
          (p) => p && { ...p, jobs: merge(p.jobs, jobs), entries: p.entries.filter(keep).map(reconcile) },
        );
        setError('');
        subscribe(latest);
      } catch (e) {
        if (!alive) return;
        if (visible) setError(workspaceError(e));
        timer = setTimeout(update, 2400);
      } finally {
        fetching = false;
        if (dirty) schedule();
      }
    }
    const resume = () => schedule();
    wake.current = resume;
    document.addEventListener('visibilitychange', resume);
    void update();
    return () => {
      alive = false;
      for (const source of cursors.keys()) replies.update(source, {});
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', resume);
    };
  }, [visible, pairing, replies]);

  function latest() {
    excursion.current++;
    setPast(undefined);
    setLoading(false);
  }
  async function locate(id: string) {
    if ((past ?? tail).entries.some((e) => e.id === id)) return;
    if (tail.entries.some((e) => e.id === id)) {
      latest();
      return;
    }
    const number = ++excursion.current;
    const older = await page({ anchor: id });
    if (number !== excursion.current) return;
    const seq = older.items[0]?.seq;
    if (!seq || older.items[0].id !== id) throw Error(uiText('botMissing'));
    const source = ownerOf(id);
    const newer = await page({ after: seq, ...(source ? { source } : {}) });
    if (number !== excursion.current) return;
    if (!newer.next && !source) {
      // Jumping to a newly created run must keep receiving live results.
      setTail((prev) => ({
        ...prev,
        entries: merge([...older.items, ...newer.items], prev.entries),
        jobs: merge([...older.jobs, ...newer.jobs], prev.jobs),
        before:
          prev.entries.length && prev.entries[0].seq < older.items.at(-1)!.seq ? prev.before : older.next,
      }));
      setPast(undefined);
      return;
    }
    setPast({
      entries: merge(older.items, newer.items),
      jobs: merge(older.jobs, newer.jobs),
      active: tail.active,
      version: tail.version,
      loaded: true,
      before: older.next,
      source,
      after: newer.next,
    });
  }
  async function more(older: boolean) {
    const cursor = older ? (past ?? tail).before : past?.after;
    if (!cursor || pending.current) return;
    pending.current = true;
    setLoading(true);
    const key = excursion.current;
    try {
      const data = await page({
        ...(older ? { before: cursor } : { after: cursor }),
        ...(past?.source ? { source: past.source } : {}),
      });
      if (key !== excursion.current) return;
      const add = (p: Conversation) => ({
        ...p,
        entries: merge(data.items, p.entries),
        jobs: merge(data.jobs, p.jobs),
        [older ? 'before' : 'after']: data.next,
      });
      if (past) setPast((p) => p && add(p));
      else setTail(add);
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      pending.current = false;
      setLoading(false);
    }
  }
  return {
    unread,
    entries: (past ?? tail).entries,
    replies,
    jobs: (past ?? tail).jobs,
    active: tail.active.filter(isActive),
    loaded: tail.loaded,
    version: tail.version,
    error,
    refresh,
    more,
    loading,
    locate,
    latest,
    reading: !!past,
    newest: tail.entries.at(-1)?.at ?? 0,
    before: (past ?? tail).before,
    after: past?.after,
  };
}

export type Timeline = ReturnType<typeof useConversation>;
