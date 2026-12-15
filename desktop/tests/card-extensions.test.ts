import { test } from 'node:test';
import { currentLocale, selectLocale } from '../src/i18n/catalog.cjs';
import assert from 'node:assert/strict';
import {
  browseExtensions,
  defaultExtensions,
  cardItems,
  moveSetting,
  settingZone,
  type ExtensionSetting,
  alarming,
  type ExtensionItem,
} from '../src/features/topics/cardExtensionModel.ts';

function row(extension: string, id = extension): ExtensionItem {
  return { extension, id, label: id, text: 'ok' };
}
const device = row('device'),
  git = row('git'),
  pr = row('sources', 'pr'),
  issue = row('sources', 'issue');
const sources = { items: [pr, issue], total: 21, alerts: 0 };
test('GitHub is searchable as Sources and enriches one localized link', () => {
  const locale = currentLocale();
  try {
    selectLocale('zh-CN');
    const rows = defaultExtensions.map((id) => ({ id, enabled: true }));
    for (const query of ['github', 'PR', 'GitHub Issue', '关联来源']) {
      assert.ok(browseExtensions(rows, query, 'builtin', 'enabled').builtin.some((row) => row.id === 'sources'));
    }
    const items = [
      { ...pr, provider: 'sources', text: 'Merged' },
      { ...issue, provider: 'other', text: 'Open' },
    ];
    const result = cardItems(['sources'], [], { items, total: 2, alerts: 0 });
    assert.equal(result.below_title.visible[0]?.text, '已合并');
    assert.equal(result.below_title.items[1].text, 'Open');
    assert.equal(items[0].text, 'Merged');
    assert.equal(result.below_title.total, 2);
    assert.equal(result.below_title.visible.length, 1);
  } finally {
    selectLocale(locale);
  }
});
test('the catalog excludes progress and empty zones disappear', () => {
  assert.deepEqual(defaultExtensions, ['sources', 'git', 'device', 'timing', 'usage', 'agent']);
  assert.equal(cardItems([], []).below_title.total, 0);
  const result = cardItems(['device'], [git, device]);
  assert.deepEqual(result.below_title.visible, []);
  assert.deepEqual(result.footer.visible, [device]);
  assert.equal(result.footer.total, 1);
  assert.equal(result.footer.wide.count, 0);
});
test('only the project order and zones determine the summary and detail order', () => {
  const order = ['git', 'sources', 'timing', 'device'];
  const result = cardItems(order, [device, git, row('timing')], sources);
  assert.deepEqual(result.below_title.visible, [git, pr]);
  assert.deepEqual(result.footer.visible, [row('timing'), device]);
  assert.deepEqual(result.below_title.items, [git, pr, issue]);
  assert.equal(result.below_title.total, 22);
  assert.equal(result.below_title.wide.count, 20);
  assert.equal(result.below_title.narrow.count, 21);
});
test('each zone counts its own hidden items and alerts', () => {
  const ci = row('ci');
  const usage = { ...row('usage'), tone: 'danger' };
  const result = cardItems(
    ['sources', 'git', 'device', 'timing', 'usage', 'agent', 'ci'],
    [pr, git, device, row('timing'), usage, row('agent'), ci],
  );
  assert.deepEqual(result.below_title.visible, [pr, git]);
  assert.deepEqual(result.footer.visible, [device, row('timing'), usage]);
  assert.deepEqual(result.below_title.wide, { count: 1, alert: false });
  assert.deepEqual(result.below_title.narrow, { count: 2, alert: false });
  assert.deepEqual(result.footer.wide, { count: 1, alert: false });
  assert.deepEqual(result.footer.narrow, { count: 2, alert: true });
  assert.equal(alarming({ ...usage, error: 'temporary' }), false);
});
test('off-card results follow project placement even when split across zones', () => {
  const extra = {
    items: [pr, issue, row('ci', 'job')],
    total: 28,
    alerts: 3,
    by_extension: { sources: { total: 21, alerts: 3 }, ci: { total: 7, alerts: 0 } },
  };
  const result = cardItems(['sources', 'ci', 'device'], [device], extra, { sources: 'footer' });
  assert.deepEqual(result.below_title.wide, { count: 6, alert: false });
  assert.deepEqual(result.footer.wide, { count: 20, alert: true });
  assert.equal(result.footer.total, 22);
  assert.equal(result.below_title.total, 7);
});
test('prefer distinct extensions and fill remaining footer slots from the same provider', () => {
  const tests = row('ci', 'tests'),
    coverage = row('ci', 'coverage'),
    build = row('ci', 'build');
  const ci = { items: [tests, coverage, build], total: 3, alerts: 0 };
  const positions = { ci: 'footer' } as const;
  assert.deepEqual(cardItems(['ci', 'device'], [device], ci, positions).footer.visible, [tests, device, coverage]);
  assert.deepEqual(cardItems(['ci'], [], ci, positions).footer.visible, [tests, coverage, build]);
  assert.deepEqual(cardItems(['ci'], [], ci).below_title.visible, [tests, coverage]);
});
test('moving across zones preserves disabled entries and restores the declared default on return', () => {
  const before: ExtensionSetting[] = [
    { id: 'sources', enabled: true },
    { id: 'test.provider', enabled: true, input: 'source' },
    { id: 'git', enabled: false },
    { id: 'budget', enabled: true, default_zone: 'footer' },
    { id: 'device', enabled: true },
  ];
  const moved = moveSetting(before, 'budget', 'below_title', 0);
  assert.equal(moved[0].id, 'budget');
  assert.equal(settingZone(moved[0]), 'below_title');
  assert.equal(settingZone(before[3]), 'footer');
  assert.equal(moved[3].enabled, false);
  assert.equal(moveSetting(before, 'test.provider', 'footer', 0), before);
  const back = moveSetting(moved, 'budget', 'footer', 1);
  assert.equal(back.at(-1)?.zone, undefined);
  assert.equal(settingZone(back.at(-1)!), 'footer');
  const empty = moveSetting([{ id: 'git', enabled: true }], 'git', 'footer', 0);
  assert.equal(empty[0].zone, 'footer');
});

