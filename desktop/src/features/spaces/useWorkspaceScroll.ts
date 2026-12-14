import { capturePosition, restorePosition, type ReadingPosition } from '../../api/mobileReadingPosition';
import { useLayoutEffect, useRef, type RefObject } from 'react';
import { focusBoardTask } from '../topics/TopicBoard';

export function useWorkspaceScroll(
  workspace: RefObject<HTMLDivElement | null>,
  mobile: boolean,
  activeTask: string,
) {
  const returnScroll = useRef<{ node: HTMLElement; position: ReadingPosition; left: number }[]>([]);
  const returnFocus = useRef<{ trigger?: HTMLElement; task?: string }>(null);
  function rememberWorkspaceScroll() {
    if (activeTask) return;
    // TopicBoard owns horizontal alignment on phones, including after a rotation.
    const selector = mobile ? '.stage-cards,.cala-mobile-list' : '.stage-cards,.stage-grid';
    returnScroll.current = Array.from(workspace.current?.querySelectorAll<HTMLElement>(selector) || [])
      .filter(node => node.clientHeight)
      .map(node => ({
        node, left: node.scrollLeft,
        position: mobile ? capturePosition(node, false) : { top: node.scrollTop, offset: 0, bottom: false },
      }));
  }
  useLayoutEffect(() => {
    if (activeTask) return;
    for (const { node, position, left } of returnScroll.current) {
      if (position.id) restorePosition(node, position);
      else node.scrollTop = position.top;
      node.scrollLeft = left;
    }
    returnScroll.current = [];
    const previous = returnFocus.current;
    returnFocus.current = null;
    if (!previous) return;
    const frame = requestAnimationFrame(() => {
      if (previous.trigger?.getClientRects().length) {
        previous.trigger.focus({ preventScroll: true });
        return;
      }
      if (!previous.task) return;
      if (!focusBoardTask(workspace.current, previous.task)) {
        const fallback = mobile
          ? '.mobile-stages button[aria-pressed=true],.mobile-tabs button[aria-current=page],.mobile-workspace-menu > .mobile-icon'
          : '.board-overflow-trigger';
        Array.from(workspace.current?.querySelectorAll<HTMLButtonElement>(fallback) ?? [])
          .find(button => button.getClientRects().length)?.focus({ preventScroll: true });
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [activeTask]);
  function clearWorkspaceScroll() {
    returnScroll.current = [];
    returnFocus.current = null;
  }
  return { rememberWorkspaceScroll, returnFocus, clearWorkspaceScroll };
}
