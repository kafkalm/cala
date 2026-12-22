import type { WorkspaceApi } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
type Breakdown = { agent?: string | null; model?: string | null; total_tokens: number | null };
export type ActivityDay = Breakdown & {
  from_ms: number;
  to_ms: number;
  turns: number;
  cache_input_tokens?: number;
  cached_input_tokens?: number;
  cost_usd?: number | null;
  breakdown?: Breakdown[];
};
export type DeviceActivity = {
  id: string;
  name: string;
  report?: { days: ActivityDay[] } | null;
  error?: string | null;
};
export type GroupBy = 'agent' | 'model';
export type ActivityReport = {
  days: ActivityDay[];
  groups: { id: string; label: string | null; days: ActivityDay[] }[];
  devices: DeviceActivity[];
};
export const presets = [
  'today',
  'lastSevenDays',
  'lastThirtyDays',
  'thisMonth',
  'thisYear',
  'lastYear',
] as const;
export type Preset = (typeof presets)[number];
export type Period = { from: number; to: number; preset: Preset | 'customRange' };

// Use local midnights throughout. Adding 24 hours skips or repeats a date at DST changes.
export function shiftDay(at: number, offset: number) {
  const day = new Date(at);
  return new Date(day.getFullYear(), day.getMonth(), day.getDate() + offset).getTime();
}
export function presetPeriod(preset: Preset, today: number): Period {
  const date = new Date(today),
    year = date.getFullYear();
  if (preset === 'lastYear') return { preset, from: +new Date(year - 1, 0, 1), to: +new Date(year, 0, 0) };
  const from =
    preset === 'thisYear'
      ? +new Date(year, 0, 1)
      : preset === 'thisMonth'
        ? +new Date(year, date.getMonth(), 1)
        : shiftDay(today, preset === 'lastThirtyDays' ? -29 : preset === 'lastSevenDays' ? -6 : 0);
  return { preset, from, to: today };
}
export function dayBoundaries(from: number, to: number) {
  const result = [from];
  while (from <= to) {
    from = shiftDay(from, 1);
    result.push(from);
  }
  return result;
}

export function readTokenActivity(
  api: WorkspaceApi,
  space: string,
  scope: string,
  boundaries: number[],
  group_by: GroupBy | 'none' = 'none',
) {
  const project = scope === 'ALL' ? undefined : workspaceRef(scope);
  return api<ActivityReport>('tokenActivity', {
    space,
    executor: project?.hostId,
    project_id: project?.id,
    calendar_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    boundaries_ms: boundaries,
    group_by,
  });
}

// The device reports already contain both dimensions. Keep the two
// distributions on the same readings, even if a device goes offline.
export function activityDistributions(devices: DeviceActivity[]) {
  type Totals = Map<string | null, number | null>;
  const agents: Totals = new Map();
  const models: Totals = new Map();
  function add(totals: Totals, label: string | null, amount: number | null) {
    const known = totals.get(label) ?? null;
    totals.set(label, amount == null ? known : (known ?? 0) + amount);
  }
  function sorted(totals: Totals) {
    return Array.from(totals, ([label, total]) => ({ id: JSON.stringify(label), label, total })).sort(
      (a, b) => (b.total ?? -1) - (a.total ?? -1) || a.id.localeCompare(b.id),
    );
  }
  for (const device of devices) {
    for (const day of device.report?.days ?? []) {
      if (!day.turns && !day.total_tokens) continue;
      for (const row of day.breakdown ?? [day]) {
        add(agents, row.agent ?? null, row.total_tokens);
        add(models, row.model ?? null, row.total_tokens);
      }
    }
  }
  return { agent: sorted(agents), model: sorted(models) };
}

// An idle day has a real zero, but cannot supply a missing reading for an active day.
export function tokenTotal(days: ActivityDay[]) {
  const samples = days.some((d) => d.turns) ? days.filter((d) => d.turns) : days;
  return samples.reduce<number | null>(
    (sum, day) => (day.total_tokens == null ? sum : (sum ?? 0) + day.total_tokens),
    null,
  );
}

export function activityMetrics(days: ActivityDay[]) {
  let input = 0,
    cached = 0,
    turns = 0;
  let cost: number | null = null;
  for (const day of days) {
    if (!day.turns) continue;
    turns += day.turns;
    input += day.cache_input_tokens ?? 0;
    cached += day.cached_input_tokens ?? 0;
    if (day.cost_usd != null) cost = (cost ?? 0) + day.cost_usd;
  }
  return {
    turns,
    cache: input ? cached / input : null,
    cost: !turns && days.some((day) => day.cost_usd === 0) ? 0 : cost,
  };
}

export function activityTrend(days: ActivityDay[]) {
  const bars: { from: number; to: number; total: number | null }[] = [];
  for (let i = 0; i < days.length; ) {
    const from = days[i].from_ms;
    let end = i + 1;
    if (days.length > 42) {
      const month = new Date(from).getMonth();
      while (end < days.length && new Date(days[end].from_ms).getMonth() === month) end++;
    }
    bars.push({ from, to: days[end - 1].from_ms, total: tokenTotal(days.slice(i, end)) });
    i = end;
  }
  return bars;
}
