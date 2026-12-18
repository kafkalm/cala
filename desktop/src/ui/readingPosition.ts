import { offlineScope, scopedKey } from '../api/offline';

export type ReadingPosition = { id?: string; event?: number; offset: number; top: number; bottom: boolean };
export function savedPosition(key: string): ReadingPosition | undefined {
  if (offlineScope()) return JSON.parse(localStorage.getItem(scopedKey(key)) || 'null') || undefined;
}
function items(node: HTMLElement) {
  return Array.from(node.querySelectorAll<HTMLElement>('[data-reading-id]'));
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
  const top = node.getBoundingClientRect().top;
  const item = items(node).find((item) => box(item).bottom > top);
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
  if (offlineScope()) localStorage.setItem(scopedKey(key), JSON.stringify(position));
  return position;
}
export function restorePosition(node: HTMLElement, position: ReadingPosition) {
  const item = items(node).find((item) => item.dataset.readingId === position.id);
  if (position.bottom) node.scrollTop = node.scrollHeight;
  else if (item)
    node.scrollTop +=
      box(item).top - node.getBoundingClientRect().top + listInset(node, position.top) - position.offset;
  else node.scrollTop = position.top;
}
