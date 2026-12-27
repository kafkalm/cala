import { useCallback, useEffect, useRef, useState } from 'react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { offlineScope, projectSnapshot, readWorkspace, saveWorkspace } from '../../api/offline';
import { pollWhileVisible, workspaceReader } from './workspacePolling';
import { retainUnavailable, type BoardProgress, type Snapshot } from './boardModel';

// Project selection hints which Git cache to refresh on the next Space read.
export function useWorkspaceSnapshot(
  space: string,
  project: string,
  reconcileProjects: ((projects: Snapshot['projects']) => void) | undefined,
  setActiveTask: (update: (id: string) => string) => void,
  receiveTasks?: (tasks: Snapshot['tasks']) => void,
) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  // This timestamp is only shown on a subsequent connection failure.
  const lastSync = useRef<number | undefined>(undefined);
  const [syncError, setSyncError] = useState('');
  const reportSyncError = (error: unknown) => setSyncError(workspaceError(error));
  const mounted = useRef(false);
  const [progress, setProgress] = useState<BoardProgress>();
  const cursor = useRef<Pick<Snapshot, 'revision' | 'progress_key'>>({});
  const hasRunning = useRef(false);
  const gitFocus = useRef<string | undefined>(undefined);
  useEffect(() => {
    const focus = () => { gitFocus.current = project; };
    focus();
    window.addEventListener('focus', focus);
    window.addEventListener('online', focus);
    document.addEventListener('visibilitychange', focus, true);
    return () => {
      window.removeEventListener('focus', focus);
      window.removeEventListener('online', focus);
      document.removeEventListener('visibilitychange', focus, true);
    };
  }, [project]);
  const pairing = offlineScope();
  const latest = useRef(snapshot);
  latest.current = snapshot;
  const cachedBoard = useRef<Promise<void> | undefined>(undefined);
  const [reader] = useState(() =>
    workspaceReader(
      async () => {
        const git_focus = gitFocus.current;
        gitFocus.current = undefined;
        const result = await workspaceApi<Snapshot | { unchanged: true } | { progress: BoardProgress }>('snapshot', {
          id: space,
          git_focus,
          ...cursor.current,
        });
        if ('unavailable' in result && result.unavailable?.length && !latest.current)
          await cachedBoard.current;
        return result;
      },
      (snap) => {
        if (!mounted.current) return;
        setSyncError('');
        if (pairing) lastSync.current = Date.now();
        if ('unchanged' in snap) return;
        if ('progress' in snap) {
          setProgress(snap.progress);
          return;
        }
        snap = retainUnavailable(snap, latest.current);
        latest.current = snap;
        cursor.current = { revision: snap.revision, progress_key: snap.progress_key };
        hasRunning.current = !!snap.progress_key && snap.tasks.some((task) => task.status === 'running');
        setProgress(undefined);
        receiveTasks?.(snap.tasks);
        setSnapshot(snap);
        setActiveTask((id) => (id && !snap.tasks.some((t) => t.id === id) ? '' : id));
        if (!pairing) return;
        reconcileProjects?.(snap.projects);
        void saveWorkspace('board.' + space, projectSnapshot(snap), pairing).catch(() => {});
      },
    ),
  );
  useEffect(() => {
    mounted.current = true;
    if (pairing)
      cachedBoard.current = readWorkspace<Snapshot>('board.' + space)
        .then((cached) => {
          if (!mounted.current || !cached || latest.current) return;
          latest.current = cached;
          setSnapshot((current) => current ?? cached);
          lastSync.current ??= cached.snapshot_at;
        })
        .catch(() => undefined);
    const stop = pollWhileVisible(reader.poll, reportSyncError, () => (hasRunning.current ? 1200 : 3500));
    return () => {
      mounted.current = false;
      stop();
    };
  }, [reader, space]);
  const poll = () => reader.poll().catch(reportSyncError);
  // After a confirmed write, a failed snapshot belongs to the connection notice.
  // The next successful read clears it without replaying the write.
  const refresh = useCallback(() => {
    cursor.current = {};
    return reader.refresh();
  }, [reader]);
  const syncAfterWrite = () => refresh().catch(reportSyncError);
  return {
    snapshot,
    progress,
    setSnapshot,
    invalidate: () => {
      cursor.current = {};
      reader.invalidate();
    },
    refresh,
    poll,
    syncAfterWrite,
    lastSync: lastSync.current,
    syncError,
  };
}
