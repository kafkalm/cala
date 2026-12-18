import { useEffect, useState } from 'react';
import type { WorkspaceApi } from '../../api/workspace';
import { dayBoundaries, readTokenActivity, shiftDay, type ActivityDay } from './tokenActivity';

export function useTokenBrief(api: WorkspaceApi, space: string, scope: string, revision = 0) {
  const [days, setDays] = useState<ActivityDay[]>();
  useEffect(() => {
    let active = true;
    const today = shiftDay(Date.now(), 0);
    readTokenActivity(api, space, scope, dayBoundaries(shiftDay(today, -6), today), 'none').then(
      (report) => {
        if (active) setDays(report.days);
      },
      () => {
        if (active) setDays([]);
      },
    );
    return () => {
      active = false;
    };
  }, [api, space, scope, revision]);
  const peak = Math.max(0, ...(days || []).map((day) => day.total_tokens ?? 0));
  const total = days?.every((day) => day.total_tokens !== null)
    ? days.reduce((sum, day) => sum + day.total_tokens!, 0)
    : null;
  const today = days?.at(-1);
  return { days, peak, total, today };
}
