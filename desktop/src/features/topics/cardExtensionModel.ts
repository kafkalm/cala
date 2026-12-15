import { currentLocale, uiText as t, type MessageKey } from '../../i18n/catalog.cjs';

export type ExtensionSetting = {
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
export type ExtensionSummary = { items: ExtensionItem[]; total: number; alerts: number; revision?: string };
const titles: Record<string, MessageKey> = {
  sources: 'linkedSources',
  git: 'cardGit',
  progress: 'cardProgress',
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

export function moveSetting(rows: ExtensionSetting[], from: number, to: number) {
  const next = rows.slice();
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

// Keep the detail list stable. Pinning and the two-item limit affect only the summary.
export function cardItems(order: string[], native: ExtensionItem[], extra?: ExtensionSummary, pins: string[] = []) {
  const groups = new Map<string, ExtensionItem[]>();
  for (const item of [...native, ...(extra?.items ?? [])]) {
    const group = groups.get(item.extension) ?? [];
    group.push(localizeSource(item));
    groups.set(item.extension, group);
  }
  const items = order.flatMap((id) => groups.get(id) ?? []);
  // Temporarily unavailable items don't reserve a visible slot.
  const pinned = pins.map((id) => items.find((item) => item.id === id)).filter((item) => item !== undefined);
  const first = pinned[0] ?? items[0];
  const second =
    pinned[1] ??
    items.find((i) => i.extension !== first?.extension) ??
    (first?.extension === 'sources' ? undefined : items.find((i) => i !== first));
  const total = items.length + (extra ? extra.total - extra.items.length : 0);
  return { items, pinned, first, second, total, alerts: native.filter(alarming).length + (extra?.alerts ?? 0) };
}
