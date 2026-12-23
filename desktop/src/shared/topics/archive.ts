import type { WorkspaceApi } from '../../api/workspace';
import { workspaceKey, workspaceRef } from '../../api/workspaceSnapshot';
import type { Destination } from '../navigation/useGoTo';

export type ArchiveRow = {
  id: string;
  title: string;
  project_id: string;
  archived_at: number | null;
  event_id?: number;
  snippet?: string;
  status?: string;
  topic_id?: string;
  topic_title?: string;
};
type Page = { items: ArchiveRow[]; more: boolean };
type Project = { id: string; name: string };
export type ArchiveFilter = {
  space: string;
  project: string;
  q: string;
  kind?: string;
  ids?: string[];
  includeExact?: boolean;
};

function qualify(host: string, item: ArchiveRow): ArchiveRow {
  if (!host) return item;
  return {
    ...item,
    id: workspaceKey(host, item.id),
    project_id: workspaceKey(host, item.project_id),
    topic_id: item.topic_id && workspaceKey(host, item.topic_id),
  };
}

export function archiveDestination(item: ArchiveRow, projects: Project[], query = ''): Destination {
  const project = projects.find((p) => p.id === item.project_id)?.name || item.project_id;
  return {
    id: item.id,
    title: item.title,
    topicId: item.topic_id,
    kind: item.topic_id ? 'task' : 'topic',
    context: item.topic_id ? project + ' / ' + item.topic_title : project,
    projectId: item.project_id,
    match: item.event_id && query ? { task: item.id, event: item.event_id, query } : undefined,
    snippet: item.snippet,
    status: item.archived_at == null ? item.status : 'archived',
    archived: item.archived_at != null,
  };
}

export async function findArchived(api: WorkspaceApi, space: string, key: string) {
  const { hostId, id } = workspaceRef(key);
  const result = await api<Page>('archivePage', { space, hostId, kind: 'all', ids: JSON.stringify([id]) });
  return result.items[0] && qualify(hostId, result.items[0]);
}

export function archiveHosts(projects: Project[], scope: string) {
  return scope === 'ALL'
    ? [...new Set(projects.map((p) => workspaceRef(p.id).hostId))]
    : [workspaceRef(scope).hostId];
}

// Keep at most one unfinished page per device. A slower device must not
// cause its newer rows to be inserted above the user's scroll position.
export function archivePager(api: WorkspaceApi, hosts: string[], filter: ArchiveFilter) {
  const { space, q, kind, project, ids, includeExact } = filter;
  const selected = project === 'ALL' ? undefined : workspaceRef(project);
  const sources = hosts.map((hostId) => {
    const keys = ids
      ?.map(workspaceRef)
      .filter((key) => key.hostId === hostId)
      .map((key) => key.id);
    return {
      args: {
        hostId,
        space,
        q,
        ...(kind && { kind }),
        ...(keys && { ids: JSON.stringify(keys) }),
        ...(selected?.hostId === hostId && { project_id: selected.id }),
        ...(includeExact && { include_exact: true }),
      },
      cursor: {} as { before_ms?: number; before_id?: string; offset?: number },
      more: !keys || keys.length > 0,
      rows: [] as ArchiveRow[],
    };
  });
  return async () => {
    let error: unknown;
    const items: ArchiveRow[] = [];
    // A device's page can run out in the middle of the merged page. Read its
    // next head before comparing dates again, otherwise rows may be skipped.
    do {
      await Promise.all(
        sources.map(async (source) => {
          if (source.rows.length || !source.more) return;
          try {
            const { items, more } = await api<Page>('archivePage', { ...source.args, ...source.cursor });
            source.rows = items;
            source.more = more && items.length > 0;
            const last = items.at(-1);
            if (last)
              source.cursor = kind
                ? { offset: (source.cursor.offset ?? 0) + items.length }
                : { before_ms: last.archived_at!, before_id: last.id };
          } catch (e) {
            error = e;
          }
        }),
      );
      if (kind) {
        for (const { args, rows } of sources) {
          for (const row of rows.splice(0)) items.push(qualify(args.hostId, row));
        }
      } else {
        const ready = sources.filter((s) => s.rows.length);
        while (ready.length && items.length < 50) {
          const first = ready.reduce((a, b) => (a.rows[0].archived_at! >= b.rows[0].archived_at! ? a : b));
          items.push(qualify(first.args.hostId, first.rows.shift()!));
          if (!first.rows.length) {
            if (first.more) break;
            ready.splice(ready.indexOf(first), 1);
          }
        }
      }
    } while (!kind && !error && items.length < 50 && sources.some((s) => s.more));
    return { items, more: sources.some((s) => s.more || s.rows.length), error };
  };
}
