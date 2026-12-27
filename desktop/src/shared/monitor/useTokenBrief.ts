import { useEffect, useState } from 'react';
import { readStatus } from '../../api/readStatus';
import type { WorkspaceApi } from '../../api/workspace';
import { dayBoundaries, readTokenActivity, shiftDay, tokenTotal, type ActivityDay } from './tokenActivity';

export function useTokenBrief(api: WorkspaceApi, space: string, scope: string, revision = 0) {
  const [reading, setReading] = useState<{ key: string; days: ActivityDay[] }>();
  const start = shiftDay(Date.now(), 0);
  const key = JSON.stringify([space, scope, start]);
  const days = reading?.key === key ? reading.days : undefined;
  useEffect(() => {
    let active = true;
    const boundaries = dayBoundaries(shiftDay(start, -6), start);
    void readStatus(async () => {
      const report = await readTokenActivity(api, space, scope, boundaries);
      if (report.devices?.some(device => !device.report)) throw Error('Incomplete usage report');
      return report.days;
    }, () => active).then(
      days => { if (active) setReading({ key, days }); },
      () => { if (active) setReading(old => old?.key === key ? old : { key, days: [] }); },
    );
    return () => {
      active = false;
    };
  }, [api, space, scope, revision, key, start]);
  const peak = Math.max(0, ...(days || []).map((day) => day.total_tokens ?? 0));
  const total = tokenTotal(days ?? []);
  const today = days?.at(-1);
  return { days, peak, total, today };
}
