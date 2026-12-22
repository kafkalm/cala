import { useCallback, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { defaultRangeExtractor, elementScroll, useVirtualizer } from '@tanstack/react-virtual';

type Layout = {
  'data-index': number;
  ref?: (node: HTMLElement | null) => void;
  style?: CSSProperties;
};

// Keep rows in document order. Skipped rows contribute their height as a
// margin, so focused controls and undo receipts can remain in the same list.
export function useTopicWindow<T extends { id: string }>({
  list,
  items,
  pinned,
  estimate,
  gap = 0,
}: {
  list: RefObject<HTMLElement | null>;
  items: T[];
  pinned: number[];
  estimate: number;
  gap?: number;
}) {
  const enabled = items.length > 48;
  const virtual = useVirtualizer<HTMLElement, HTMLElement>({
    enabled,
    count: items.length,
    getScrollElement: () => list.current,
    getItemKey: useCallback((index: number) => items[index].id, [items]),
    scrollToFn(offset, options, instance) {
      // A size observer can report the old viewport just after a scrollbar drag.
      const actual = instance.scrollElement?.scrollTop;
      if (options.adjustments && actual != null && Math.abs(actual - offset) > 1) return;
      elementScroll(offset, options, instance);
    },
    estimateSize: () => estimate,
    initialRect: { width: 360, height: 900 },
    gap,
    overscan: 6,
    rangeExtractor: useCallback(
      (range) => {
        const visible = defaultRangeExtractor(range);
        // The last row preserves the full scroll height without a spacer.
        for (const index of [...pinned, range.count - 1]) {
          if (index >= 0 && index < range.count && !visible.includes(index)) visible.push(index);
        }
        return visible.sort((a, b) => a - b);
      },
      [pinned],
    ),
  });
  return (row: (item: T, index: number, layout: Layout) => ReactNode) => {
    if (!enabled) return items.map((item, index) => row(item, index, { 'data-index': index }));
    return virtual.getVirtualItems().map(({ index, start }, i, visible) =>
      row(items[index], index, {
        'data-index': index,
        ref: virtual.measureElement,
        style: { marginTop: start - (visible[i - 1]?.end ?? 0), contentVisibility: 'visible' },
      }),
    );
  };
}
