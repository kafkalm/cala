import { currentLocale, uiText as t, type MessageKey } from '../../i18n/catalog.cjs';

export const zones = ['below_title', 'footer'] as const;
export type Zone = (typeof zones)[number];
export type ZoneMap = Record<string, Zone>;
export type ExtensionSetting = {
  zone?: Zone;
  default_zone?: Zone;
  id: string;
  name?: string;
  enabled: boolean;
  locked?: boolean;
  input?: string;
  version?: string;
  author?: string;
  preview?: { label: string; text: string; compact?: string; tone?: string; link?: boolean }[];
  origins?: string[];
  fields?: string[];
};
export type ExtensionItem = {
  extension: string;
  id: string;
  label: string;
  text: string;
  compact?: string;
  detail?: string;
  url?: string;
  link?: boolean;
  platform?: string;
  tone?: string;
  provider?: string;
  provider_name?: string;
  error?: string;
  checked_at?: number;
};
type ItemCounts = { total: number; alerts: number };
export type ExtensionSummary = ItemCounts & {
  items: ExtensionItem[];
  by_extension?: Record<string, ItemCounts>;
  revision?: string;
};
const titles: Record<string, MessageKey> = {
  sources: 'linkedSources',
  git: 'cardGit',
  device: 'executionDevice',
  timing: 'cardElapsed',
  usage: 'tokenUsage',
  agent: 'agentsModels',
};
export const defaultExtensions = Object.keys(titles);
const githubStates: Record<string, MessageKey> = {
  Open: 'githubOpen',
  Closed: 'githubClosed',
  Merged: 'githubMerged',
  Draft: 'githubDraft',
  'Checks failed': 'githubChecksFailed',
  'Checks pending': 'githubChecksPending',
  'Checks passed': 'githubChecksPassed',
  'Changes requested': 'githubChangesRequested',
  Approved: 'githubApproved',
  'Review required': 'githubReviewRequired',
};
export function localizeSource(item: ExtensionItem) {
  if (item.provider !== 'sources' || !Object.hasOwn(githubStates, item.text)) return item;
  return { ...item, text: t(githubStates[item.text]) };
}
export const extensionName = (id: string) => (Object.hasOwn(titles, id) ? t(titles[id]) : id);
export const alarming = (item: ExtensionItem) => !item.error && ['warning', 'danger'].includes(item.tone || '');

export type ExtensionSource = 'all' | 'builtin' | 'community';
export type ExtensionState = 'all' | 'enabled' | 'disabled';

// The catalog is a view. The original array is always the project's display order.
export function browseExtensions(
  rows: ExtensionSetting[],
  query: string,
  source: ExtensionSource,
  state: ExtensionState,
) {
  const locale = currentLocale();
  const collator = new Intl.Collator(locale, { sensitivity: 'base', numeric: true });
  const terms = query.trim().toLocaleLowerCase(locale).split(/\s+/).filter(Boolean);
  const groups: Record<'builtin' | 'community', ExtensionSetting[]> = { builtin: [], community: [] };
  for (const row of rows) {
    const group = row.name ? 'community' : 'builtin';
    if (source !== 'all' && group !== source) continue;
    if (state !== 'all' && row.enabled !== (state === 'enabled')) continue;
    if (terms.length) {
      const searchable = [
        row.name || extensionName(row.id),
        row.id,
        row.id === 'sources' ? 'GitHub PR Pull Request Issue' : '',
        row.author,
        ...(row.origins ?? []),
      ]
        .join(' ')
        .toLocaleLowerCase(locale);
      if (!terms.every((term) => searchable.includes(term))) continue;
    }
    groups[group].push(row);
  }
  for (const matches of Object.values(groups)) {
    matches.sort((a, b) => {
      const left = a.name || extensionName(a.id);
      const right = b.name || extensionName(b.id);
      // Keep A–Z together ahead of localized titles, then use local collation (e.g. pinyin).
      return (
        Number(/^\p{Script=Latin}/u.test(right)) - Number(/^\p{Script=Latin}/u.test(left)) ||
        collator.compare(left, right) ||
        collator.compare(a.id, b.id)
      );
    });
  }
  return groups;
}

export function defaultZone(id: string): Zone {
  return ['device', 'timing', 'usage', 'agent'].includes(id) ? 'footer' : 'below_title';
}
export const settingZone = (row: ExtensionSetting) => row.zone ?? row.default_zone ?? defaultZone(row.id);
export const movable = (row: ExtensionSetting) => row.input !== 'source';

// Indices are local to a zone. Keep other entries in their existing relative order.
export function moveSetting(rows: ExtensionSetting[], id: string, zone: Zone, index: number) {
  const row = rows.find((r) => r.id === id);
  if (!row || !movable(row)) return rows;
  const group = rows.filter((r) => movable(r) && settingZone(r) === zone);
  if (group.indexOf(row) === index) return rows;
  const next = rows.filter((r) => r !== row);
  const rest = group.filter((r) => r !== row);
  const at = rest[index]
    ? next.indexOf(rest[index])
    : rest.length
      ? next.indexOf(rest[rest.length - 1]) + 1
      : next.length;
  const override = zone === (row.default_zone ?? defaultZone(id)) ? undefined : zone;
  next.splice(at, 0, { ...row, zone: override });
  return next;
}

// Prefer one item per extension before filling spare slots.
function pick(group: ExtensionItem[], capacity: number) {
  const selected: ExtensionItem[] = [];
  for (const item of group) {
    if (selected.length === capacity) break;
    if (!selected.some((s) => s.extension === item.extension)) selected.push(item);
  }
  for (const item of group) {
    if (selected.length === capacity) break;
    if (item.extension !== 'sources' && !selected.includes(item)) selected.push(item);
  }
  return selected;
}

function summarize(items: ExtensionItem[], capacity: number, total: number, alerts: number, remote: boolean) {
  const visible = pick(items, capacity);
  function overflow(shown: ExtensionItem[]) {
    return { count: total - shown.length, alert: alerts > shown.filter(alarming).length };
  }
  return {
    items,
    visible,
    total,
    alerts,
    remote,
    wide: overflow(visible),
    narrow: overflow(visible.slice(0, capacity - 1)),
  };
}

export function cardItems(
  order: string[],
  native: ExtensionItem[],
  extra?: ExtensionSummary,
  positions?: ZoneMap,
) {
  const groups = new Map<string, ExtensionItem[]>();
  for (const item of [...native, ...(extra?.items ?? [])]) {
    const group = groups.get(item.extension) ?? [];
    group.push(localizeSource(item));
    groups.set(item.extension, group);
  }
  const external = new Set(extra?.items.map((item) => item.extension));
  function zoneItems(zone: Zone, capacity: number) {
    const items: ExtensionItem[] = [];
    let total = 0,
      alerts = 0,
      remote = false;
    for (const id of order) {
      const group = groups.get(id);
      if (!group) continue;
      const position = positions && Object.hasOwn(positions, id) ? positions[id] : defaultZone(id);
      if (position !== zone) continue;
      items.push(...group);
      const counts = extra?.by_extension?.[id];
      total += counts?.total ?? group.length;
      alerts += counts?.alerts ?? group.filter(alarming).length;
      if (external.has(id)) remote = true;
    }
    // Older hosts only expose aggregate counts and place all external items below the title.
    if (remote && extra && !extra.by_extension && extra.total > extra.items.length) {
      total += extra.total - extra.items.length;
      alerts += extra.alerts - extra.items.filter(alarming).length;
    }
    return summarize(items, capacity, total, alerts, remote);
  }
  return { below_title: zoneItems('below_title', 2), footer: zoneItems('footer', 3) };
}
