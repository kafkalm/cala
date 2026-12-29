import test from 'node:test';
import assert from 'node:assert/strict';
import {
  formatCountdown,
  normalizeRoute,
  normalizeRouteDetail,
} from '../src/shared/settings/feishuRoute.ts';

test('normalizeRoute maps legacy channels and single project into multi-project shape', () => {
  const legacyChannels = normalizeRoute({ role: 'channels', visibility: 'private' });
  assert.deepEqual(legacyChannels, {
    role: 'project',
    project_ids: [],
    visibility: 'private',
    grant: null,
    authorization: undefined,
  });

  const legacySingle = normalizeRoute({ role: 'project', project: 'p1', visibility: 'original' });
  assert.deepEqual(legacySingle, {
    role: 'project',
    project_ids: ['p1'],
    visibility: 'original',
    grant: null,
    authorization: undefined,
  });

  const personal = normalizeRoute({
    role: 'personal',
    project_ids: ['p1'],
    visibility: 'original',
    grant: 'g1',
    authorization: { phase: 'connected', canSend: false },
  });
  assert.equal(personal.role, 'personal');
  assert.deepEqual(personal.project_ids, ['p1']);
  assert.equal(personal.visibility, 'original');
  assert.equal(personal.grant, 'g1');
  assert.equal(personal.authorization?.canSend, false);
});

test('normalizeRouteDetail preserves project icons, spaces, bound groups and group_names', () => {
  const detail = normalizeRouteDetail({
    role: 'project',
    project_ids: ['p1', 'p2'],
    group_names: { oc_1: 'Polaris Dev' },
    projects: [
      { id: 'p1', name: 'Polaris', icon: '🧭', space: 'Design', groups: ['oc_1', 'oc_2'] },
      { id: 'p2', name: 'Growth', space: 'Engineering' },
    ],
  });
  assert.deepEqual(detail.project_ids, ['p1', 'p2']);
  assert.deepEqual(detail.group_names, { oc_1: 'Polaris Dev' });
  assert.deepEqual(detail.projects, [
    { id: 'p1', name: 'Polaris', icon: '🧭', space: 'Design', groups: ['oc_1', 'oc_2'] },
    { id: 'p2', name: 'Growth', icon: null, space: 'Engineering', groups: [] },
  ]);
});

test('formatCountdown clamps at 00:00 and pads minutes and seconds', () => {
  assert.equal(formatCountdown(undefined, 1000), '');
  assert.equal(formatCountdown(1000 + 272_000, 1000), '04:32');
  assert.equal(formatCountdown(500, 1000), '00:00');
});
