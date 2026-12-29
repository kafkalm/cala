import { displayPaused } from '../spaces/workspacePolling';
import { useLayoutEffect, useRef, type RefObject } from 'react';
import { ownerOf } from '../../api/mesh';
import { workspaceApi as api } from '../../api/workspace';
import type { Entry } from './BotMessage';

export function useBotUnread(
  list: RefObject<HTMLElement | null>,
  visible: boolean,
  entries: Entry[],
  unread: string[],
  report: (count: number) => void,
) {
  // Keep acknowledged IDs out of the badge until the Core snapshot catches up.
  const seen = useRef(new Set<string>());
  useLayoutEffect(() => {
    const remaining = new Set(unread);
    for (const id of seen.current) {
      if (!remaining.delete(id)) seen.current.delete(id);
    }
    const root = list.current;
    if (!root || !visible || !remaining.size) {
      report(remaining.size);
      return;
    }
    const rows = [...root.querySelectorAll<HTMLElement>('[data-entry-id]')]
      .filter((row) => remaining.has(row.dataset.entryId!))
      .map((row) => ({
        id: row.dataset.entryId!,
        body: row.querySelector<HTMLElement>('.bot-result > :not(.bot-source, .bot-response-actions)') ?? row,
      }));
    // Let scroll restoration and live-tail pinning finish before testing the
    // actual message body. A timestamp or action bar alone isn't a read.
    function check() {
      if (!displayPaused() && document.hasFocus() && root?.clientHeight) {
        const viewport = root.getBoundingClientRect();
        const batches = new Map<string, string[]>();
        for (const { id, body } of rows) {
          if (!remaining.has(id)) continue;
          const rect = body.getBoundingClientRect();
          const top = Math.max(viewport.top, rect.top);
          const bottom = Math.min(viewport.bottom, rect.bottom);
          if (!rect.height || bottom - top < Math.min(20, rect.height)) continue;
          const hit = document.elementFromPoint(rect.left + rect.width / 2, (top + bottom) / 2);
          if (!body.contains(hit)) continue;
          remaining.delete(id);
          seen.current.add(id);
          const source = ownerOf(id);
          if (!batches.has(source)) batches.set(source, []);
          batches.get(source)!.push(id);
        }
        for (const ids of batches.values()) {
          void api('botRead', { ids }).catch(() => {
            for (const id of ids) seen.current.delete(id);
          });
        }
      }
      report(remaining.size);
    }
    let frame = requestAnimationFrame(check);
    function schedule() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(check);
    }
    const observer = new IntersectionObserver(schedule, { root, threshold: [0, 1] });
    for (const { body } of rows) observer.observe(body);
    root.addEventListener('scroll', schedule);
    window.addEventListener('focus', schedule);
    document.addEventListener('visibilitychange', schedule);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      root.removeEventListener('scroll', schedule);
      window.removeEventListener('focus', schedule);
      document.removeEventListener('visibilitychange', schedule);
    };
  }, [list, visible, entries, unread, report]);
}
