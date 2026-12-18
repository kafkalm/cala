import { useEffect, useState } from 'react';
import { workspaceApi } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { pollWhileVisible } from '../../shared/spaces/workspacePolling';

type Reading = { total_tokens: number | null; complete: boolean; output_tokens_per_second: number | null };

export function useWorkspaceTelemetry(space: string, projectId: string, enabled: boolean) {
  const [reading, setReading] = useState<Reading>();
  useEffect(() => {
    setReading(undefined);
    if (!enabled) return;
    const project = projectId === 'ALL' ? undefined : workspaceRef(projectId);
    let current = true;
    const stop = pollWhileVisible(
      async () => {
        const start = new Date();
        start.setHours(0, 0, 0, 0);
        const end = new Date(start);
        end.setDate(end.getDate() + 1);
        const result = await workspaceApi<Reading>('workspaceMonitor', {
          space,
          executor: project?.hostId,
          project_id: project?.id,
          from_ms: start.getTime(),
          to_ms: end.getTime(),
        });
        if (current) setReading(result);
      },
      () => setReading(undefined),
    );
    return () => {
      current = false;
      stop();
    };
  }, [space, projectId, enabled]);
  return reading;
}
