import { useEffect, useMemo, useRef, useState } from 'react';
import { workspaceError } from '../../api/workspace';
import { uiText } from '../../i18n';
import { FindBar } from '../../shared/session/FileFind';
import type { SessionProps } from '../../shared/session/SessionFrame';
import { matches } from '../../shared/shortcuts';

type Hit = { event: number; count: number };

export function useSessionFind({ visible, obscured, task, api, searchHit }: SessionProps) {
  // Leave a Go To highlight visible until the first in-session search.
  const [open, setOpen] = useState<boolean>();
  const [query, setQuery] = useState(searchHit?.query ?? '');
  const [result, setResult] = useState<{ query: string; matches: Hit[]; error?: string }>();
  const [index, setIndex] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const origin = useRef<HTMLElement | null>(null);
  const active = visible && !obscured;
  const term = open && active ? query.trim() : '';
  const rows = term && result?.query === term ? result.matches : undefined;
  const count = rows?.reduce((sum, row) => sum + row.count, 0) ?? 0;
  const current = Math.min(index, Math.max(0, count - 1));
  const hit = useMemo(() => {
    if (open === undefined) return searchHit;
    let occurrence = current;
    for (const row of rows ?? []) {
      if (occurrence < row.count) return { task: task.id, query: term, event: row.event, occurrence };
      occurrence -= row.count;
    }
  }, [open, rows, current, task.id, term, searchHit]);

  function close() {
    setOpen(false);
    origin.current?.focus({ preventScroll: true });
  }

  useEffect(() => {
    if (!active) return;
    function key(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing || document.querySelector('.base-dialog,.base-popup[data-open],.goto-desktop-panel')) return;
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest('.session-tools,.side-chat,.goto-command')) return;
      if (!target?.closest('.session-chat-pane') && document.querySelector('.tool-panel:not([hidden]) .file-find-trigger')) return;
      if (matches('find', event)) {
        event.preventDefault();
        if (!open) {
          origin.current = target;
          setOpen(true);
        } else input.current?.select();
      } else if (open && event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        close();
      }
    }
    window.addEventListener('keydown', key, true);
    return () => window.removeEventListener('keydown', key, true);
  }, [active, open]);

  useEffect(() => {
    if (!term) return;
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const data = await api<{ matches: Hit[] }>('findMessages', { id: task.id, q: term });
        if (!cancelled) setResult({ query: term, matches: data.matches });
      } catch (error) {
        if (!cancelled) setResult({ query: term, matches: [], error: workspaceError(error) });
      }
    }, 120);
    return () => { cancelled = true; clearTimeout(timer); };
  }, [term, api, task.id, task.status]);

  const bar = open && (
    <div className="session-find">
      <FindBar label={uiText('find')} input={input} query={query} count={count} current={current}
        pending={!!term && !rows} close={close}
        change={value => { setQuery(value); setIndex(0); }}
        move={step => { if (count) setIndex((current + step + count) % count); }} />
      {rows && result?.error && <div role="alert">{result.error}</div>}
    </div>
  );
  return { bar, hit };
}
