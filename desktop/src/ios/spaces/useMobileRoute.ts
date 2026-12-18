import { useState, useEffect, useLayoutEffect, type RefObject } from 'react';
import { useWorkspaceRoute } from '../../shared/spaces/useWorkspaceRoute';
import { scopedKey, offlineScope } from '../../api/offline';
import { capturePosition, rememberPosition, restorePosition, savedPosition } from '../../ui/readingPosition';
import type { MobileTab } from './WorkspaceTabs';

type Route = {
  scope: string;
  topic: string;
  activeTask: string;
  mobileTab: MobileTab;
  mobileProject: string;
  lane: string;
};

export function useMobileRoute(space: string) {
  const routeKey = scopedKey('route.' + space);
  const [route] = useState<Partial<Route>>(() =>
    offlineScope() ? JSON.parse(localStorage.getItem(routeKey) || '{}') : {},
  );

  const selection = useWorkspaceRoute(route);
  const { scope, topic, activeTask } = selection;
  const [mobileTab, setMobileTab] = useState<MobileTab>(route.mobileTab || 'attention');
  const [mobileProject, setMobileProject] = useState(route.mobileProject || '');
  const [lane, setLane] = useState(route.lane || 'HITL');
  useEffect(() => {
    if (offlineScope())
      localStorage.setItem(routeKey, JSON.stringify({ mobileTab, mobileProject, scope, topic, activeTask, lane }));
  }, [routeKey, mobileTab, mobileProject, scope, topic, activeTask, lane]);

  return { ...selection, mobileTab, setMobileTab, mobileProject, setMobileProject, lane, setLane };
}

export const listScroll = {
  selector: '.stage-cards,.cala-mobile-list',
  capture: (node: HTMLElement) => capturePosition(node, false),
  fallback:
    '.mobile-stages button[aria-pressed=true],.mobile-tabs button[aria-current=page],.mobile-workspace-menu > .mobile-icon',
};

// TopicBoard owns horizontal alignment, including after rotation.
export function useListPositions(
  workspace: RefObject<HTMLDivElement | null>,
  space: string,
  ready: boolean,
  { scope, activeTask, mobileTab, mobileProject, lane }: ReturnType<typeof useMobileRoute>,
) {
  useLayoutEffect(() => {
    if (!ready || activeTask) return;
    const nodes = Array.from(
      workspace.current?.querySelectorAll<HTMLElement>('.cala-mobile-list,.stage-cards') || [],
    ).filter((n) => n.clientHeight);
    const cleanup = nodes.map((node) => {
      const key =
        'scroll.' +
        space +
        '.' +
        (node.closest('[data-stage]')
          ? scope + '.' + node.closest<HTMLElement>('[data-stage]')?.dataset.stage
          : node.className);
      let anchor = savedPosition(key);
      if (anchor) restorePosition(node, anchor);
      let frame = 0,
        width = node.clientWidth,
        inset = node.offsetTop,
        restoredTop = node.scrollTop;
      const resize = new ResizeObserver(() => {
        if (!node.clientWidth || (width === node.clientWidth && inset === node.offsetTop)) return;
        cancelAnimationFrame(frame);
        width = node.clientWidth;
        inset = node.offsetTop;
        if (anchor) restorePosition(node, anchor);
        // Don't replace a right-column anchor with its left neighbor on reflow.
        restoredTop = node.scrollTop;
      });
      resize.observe(node);
      const save = () => {
        cancelAnimationFrame(frame);
        if (node.clientWidth !== width || node.scrollTop === restoredTop) return;
        frame = requestAnimationFrame(() => {
          anchor = rememberPosition(node, key);
          restoredTop = node.scrollTop;
        });
      };
      node.addEventListener('scroll', save, { passive: true });
      return () => {
        resize.disconnect();
        node.removeEventListener('scroll', save);
        cancelAnimationFrame(frame);
      };
    });
    return () => cleanup.forEach((remove) => remove());
  }, [ready, space, activeTask, mobileProject, mobileTab, scope, lane]);
}