test('catalog groups are alphabetic without reordering the project, including localized names', () => {
  const locale = currentLocale();
  const rows = [
    { id: 'z', name: 'CI 10', enabled: true },
    ...defaultExtensions.map((id) => ({ id, enabled: true })),
    { id: 'a', name: 'ci 2', enabled: false },
  ];
  try {
    selectLocale('zh-CN');
    const groups = browseExtensions(rows, '', 'all', 'all');
    assert.deepEqual(
      groups.builtin.map((r) => r.id),
      ['agent', 'git', 'usage', 'sources', 'timing', 'device'],
    );
    assert.deepEqual(
      groups.community.map((r) => r.id),
      ['a', 'z'],
    );
    selectLocale('en');
    assert.deepEqual(
      browseExtensions(rows, '', 'all', 'all').builtin.map((r) => r.id),
      ['agent', 'timing', 'device', 'git', 'sources', 'usage'],
    );
    assert.deepEqual(
      rows.map((r) => r.id),
      ['z', ...defaultExtensions, 'a'],
    );
  } finally {
    selectLocale(locale);
  }
});
test('search combines source and state with name, identifier, author and domain', () => {
  const rows = Array.from({ length: 1000 }, (_, i) => ({
    id: 'org.' + i,
    name: 'Check ' + i,
    author: 'North Labs',
    origins: ['https://build.example.org'],
    enabled: i % 2 === 0,
  }));
  assert.equal(browseExtensions(rows, '', 'community', 'enabled').community.length, 500);
  assert.equal(browseExtensions(rows, '', 'builtin', 'all').community.length, 0);
  assert.deepEqual(
    browseExtensions(rows, '  north  CheCK BUILD.example org.999  ', 'community', 'disabled').community,
    [rows[999]],
  );
  assert.deepEqual(browseExtensions(rows, 'org.999', 'all', 'enabled').community, []);
  assert.deepEqual(browseExtensions([], 'anything', 'all', 'all'), { builtin: [], community: [] });
});
