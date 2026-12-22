import { useEffect, useState } from 'react';
import { workspaceApi } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { pollWhileVisible } from '../../shared/spaces/workspacePolling';

type Reading = { total_tokens: number | null; output_tokens_per_second: number | null };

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
        const result = await workspaceApi<Reading>('workspaceMonitor', {
          space,
          executor: project?.hostId,
          project_id: project?.id,
          calendar_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
          from_ms: start.getTime(),
          to_ms: end.getTime(),
        });
        completedDay = start.getTime();
        if (current)
          setReading((previous) =>
            previous &&
            previous.total_tokens === result.total_tokens &&
            previous.output_tokens_per_second === result.output_tokens_per_second
              ? previous
              : result,
          );
      },
      () => setReading(undefined),
    );
    return () => {
      current = false;
      stop();
    };
  }, [space, projectId, enabled, revision]);
  return reading;
}
