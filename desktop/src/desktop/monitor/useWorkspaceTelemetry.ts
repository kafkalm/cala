import { useEffect, useState } from 'react';
import { workspaceApi } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { pollWhileVisible } from '../../shared/spaces/workspacePolling';

type Reading = { day: number; total_tokens: number | null; output_tokens_per_second: number | null };

export function useWorkspaceTelemetry(space: string, projectId: string, enabled: boolean, revision?: string) {
  const [reading, setReading] = useState<Reading>();
  useEffect(() => setReading(undefined), [space, projectId, enabled]);
  useEffect(() => {
    if (!enabled) return;
    // A stable local board revision covers all ledger commits. A new day
    // still changes the query, even without writes while the app was asleep.
    let completedDay: number | undefined;
    const project = projectId === 'ALL' ? undefined : workspaceRef(projectId);
    let current = true;
    const stop = pollWhileVisible(
      async () => {
        const start = new Date();
        start.setHours(0, 0, 0, 0);
        if (revision && completedDay === start.getTime()) return;
        const end = new Date(start);
        end.setDate(end.getDate() + 1);
        const result = await workspaceApi<Omit<Reading, 'day'> & { devices?: { available: boolean }[] }>('workspaceMonitor', {
          space,
          executor: project?.hostId,
          project_id: project?.id,
          calendar_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
          from_ms: start.getTime(),
          to_ms: end.getTime(),
        });
        // A subtotal from responsive devices cannot replace the workspace total.
        if (result.devices?.some(device => device.available === false)) {
          if (current) setReading(prev => prev?.day === start.getTime() ? prev : undefined);
          return;
        }
        completedDay = start.getTime();
        if (current)
          setReading((previous) =>
            previous?.day === start.getTime() &&
            previous.total_tokens === result.total_tokens &&
            previous.output_tokens_per_second === result.output_tokens_per_second
              ? previous
              : { ...result, day: start.getTime() },
          );
      },
      () => {
        const day = new Date().setHours(0, 0, 0, 0);
        setReading(prev => prev?.day === day ? prev : undefined);
      },
    );
    return () => {
      current = false;
      stop();
    };
  }, [space, projectId, enabled, revision]);
  return reading;
}
