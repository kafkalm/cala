export const groups = ['cala', 'agent', 'terminal', 'browser'] as const;
export type Group = typeof groups[number];
export type Usage = { cpu: number; rss_kib: number };
export type Row = Usage & { pid: number; group: Group; name: string; stop?: string; owner?: string; ports?: number[] };
export type Snapshot = {
  processes: Row[];
  total_kib: number;
  sessions: Record<string, {title: string; topic: string; space: string}>;
};
export type Mode = 'session' | 'type';
export type Sort = { metric: keyof Usage; descending: boolean };

export function total(rows: Usage[]) {
  return rows.reduce((sum, row) => ({
    cpu: sum.cpu + row.cpu, rss_kib: sum.rss_kib + row.rss_kib,
  }), { cpu: 0, rss_kib: 0 });
}

export function sectionsFor({processes, sessions}: Snapshot, mode: Mode, sort: Sort, pinned?: Map<string | number, number>) {
  const buckets = new Map<string, Row[]>();
  if (mode === 'type') for (const group of groups) buckets.set(group, []);
  for (const row of processes) {
    const key = mode === 'type' ? row.group : row.owner && sessions[row.owner] ? row.owner
      : row.group === 'cala' ? 'cala' : 'other';
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key)!.push(row);
  }
  const compare = (a: Usage, b: Usage) => (a[sort.metric] - b[sort.metric]) * (sort.descending ? -1 : 1);
  // Keep the target under the pointer while live values change. New items follow existing ones.
  const position = (id: string | number) => pinned?.get(id) ?? Number.MAX_SAFE_INTEGER;
  return Array.from(buckets, ([key, rows]) => ({
    key, session: sessions[key],
    // A session can own both an agent and terminals. Sorting must not change its color.
    marker: !sessions[key] ? key : rows.some(row => row.group === 'agent') ? 'agent' : 'terminal',
    rows: rows.sort((a,b) => position(a.pid) - position(b.pid) || compare(a,b)), ...total(rows),
  })).sort((a,b) => position(a.key) - position(b.key) || compare(a,b));
}
