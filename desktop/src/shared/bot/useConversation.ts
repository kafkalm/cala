import { useEffect, useRef, useState } from 'react';
import { offlineScope, readWorkspace, saveWorkspace } from '../../api/offline';
import { ownerOf, offlineOwner } from '../../api/mesh';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import type { Entry } from './Surface';
import type { ChatPage, Job } from './model';
import { isActive } from './model';

const page = (filter: Record<string, unknown> = {}) =>
  api<ChatPage>('botActivity', { tab: 'chat', limit: 60, ...filter });
function merge<T extends { id: string; seq: number; at: number; owner?: string }>(old: T[], incoming: T[]) {
  const map = new Map(old.map((row) => [row.id, row]));
  for (const row of incoming) map.set(row.id, row);
  return Array.from(map.values()).sort((a, b) =>
    a.owner && b.owner ? a.at - b.at || a.owner.localeCompare(b.owner) || a.seq - b.seq : a.seq - b.seq,
  );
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

// The ordinary tail stays live during an excursion into older history.
// Older pages can be read in both directions without scanning intervening years.
export function useConversation(visible: boolean) {
  const [tail, setTail] = useState(empty);
  const [past, setPast] = useState<Conversation & { after?: number | string; source?: string }>();
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const wake = useRef<() => void>(() => {});
  const refresh = () => wake.current();
  const pairing = offlineScope();
  useEffect(() => {
    if (!pairing) return;
    let active = true;
    void readWorkspace<Conversation>('bot.chat')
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
    const jobs = tail.jobs.filter((j) => flows.has(j.id));
    void saveWorkspace('bot.chat', { ...tail, entries, jobs, before }, pairing).catch(() => {});
  }, [pairing, tail]);
  const current = useRef(tail);
  current.current = tail;
  const history = useRef(past);
  history.current = past;
  const excursion = useRef(0);
  const pending = useRef(false);
  useEffect(() => {
    if (!visible) return;
    let alive = true,
      fetching = false,
      waiting = false,
      dirty = false;
    let timer: ReturnType<typeof setTimeout>;
    function schedule(delay = 0) {
      if (!alive || document.hidden) return;
      clearTimeout(timer);
      if (fetching) dirty = true;
      else timer = setTimeout(update, delay);
    }
    // At most one long poll per visible chat, including during an answer or
    // a rapid series of local sends. A local refresh can still run at once.
    async function watch(version: number) {
      if (waiting) return;
      waiting = true;
      try {
        const signal = await api<{ version: number }>('botUpdates', { after: version });
        schedule(signal.version === version ? 250 : 55);
      } catch {
        schedule(1400);
      } finally {
        waiting = false;
      }
    }
    async function update() {
      if (!alive || document.hidden) return;
      fetching = true;
      dirty = false;
      try {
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
        const active = latest.active ?? [];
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
        void watch(latest.version);
      } catch (e) {
        if (!alive) return;
        setError(workspaceError(e));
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
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', resume);
    };
  }, [visible]);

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
    const seq = older.items[0]?.seq;
    if (!seq || older.items[0].id !== id) throw Error('Missing message');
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
    entries: (past ?? tail).entries,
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
