import { useCallback, useEffect, useRef, useState } from 'react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { offlineScope, projectSnapshot, readWorkspace, saveWorkspace } from '../../api/offline';
import { pollWhileVisible, workspaceReader } from './workspacePolling';
import type { BoardProgress, Snapshot } from './boardModel';

// Board is keyed by Space. Project selection only changes the local view.
export function useWorkspaceSnapshot(
  space: string,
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
  const pairing = offlineScope();
  const [reader] = useState(() =>
    workspaceReader(
      () =>
        workspaceApi<Snapshot | { unchanged: true } | { progress: BoardProgress }>('snapshot', {
          id: space,
          ...cursor.current,
        }),
      (snap) => {
        if (!mounted.current) return;
        setSyncError('');
        if (pairing) lastSync.current = Date.now();
        if ('unchanged' in snap) return;
        if ('progress' in snap) {
          setProgress(snap.progress);
          return;
        }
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
      void readWorkspace<Snapshot>('board.' + space)
        .then((cached) => {
          if (!mounted.current || !cached) return;
          setSnapshot((current) => current ?? cached);
          lastSync.current ??= cached.snapshot_at;
        })
        .catch(() => {});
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
