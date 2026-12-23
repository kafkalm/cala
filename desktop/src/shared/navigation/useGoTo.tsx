import { literal } from '../../ui/textMatches';
import { uiText } from '../../i18n';
import { workspaceError } from '../../api/workspace';
import React, { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';

import { ArrowUpRight, CornerDownLeft } from 'lucide-react';
import { defaultRangeExtractor, useVirtualizer, type VirtualItem } from '@tanstack/react-virtual';
import { archiveDestination } from '../topics/archive';
import { useArchive } from '../topics/useArchive';
import { scopedKey } from '../../api/offline';
import { useSelectionMotion } from '../../ui/useSelectionMotion';

export type SearchHit = { event: number; query: string; task: string };

export function highlighted(text: string, query: string) {
  if (!query) return text;
  const parts: React.ReactNode[] = [];
  let end = 0;
  for (const hit of text.matchAll(literal(query))) {
    parts.push(text.slice(end, hit.index), <mark className="goto-match" key={hit.index}>{hit[0]}</mark>);
    end = hit.index + hit[0].length;
  }
  return end ? [...parts, text.slice(end)] : text;
}

export type Destination = {
  id: string;
  kind: 'project' | 'topic' | 'task';
  title: string;
  projectId: string;
  context: string;
  topicId?: string;
  status?: string;
  archived?: boolean;
  match?: SearchHit;
  snippet?: string;
};

export type GoToProps = {
  space: { id: string; name: string; icon?: string };
  projects: { id: string; name: string }[];
  items: Destination[];
  close: () => void;
  open: (item: Destination) => void;
  create: (query: string, project: string) => void;

  settings: () => void;
  unavailable: boolean;
};
type SearchOptions = {
  rowHeight: number;
  expanded?: boolean;
  initialProject?: string;
  onExpand?: () => void;
  start?: (query: string, project: string) => Promise<void>;
};
export function useGoTo(
  { space, projects, items, close, open, create, settings, unavailable }: GoToProps,
  { expanded = true, initialProject = 'ALL', rowHeight, onExpand, start }: SearchOptions,
) {
  const [query, setQuery] = useState(''),
    [project, setProject] = useState(initialProject),
    [kind, setKind] = useState('all'),
    [activeKey, setActiveKey] = useState('');
  const [busy, setBusy] = useState(false),
    [error, setError] = useState('');
  const starting = useRef(false),
    compositionEnd = useRef(-Infinity);
  const inputRef = useRef<HTMLInputElement>(null),
    projectControl = useRef<HTMLDivElement>(null);
  const recentKey = scopedKey('cala.goto.v1.' + 'host.' + space.id);
  const [recent, setRecent] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(recentKey) || '[]');
    } catch {
      return [];
    }
  });
  const id = useId(),
    command = query.startsWith('>'),
    text = (command ? query.slice(1) : query).trim(),
    term = text.toLocaleLowerCase();
  const key = (item: Destination) => item.kind + ':' + item.id;
  const archive = useArchive(
    projects,
    expanded && !command && term && (kind === 'all' || kind === 'task')
      ? { space: space.id, project, q: term, kind }
      : undefined,
  );
  const results = useMemo(() => {
    if (!expanded || command) return [];
    const remote = archive.rows.filter(row => row.event_id && row.archived_at == null)
      .map(row => archiveDestination(row, projects, term));
    // A matching message can also belong to an already visible title.
    const hits = new Set(remote.map(key));
    const destinations = remote.length ? items.filter(item => !hits.has(key(item))).concat(remote) : items;
    if (!term) {
      const wanted = new Set(recent);
      const matches = new Map<string, Destination>();
      for (const item of destinations) {
        if (item.archived || (kind !== 'all' && item.kind !== kind) || (project !== 'ALL' && item.projectId !== project))
          continue;
        const id = key(item);
        if (wanted.has(id)) matches.set(id, item);
      }
      return recent.flatMap((id) => matches.get(id) ?? []).slice(0, 8);
    }
    // Fold each title once. The comparator runs many times on common terms.
    const matches: { item: Destination; rank: number }[] = [];
    for (const item of destinations) {
      if (item.archived || (kind !== 'all' && item.kind !== kind)) continue;
      const title = item.title.toLocaleLowerCase();
      const at = title.indexOf(term);
      if (item.snippet && at < 0) {
        matches.push({ item, rank: 3 });
        continue;
      }
      if (at < 0 || (project !== 'ALL' && item.projectId !== project && !(start && title === term))) continue;
      matches.push({ item, rank: title === term ? 0 : at === 0 ? 1 : 2 });
    }
    matches.sort(
      (a, b) =>
        a.rank - b.rank ||
        Number(b.item.projectId === project) - Number(a.item.projectId === project) ||
        (a.rank === 3 ? 0 : a.item.title.localeCompare(b.item.title)),
    );
    return matches.map(({ item }) => item);
  }, [expanded, command, items, project, kind, term, recent, !!start, archive.rows, projects]);
  const actions = [
    { label: uiText('newTopic'), run: () => openForm('') },
    { label: uiText('settings'), run: openSettings },
  ].filter((a) => !term || a.label.toLocaleLowerCase().includes(term));

  const quick = Boolean(start && !command && term);
  const quickIndex = results[0]?.title.toLocaleLowerCase() === term ? results.length : 0;
  const destination = projects.find((p) => p.id === project);
  const quickLabel = busy
    ? uiText('creatingTopic')
    : destination
      ? uiText('createTopic')
      : uiText('chooseAProjectToCreateATopic');
  const quickDetail =
    destination && !busy ? (quickIndex > 0 ? '“' + text + '”' : uiText('in') + destination.name) : '';
  const count = command ? actions.length : results.length + Number(quick);
  const resultKeys = useMemo(() => {
    const keys = results.map(key);
    if (quick) keys.splice(quickIndex, 0, 'quick');
    return keys;
  }, [results, quick, quickIndex]);
  const optionKeys = command ? actions.map((action) => action.label) : resultKeys;
  const active = Math.max(0, optionKeys.indexOf(activeKey));
  const resultsList = useSelectionMotion<HTMLDivElement>(
    expanded ? optionKeys[active] || '' : '',
    '[aria-selected=true]',
  );
  const windowed = count > 32;
  const list = useVirtualizer({
    enabled: windowed,
    count,
    getScrollElement: () => resultsList.current,
    estimateSize: (i) => (quick && i === quickIndex ? 44 : rowHeight),
    overscan: 5,
    // Keep aria-activedescendant mounted, including a wrap from the first to the last match.
    rangeExtractor: (range) => {
      const indices = defaultRangeExtractor(range);
      if (active < indices[0]) indices.unshift(active);
      if (active > indices[indices.length - 1]) indices.push(active);
      return indices;
    },
  });

  useEffect(() => {
    setProject(initialProject);
    setActiveKey('');
  }, [initialProject]);
  useLayoutEffect(() => {
    if (!expanded) return;
    if (active === 0) document.getElementById(id)?.scrollTo({ top: 0 });
    else document.getElementById(id + '-' + active)?.scrollIntoView({ block: 'nearest' });
  }, [active, id, expanded, term]);

  function updateQuery(value: string) {
    setQuery(value);
    setActiveKey('');
    setError('');
  }
  function dismiss() {
    if (starting.current) return;
    if (!error) {
      updateQuery('');
      setProject(initialProject);
      setKind('all');
    }
    close();
  }
  function choose(item: Destination) {
    const next = [key(item), ...recent.filter((k) => k !== key(item))].slice(0, 16);
    setRecent(next);
    localStorage.setItem(recentKey, JSON.stringify(next));
    updateQuery('');
    open(item);
  }
  function openForm(value: string) {
    updateQuery('');
    create(value, project);
  }
  function openSettings() {
    updateQuery('');
    settings();
  }
  async function startTopic() {
    if (starting.current || !start) return;
    if (!destination) {
      projectControl.current?.querySelector('button')?.click();
      return;
    }
    starting.current = true;
    setBusy(true);
    setError('');
    try {
      await start(text, destination.id);
      updateQuery('');
      close();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      starting.current = false;
      setBusy(false);
    }
  }
  function activate() {
    if (!count || starting.current) return;
    if (command) {
      actions[active].run();
      return;
    }
    if (quick && active === quickIndex) {
      void startTopic();
      return;
    }
    choose(results[active - Number(quick && active > quickIndex)]);
  }
  function onKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (
      e.nativeEvent.isComposing ||
      e.nativeEvent.keyCode === 229 ||
      (e.key === 'Enter' && Math.abs(e.timeStamp - compositionEnd.current) < 50)
    )
      return;
    if (!expanded) {
      if (e.key === 'ArrowDown' || e.key === 'Enter') {
        e.preventDefault();
        onExpand?.();
      }
      return;
    }

    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!starting.current)
        setActiveKey(
          optionKeys[(active + (e.key === 'ArrowDown' ? 1 : -1) + count) % Math.max(1, count)] || '',
        );
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (!e.repeat) activate();
    }
  }

  const names = {
    all: uiText('all'),
    project: uiText('projects'),
    topic: uiText('topics'),
    task: uiText('tasks'),
  };
  const status = (s?: string) =>
    s === 'archived'
      ? uiText('archived')
      : s === 'queued'
        ? uiText('ready')
        : ['completed', 'done'].includes(s || '')
          ? uiText('boardDone')
          : ['needs_you', 'needs_input', 'waiting_for_approval', 'failed', 'interrupted'].includes(s || '')
            ? uiText('boardNeedsYou')
            : uiText('boardWorking');

  const inputProps = {
    ref: inputRef,
    role: 'combobox',
    onCompositionEnd: (e: React.CompositionEvent) => {
      compositionEnd.current = e.timeStamp;
    },
    'aria-expanded': expanded,
    'aria-controls': expanded ? id : undefined,
    'aria-autocomplete': 'list' as const,
    'aria-activedescendant': expanded && count ? id + '-' + active : undefined,
    'aria-describedby': expanded && error ? id + '-error' : undefined,
    readOnly: busy,
    value: query,
    onClick: onExpand,
    onFocus: onExpand,
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      updateQuery(e.target.value);
      onExpand?.();
    },
    onKeyDown,
  };
  const projectPicker = {
    label: uiText('project'),
    hideLabel: true,
    value: project,
    disabled: busy,
    onChange: (value: string) => {
      setProject(value);
      setActiveKey('');
      setError('');
    },
    items: [
      { value: 'ALL', label: uiText('allProjects') },
      ...projects.map((p) => ({ value: p.id, label: p.name })),
    ],
  };
  function renderResults(
    section: string,
    renderItem: (item: Destination, status: string) => React.ReactNode,
    quickAction?: React.ReactNode,
  ) {
    function option(position: number, row?: VirtualItem) {
      const props = {
        type: 'button' as const,
        tabIndex: -1,
        role: 'option',
        id: id + '-' + position,
        'aria-selected': active === position,
        onMouseDown: (event: React.MouseEvent) => event.preventDefault(),
        ...(row && {
          ref: list.measureElement,
          'data-index': position,
          'aria-posinset': position + 1,
          'aria-setsize': count,
          style: { top: row.start },
        }),
      };
      if (command) {
        const action = actions[position];
        return (
          <button {...props} key={action.label} className="goto-result" onClick={action.run}>
            <ArrowUpRight size={18} />
            <strong>{action.label}</strong>
            <CornerDownLeft className="goto-enter" size={15} />
          </button>
        );
      }

      if (quick && position === quickIndex)
        return (
          <button
            {...props}
            key="quick"
            aria-disabled={busy || undefined}
            className="goto-result goto-start"
            onClick={() => void startTopic()}
          >
            {quickAction}
          </button>
        );
      const item = results[position - Number(quick && position > quickIndex)];
      const state = status(item.archived ? 'archived' : item.status);
      return (
        <button
          {...props}
          key={key(item)}
          className="goto-result"
          aria-disabled={busy || undefined}
          title={[item.title, item.context, item.snippet, item.status && state].filter(Boolean).join(' · ')}
          onClick={() => {
            if (!starting.current) choose(item);
          }}
        >
          {renderItem(item, state)}
          <CornerDownLeft className="goto-enter" size={15} />
        </button>
      );
    }

    return (
      <>
        <div
          ref={resultsList}
          className="goto-results"
          id={id}
          role="listbox"
          aria-label={uiText('results')}
          aria-busy={busy || archive.loading}
          onScroll={(e) => {
            const list = e.currentTarget;
            if (
              archive.more &&
              !archive.error &&
              list.scrollTop + list.clientHeight > list.scrollHeight - 360
            )
              void archive.load();
          }}
        >
          {!windowed && section && (
            <p role="presentation" className="goto-section">
              {section}
            </p>
          )}
          {windowed ? (
            <div className="goto-window" role="presentation" style={{ height: list.getTotalSize() }}>
              {list.getVirtualItems().map((row) => option(row.index, row))}
            </div>
          ) : (
            optionKeys.map((_, i) => option(i))
          )}
          {!archive.loading && !quick && !(command ? actions : results).length && (
            <p role="presentation" className="goto-empty">
              {term ? uiText('noResults') : uiText('noRecentVisits')}
            </p>
          )}
        </div>
        {error && (
          <p id={id + '-error'} className="goto-error" role="alert">
            {error}
          </p>
        )}
        {(unavailable || archive.error) && (
          <p className="goto-cache" role="status">
            {uiText('someDevicesUnavailableCachedResults')}
          </p>
        )}
      </>
    );
  }
  function chooseKind(value: string) {
    setKind(value);
    setActiveKey('');
    inputRef.current?.focus();
  }
  return {
    query,
    updateQuery,
    term,
    command,
    quick,
    quickLabel,
    quickDetail,
    busy,
    kind,
    chooseKind,
    names,
    project,
    inputProps,
    inputRef,
    projectPicker,
    projectControl,
    renderResults,
    starting,
    dismiss,
    openForm,
    openSettings,
  };
}
