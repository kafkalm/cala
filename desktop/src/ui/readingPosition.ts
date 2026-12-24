import { offlineScope, scopedKey } from '../api/offline';

export type ReadingPosition = { id?: string; event?: number; offset: number; top: number; bottom: boolean };
export function savedPosition(key: string): ReadingPosition | undefined {
  if (offlineScope()) return JSON.parse(localStorage.getItem(scopedKey(key)) || 'null') || undefined;
}
function box(item: HTMLElement) {
  return (item.getClientRects().length ? item : item.firstElementChild || item).getBoundingClientRect();
}
// The offline notice takes a row above some lists. Keep a scrolled item
// aligned to the workspace when the notice appears or disappears.
function listInset(node: HTMLElement, scrollTop: number) {
  return scrollTop > 0 && node.hasAttribute('data-reading-inset') ? node.offsetTop : 0;
}
export function capturePosition(node: HTMLElement, bottom: boolean): ReadingPosition {
  if (bottom) return { top: node.scrollTop, offset: 0, bottom };
  const top = node.getBoundingClientRect().top;
  const rows = node.querySelectorAll<HTMLElement>('[data-reading-id]');
  // Lists and transcript anchors follow reading order. Lower bound also
  // selects the leftmost item when multiple grid cells share one row.
  let lo = 0,
    hi = rows.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (box(rows[mid]).bottom > top) hi = mid;
    else lo = mid + 1;
  }
  const item = rows[lo];
  return {
    id: item?.dataset.readingId,
    event: Number(item?.dataset.readingEvent) || undefined,
    offset: item ? box(item).top - top + listInset(node, node.scrollTop) : 0,
    top: node.scrollTop,
    bottom,
  };
}
export function rememberPosition(node: HTMLElement, key: string, bottom = false) {
  if (!node.clientHeight) return;
  const position = capturePosition(node, bottom);
  if (offlineScope()) {
    try {
      localStorage.setItem(scopedKey(key), JSON.stringify(position));
    } catch {
      // An in-memory reading position still works at the storage quota.
    }
  }
  return position;
}
export function restorePosition(node: HTMLElement, position: ReadingPosition) {
  if (position.bottom) {
    node.scrollTop = node.scrollHeight;
    return;
  }
  const item =
    position.id && node.querySelector<HTMLElement>('[data-reading-id="' + CSS.escape(position.id) + '"]');
  if (item)
    node.scrollTop +=
      box(item).top - node.getBoundingClientRect().top + listInset(node, position.top) - position.offset;
  else node.scrollTop = position.top;
}

// Backfill can fold a partial turn into its final reply. Keep the first
// surviving message in place, even when the old top row no longer exists.
export function preserveReadingPosition(node: HTMLElement, update: () => void) {
  const { top, bottom } = node.getBoundingClientRect();
  const rows = node.querySelectorAll<HTMLElement>('[data-reading-id]');
  const offsets: number[] = [];
  let first = rows.length;
  for (let i = 0; i < rows.length; i++) {
    const rect = box(rows[i]);
    if (!rect.height || rect.bottom <= top) continue;
    first = Math.min(first, i);
    if (rect.top >= bottom) break;
    offsets[i] = rect.top;
  }
  const distance = node.scrollHeight - node.scrollTop;
  update();
  for (let i = first; i < rows.length; i++) {
    const item = rows[i];
    if (!node.contains(item)) continue;
    // If the entire screen folded away, start at the next surviving reply.
    const y = offsets[i] ?? top;
    // Force layout and native scroll anchoring before reading scrollTop.
    const rect = box(item);
    if (!rect.height) continue;
    const delta = rect.top - y;
    if (delta) node.scrollTop += delta;
    return;
  }
  node.scrollTop = node.scrollHeight - distance;
}

export function observeLaterMessages(
  root: HTMLElement,
  node: HTMLElement,
  load: () => Promise<void>,
  onError: (error: unknown) => void,
) {
  let cancelled = false;
  const observer = new IntersectionObserver(async (records) => {
    if (cancelled || !records.at(-1)?.isIntersecting) return;
    observer.unobserve(node);
    try {
      await load();
      // A page of tool events may add no height. Check again after the cursor advances.
      if (!cancelled) observer.observe(node);
    } catch (error) {
      if (!cancelled) onError(error);
    }
  }, { root, rootMargin: '0px 0px 240px' });
  observer.observe(node);
  return () => {
    cancelled = true;
    observer.disconnect();
  };
}
