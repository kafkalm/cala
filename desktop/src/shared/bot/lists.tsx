import React, { useCallback, useEffect, useRef, useState } from 'react';
import { ChevronDown, ChevronLeft, LoaderCircle, Search, X } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import type { Navigation, Page } from './model';

type Filter = Record<string, string | number>;
type Results<T> = Page<T> & { error: string; loading: boolean; more: () => void; retry: () => void };
type Row = { id?: string; revision?: number };
const keyOf = (row: Row) => row.id ?? row.revision;

// Keep the list mounted underneath detail views. A filter change owns a new
// cursor and discards in-flight requests from the previous search.
export function useList<T extends Row>(route: string, filter: Filter, revision = 0): Results<T> {
  const [page, setPage] = useState<Page<T>>({ items: [] });
  const [loading, setLoading] = useState(true),
    [error, setError] = useState('');
  const [retry, again] = React.useReducer((n) => n + 1, 0);
  const query = JSON.stringify(filter);
  const last = useRef('');
  const size = useRef(0);
  const ticket = useRef(0);
  const busy = useRef(false);
  const dirty = useRef(false);
  const fetch = useCallback(
    async (before?: number | string) => {
      const n = ++ticket.current;
      busy.current = true;
      setError('');
      try {
        const data = await api<Page<T>>(route, before ? { ...filter, before } : filter);
        // A live refresh of the first page must not throw away pages the user
        // has already loaded. Use each endpoint's own cursor, including offsets.
        while (!before && n === ticket.current && data.next && data.items.length < size.current) {
          const tail = await api<Page<T>>(route, { ...filter, before: data.next });
          if(tail.next===data.next) break;
          data.items.push(...tail.items);
          data.next = tail.next;
        }
        if (n !== ticket.current) return;
        size.current = before ? size.current + data.items.length : data.items.length;
        setPage((old) => {
          if (!before) return data;
          const ids = new Set(old.items.map(keyOf));
          return { ...old, items: old.items.concat(data.items.filter((i) => !ids.has(keyOf(i)))), next: data.next };
        });
      } catch (e) {
        if (n === ticket.current) setError(workspaceError(e));
      } finally {
        if (n === ticket.current) {
          setLoading(false);
          busy.current = false;
          if (dirty.current) again();
        }
      }
    },
    [route, query],
  );
  useEffect(() => {
    if (last.current !== route + query) {
      last.current = route + query;
      size.current = 0;
      setPage({ items: [] });
      setLoading(true);
    }
    busy.current = true;
    const timer = setTimeout(
      () => {
        dirty.current = false;
        void fetch();
      },
      filter.q ? 160 : 0,
    );
    return () => {
      clearTimeout(timer);
      ticket.current++;
      busy.current = false;
    };
  }, [fetch, retry]);
  // Job progress can arrive faster than the search delay. Coalesce changes
  // without cancelling an in-flight search or paginated read.
  useEffect(() => {
    if (busy.current) dirty.current = true;
    else void fetch();
  }, [revision]);
  return {
    ...page,
    loading,
    error,
    retry: again,
    more: () => {
      if (page.next && !busy.current) void fetch(page.next);
    },
  };
}

export function LoadMore({ next, more }: { next: number|string; more: () => void }) {
  const end = useRef<HTMLButtonElement>(null);
  const load = useRef(more);
  load.current = more;
  useEffect(() => {
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting) load.current();
      },
      { rootMargin: '180px' },
    );
    observer.observe(end.current!);
    return () => observer.disconnect();
  }, [next]);
  return (
    <button type="button" className="bot-earlier" ref={end} onClick={more}>
      {t('loadMore')}
    </button>
  );
}

export function End<T>({ list, empty = t('botEmpty') }: { list: Results<T>; empty?: string }) {
  if (list.error)
    return (
      <button type="button" className="bot-more" onClick={list.retry}>
        {list.error} · {t('retry')}
      </button>
    );
  if (list.loading)
    return (
      <div className="bot-loading">
        <LoaderCircle className="spin" size={17} />
      </div>
    );
  if (list.next) return <LoadMore next={list.next} more={list.more} />;
  return list.items.length || !empty ? null : <p className="bot-empty">{empty}</p>;
}

export function CollectionHeader({
  title,
  nav,
  action,
  children,
}: {
  title: string;
  nav: Pick<Navigation,'open'>;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="bot-collection-head">
      <div className="bot-section-heading">
        <h2>
          <button className="bot-back" onClick={() => nav.open('pulse')} aria-label={t('overview')}>
            <ChevronLeft size={16} />
          </button>
          {title}
        </h2>
        {action}
      </div>
      {children}
    </div>
  );
}

export function SearchBox({
  q,
  set,
  placeholder,
}: {
  q: string;
  set: (s: string) => void;
  placeholder: string;
}) {
  return (
    <label className="bot-search">
      <Search size={16} />
      <input
        aria-label={placeholder}
        placeholder={placeholder}
        value={q}
        onChange={(e) => set(e.currentTarget.value)}
      />
      {q && (
        <button type="button" aria-label={t('botClearSearch')} onClick={() => set('')}>
          <X size={14} />
        </button>
      )}
    </label>
  );
}
export function Choice({
  label,
  value,
  onChange,
  items,
}: {
  label: string;
  value: string;
  onChange: (s: string) => void;
  items: [string, string][];
}) {
  return (
    <label className="bot-choice">
      <span>{items.find(([id]) => id === value)?.[1] || label}</span>
      <ChevronDown size={14} />
      <select aria-label={label} value={value} onChange={(e) => onChange(e.currentTarget.value)}>
        {items.map(([id, text]) => (
          <option key={id} value={id}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );
}
