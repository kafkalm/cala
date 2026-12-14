import { useEffect, useRef, useState } from 'react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { nativeMobile } from '../../api/mobileHost';
import { projectSnapshot, readWorkspace, saveWorkspace } from '../../api/mobileCache';
import { pollWhileVisible, workspaceReader } from './workspacePolling';
import type { Snapshot } from './boardModel';

// Board is keyed by Space. Project selection only changes the local view.
export function useWorkspaceSnapshot(
  space: string,
  setMobileProject: (update: (id: string) => string) => void,
  setActiveTask: (update: (id: string) => string) => void,
) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [lastSync, setLastSync] = useState<number>();
  const [syncError, setSyncError] = useState('');
  const reportSyncError = (error: unknown) => setSyncError(workspaceError(error));
  const mounted = useRef(false);
  const pairing = nativeMobile?.scope;
  const [reader] = useState(() =>
    workspaceReader(
      () => workspaceApi<Snapshot>('snapshot', { id: space }),
      (snap) => {
        if (!mounted.current) return;
        setSnapshot(snap);
        setSyncError('');
        if (!pairing) return;
        setLastSync(Date.now());
        setMobileProject((id) => (id && !snap.projects.some((p) => p.id === id) ? '' : id));
        setActiveTask((id) => (id && !snap.tasks.some((t) => t.id === id) ? '' : id));
        void saveWorkspace('board.' + space, projectSnapshot(snap), pairing).catch(() => {});
      },
    ),
  );
  useEffect(() => {
    mounted.current = true;
    if (nativeMobile?.scope)
      void readWorkspace<Snapshot>('board.' + space)
        .then((cached) => {
          if (!mounted.current || !cached) return;
          setSnapshot((current) => current ?? cached);
          setLastSync((current) => current ?? cached.snapshot_at);
        })
        .catch(() => {});
    const stop = pollWhileVisible(reader.poll, reportSyncError);
    return () => {
      mounted.current = false;
      stop();
    };
  }, [reader, space]);
  const poll = () => reader.poll().catch(reportSyncError);
  // After a confirmed write, a failed snapshot belongs to the connection notice.
  // The next successful read clears it without replaying the write.
  const syncAfterWrite = () => reader.refresh().catch(reportSyncError);
  return { snapshot, setSnapshot, invalidate: reader.invalidate, refresh: reader.refresh, poll, syncAfterWrite, lastSync, syncError };
}
