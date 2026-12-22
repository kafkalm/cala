import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { archiveHosts, archivePager, type ArchiveFilter, type ArchiveRow } from './archive';

export function useArchive(projects: { id: string; name: string }[], filter?: ArchiveFilter) {
  // Snapshot refreshes can replace project objects without changing the query.
  const key =
    filter && JSON.stringify([archiveHosts(projects, filter.includeExact ? 'ALL' : filter.project), filter]);
  const [rows, setRows] = useState<ArchiveRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [more, setMore] = useState(false);
  const current = useRef<{
    next: ReturnType<typeof archivePager>;
    busy: boolean;
    restored: Set<string>;
  } | null>(null);
  const load = useCallback(async () => {
    const page = current.current;
    if (!page || page.busy) return;
    page.busy = true;
    setLoading(true);
    setError('');
    const result = await page.next();
    if (current.current !== page) return;
    setRows((items) => [...items, ...result.items.filter((item) => !page.restored.has(item.id))]);
    setMore(result.more);
    setLoading(false);
    if (result.error) setError(workspaceError(result.error));
    if (result.more) page.busy = false;
    else current.current = null;
  }, []);
  useLayoutEffect(() => {
    setRows([]);
    setError('');
    setMore(false);
    setLoading(!!key);
    if (!key) return;
    const [hosts, request]: [string[], ArchiveFilter] = JSON.parse(key);
    current.current = { next: archivePager(workspaceApi, hosts, request), busy: false, restored: new Set() };
    const timer = setTimeout(load, request.q ? 120 : 0);
    return () => {
      clearTimeout(timer);
      current.current = null;
    };
  }, [key, load]);
  function remove(id: string) {
    // A pinned deep link can be restored before its page finishes loading.
    current.current?.restored.add(id);
    setRows((rows) => rows.filter((r) => r.id !== id));
  }
  return { rows, loading, error, more, load, remove };
}
