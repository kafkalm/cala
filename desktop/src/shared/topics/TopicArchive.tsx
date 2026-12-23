import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Archive, ArrowLeft, FileText, LoaderCircle, RotateCcw, Search } from 'lucide-react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { currentLocale, uiText } from '../../i18n';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { findArchived, type ArchiveRow } from './archive';
import { useArchive } from './useArchive';
import { useTopicWindow } from './useTopicWindow';

type Props = {
  space: string;
  project: string;
  target?: string;
  projects: { id: string; name: string }[];
  name: string;
  refresh: () => Promise<void>;
  back: () => void;
};

export function TopicArchive({ space, project, target, projects, name, refresh, back }: Props) {
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const pendingTarget = useRef(target);
  const [pinned, setPinned] = useState<ArchiveRow>();
  const list = useRef<HTMLElement>(null);
  const marker = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const focusAfterRestore = useRef<number | null>(null);
  const page = useArchive(projects, { space, project, q: query.trim() });
  const locale = currentLocale();
  const date = useMemo(() => new Intl.DateTimeFormat(locale, { month: 'short', day: 'numeric' }), [locale]);
  const names = useMemo(() => new Map(projects.map((p) => [p.id, p.name])), [projects]);
  const rows = useMemo(
    () => (!pinned || query ? page.rows : [pinned, ...page.rows.filter((r) => r.id !== pinned.id)]),
    [pinned, query, page.rows],
  );

  // Include the first tab stop after Search, and both neighbours of the
  // focused row for Tab, Shift+Tab and focus recovery after a restore.
  const [focused, setFocused] = useState(0);
  const stops = useMemo(() => [0, focused - 1, focused, focused + 1], [focused]);
  const renderRows = useTopicWindow({ list, items: rows, pinned: stops, estimate: 76 });

  // A search, Radar or Bot link may point well past the first page.
  useEffect(() => {
    if (!target) return;
    let disposed = false;
    void findArchived(workspaceApi, space, target).then(
      (row) => {
        if (!disposed && pendingTarget.current === target) setPinned(row);
      },
      (e) => {
        if (!disposed && pendingTarget.current === target) setError(workspaceError(e));
      },
    );
    return () => {
      disposed = true;
    };
  }, [space, target]);

  useLayoutEffect(() => {
    if (pinned && !input.current?.value && !list.current?.contains(document.activeElement))
      document.getElementById('archive-' + pinned.id)?.focus({ preventScroll: true });
  }, [pinned]);
  useLayoutEffect(() => {
    const index = focusAfterRestore.current;
    if (index === null || busy) return;
    focusAfterRestore.current = null;
    const next = Math.min(index, rows.length - 1);
    const button = list.current?.querySelector<HTMLElement>(`[data-index="${next}"] .archive-restore`);
    (button ?? input.current)?.focus();
  }, [busy, rows]);

  useEffect(() => {
    if (!page.more || page.loading || page.error || !marker.current) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) void page.load();
      },
      { root: list.current, rootMargin: '400px' },
    );
    observer.observe(marker.current);
    return () => observer.disconnect();
  }, [page.more, page.error, page.loading, page.load, rows.length]);

  async function restore(row: ArchiveRow, index: number) {
    if (busy) return;
    setBusy(row.id);
    setError('');
    try {
      await workspaceApi('archiveTopic', { ...workspaceRef(row.id), archived: false });
      page.remove(row.id);
      if (target === row.id) {
        pendingTarget.current = undefined;
        setPinned(undefined);
      }
      focusAfterRestore.current = index;
      await refresh();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setBusy('');
    }
  }

  return (
    <main className="topic-archive-page scrollbar-thin" ref={list}>
      <header className="board-context">
        <button
          className="settings-button board-context-menu"
          onClick={back}
          aria-label={uiText('backToBoard')}
        >
          <ArrowLeft size={18} />
        </button>
        <h1>
          <Archive size={19} aria-hidden="true" />
          {uiText('archived')}
        </h1>
        <ProjectLabel name={project === 'ALL' ? undefined : name} />
      </header>
      <div className="topic-archive-content">
        <label className="archive-search">
          <Search size={16} />
          <input
            ref={input}
            type="search"
            placeholder={uiText('searchTopics')}
            aria-label={uiText('searchTopicsLabel')}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              list.current?.scrollTo({ top: 0 });
            }}
          />
        </label>
        <div className="archive-results" aria-busy={page.loading}>
          {renderRows((row, index, layout) => (
            <article
              id={'archive-' + row.id}
              tabIndex={-1}
              className="archive-topic-row"
              key={row.id}
              {...layout}
              onFocusCapture={() => setFocused(index)}
            >
              <FileText size={17} />
              <div className="archive-topic-title">
                <strong>{row.title}</strong>
                {project === 'ALL' && <ProjectLabel name={names.get(row.project_id) || row.project_id} />}
              </div>
              <time className="archive-date" dateTime={new Date(row.archived_at!).toISOString()}>
                {date.format(row.archived_at!)}
              </time>
              <button
                disabled={!!busy && busy !== row.id}
                aria-busy={busy === row.id}
                aria-disabled={!!busy || undefined}
                className="settings-button archive-restore"
                aria-label={uiText('restorePrefix') + row.title}
                onClick={() => void restore(row, index)}
              >
                {busy === row.id ? <LoaderCircle className="spin" size={16} /> : <RotateCcw size={16} />}
                {uiText('restore')}
              </button>
            </article>
          ))}
        </div>
        <div ref={marker} />
        {page.loading && (
          <div className="archive-empty">
            <LoaderCircle className="spin" size={18} />
          </div>
        )}
        {!rows.length && !page.loading && !page.error && (
          <p className="archive-empty" role="status">
            {query ? uiText('noMatchingTopics') : uiText('noArchivedTopics')}
          </p>
        )}
        {page.error && (
          <p role="alert">
            {page.error}{' '}
            <button className="settings-button" onClick={page.load}>
              {uiText('retry')}
            </button>
          </p>
        )}
        {error && <p role="alert">{error}</p>}
      </div>
    </main>
  );
}
