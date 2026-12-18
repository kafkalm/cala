import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fitRows } from '../src/shared/bot/useOverviewRows.ts';

test('overview allocates the measured space left after headings and three file previews', () => {
  const rows = (height: number) => fitRows(height, 21, 124, 44, 39);
  assert.deepEqual(rows(424.9), { activity: 6, schedules: 4 });
  assert.deepEqual(rows(388.9), { activity: 5, schedules: 4 });
  assert.deepEqual(rows(324.9), { activity: 4, schedules: 3 });
  assert.deepEqual(fitRows(424.9, 1, 124, 44, 39), { activity: 1, schedules: 9 });
  assert.deepEqual(fitRows(424.9, 0, 124, 0, 39), { activity: 0, schedules: 10 });
  assert.deepEqual(fitRows(424.9, 21, 0, 44, 0), { activity: 9, schedules: 0 });
  assert.deepEqual(fitRows(0, 0, 0, 0, 0), { activity: 0, schedules: 0 });
  assert.deepEqual(rows(50), { activity: 1, schedules: 1 });
});

test('whenever both sections fit, the overview uses every available whole row without overflowing', () => {
  for (const [job, plan] of [[44, 39], [48, 44], [47.5, 41.25]]) {
    for (let h = job + plan; h < 1400; h++) {
      const { activity, schedules } = fitRows(h, 1000, 1000, job, plan);
      const free = h - activity * job - schedules * plan;
      assert.ok(free >= 0 && free < Math.min(job, plan));
      assert.ok(activity >= 1 && schedules >= 1);
    }
  }
});
