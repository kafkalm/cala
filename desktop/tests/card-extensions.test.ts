import { test } from 'node:test';
import { currentLocale, selectLocale } from '../src/i18n/catalog.cjs';
import assert from 'node:assert/strict';
import {
  browseExtensions,
  defaultExtensions,
  cardItems,
  moveSetting,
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
test('GitHub is searchable as Sources and enriches one localized, pinnable link', () => {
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
    const result = cardItems(['sources'], [], { items, total: 2, alerts: 0 }, [pr.id]);
    assert.equal(result.first?.text, '已合并');
    assert.equal(result.items[1].text, 'Open');
    assert.equal(items[0].text, 'Merged');
    assert.equal(result.total, 2);
    assert.equal(result.second, undefined);
  } finally {
    selectLocale(locale);
  }
});
test('empty and disabled providers take no slots; stable pin precedes project order', () => {
  const order = ['sources', 'git', 'device'];
  assert.equal(cardItems([], []).total, 0);
  assert.equal(cardItems(['git'], [device]).first, undefined);
  assert.equal(cardItems(order, [device]).first, device);
  const pin = cardItems(order, [device, git], sources, ['device']);
  assert.equal(pin.first, device);
  assert.equal(pin.second, pr);
  assert.equal(pin.total, 23);
  assert.deepEqual(pin.items, [pr, issue, git, device]);
  assert.equal(cardItems(order, [device, git], sources, ['missing']).first, pr);
});
test('a hidden source can be pinned without exposing all sources in a snapshot', () => {
  const last = row('sources', '21');
  const pinned = cardItems(['sources'], [], { ...sources, items: [pr, issue, last] }, ['21']);
  assert.equal(pinned.first, last);
  assert.equal(pinned.total, 21);
  assert.equal(pinned.second, undefined);
});
test('two pins respect selection order and do not rearrange the detail list', () => {
  const order = ['sources', 'git', 'device'];
  const both = cardItems(order, [device, git], sources, ['device', 'git']);
  assert.equal(both.first, device);
  assert.equal(both.second, git);
  assert.deepEqual(both.items, [pr, issue, git, device]);
  assert.deepEqual(cardItems(order, [git], sources, ['device', 'git']).pinned, [git]);
  assert.equal(cardItems(order, [git], sources, ['git']).second, pr);
  const twoSources = cardItems(order, [device], sources, [issue.id, pr.id]);
  assert.equal(twoSources.first, issue);
  assert.equal(twoSources.second, pr);
  assert.equal(twoSources.total, 22);
});
test('prefer distinct providers, then a second result from the same provider', () => {
  const tests = row('ci', 'tests'),
    coverage = row('ci', 'coverage');
  const ci = { items: [tests, coverage], total: 2, alerts: 0 };
  assert.equal(cardItems(['ci', 'device'], [device], ci).second, device);
  assert.equal(cardItems(['ci'], [], ci).second, coverage);
  assert.equal(alarming({ ...tests, tone: 'danger', error: 'temporary' }), false);
  assert.equal(alarming({ ...tests, tone: 'danger' }), true);
});
test('reordering preserves disabled entries and does not mutate the saved list', () => {
  const before = [
    { id: 'git', enabled: false },
    { id: 'device', enabled: true },
    { id: 'usage', enabled: true },
  ];
  assert.deepEqual(moveSetting(before, 2, 0), [before[2], before[0], before[1]]);
  assert.equal(before[0].id, 'git');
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
      ['agent', 'git', 'usage', 'sources', 'timing', 'progress', 'device'],
    );
    assert.deepEqual(
      groups.community.map((r) => r.id),
      ['a', 'z'],
    );
    selectLocale('en');
    assert.deepEqual(
      browseExtensions(rows, '', 'all', 'all').builtin.map((r) => r.id),
      ['agent', 'timing', 'device', 'git', 'progress', 'sources', 'usage'],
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
