import { useLayoutEffect, useRef, type RefObject } from 'react';

export function useWorkspaceScroll(
  workspace: RefObject<HTMLDivElement | null>,
  mobile: boolean,
  activeTask: string,
) {
  const returnScroll = useRef<{ node: HTMLElement; top: number; left: number }[]>([]);
  const returnFocus = useRef<{ trigger?: HTMLElement; task?: string }>(null);
  function rememberWorkspaceScroll() {
    if (activeTask) return;
    returnScroll.current = Array.from(
      workspace.current?.querySelectorAll<HTMLElement>('.stage-cards,.stage-grid,.cala-mobile-list') || [],
    ).map((node) => ({ node, top: node.scrollTop, left: node.scrollLeft }));
  }
  useLayoutEffect(() => {
    if (activeTask) return;
    for (const { node, top, left } of returnScroll.current) {
      node.scrollTop = top;
      node.scrollLeft = left;
    }
    returnScroll.current = [];
    const previous = returnFocus.current;
    returnFocus.current = null;
    if (mobile || !previous) return;
    const frame = requestAnimationFrame(() => {
      if (previous.trigger?.getClientRects().length) {
        previous.trigger.focus({ preventScroll: true });
        return;
      }
      if (!previous.task) return;
      const task = workspace.current?.querySelector<HTMLButtonElement>(
        '[data-board-task="' + CSS.escape(previous.task) + '"]',
      );
      if (!task) {
        workspace.current
          ?.querySelector<HTMLButtonElement>('.board-overflow-trigger')
          ?.focus({ preventScroll: true });
        return;
      }
      const card = task.closest('details');
      if (card) card.open = true;
      task.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      task.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [activeTask]);
  function clearWorkspaceScroll() {
    returnScroll.current = [];
  }
  return { rememberWorkspaceScroll, returnFocus, clearWorkspaceScroll };
}
