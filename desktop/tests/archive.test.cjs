const test = require('node:test');
const assert = require('node:assert/strict');
const { buildSync } = require('esbuild');

function load(path) {
  const bundle = buildSync({
    entryPoints: [require.resolve(path)],
    bundle: true,
    platform: 'node',
    format: 'cjs',
    write: false,
  });
  const mod = { exports: {} };
  new Function('module', 'exports', bundle.outputFiles[0].text)(mod, mod.exports);
  return mod.exports;
}
const { archivePager, archiveHosts, findArchived, archiveDestination } = load('../src/shared/topics/archive.ts');
const { RecentMap } = load('../src/ui/RecentMap.ts');
const key = (host, id) => JSON.stringify([host, id]);
const row = (n) => ({ id: String(n), title: 'Issue ' + n, archived_at: n, project_id: 'app' });
const browse = { space: 'personal', project: 'ALL', q: '' };

test('archive merges bounded pages by date, even when one host finishes earlier', async () => {
  const hosts = archiveHosts(
    [{ id: 'app' }, { id: key('remote', 'app') }, { id: key('remote', 'other') }],
    'ALL',
  );
  assert.deepEqual(hosts, ['', 'remote']);
  const calls = [];
  const next = archivePager(
    async (operation, args) => {
      assert.equal(operation, 'archivePage');
      const { hostId, before_ms, before_id } = args;
      calls.push([hostId, before_id]);
      if (before_id) assert.equal(before_ms, Number(before_id));
      const first = before_ms ?? (hostId ? 163 : 164);
      const items = Array.from({ length: 50 }, (_, i) => row(first - 2 * (i + 1))).filter(
        (r) => r.archived_at > 0,
      );
      return { items, more: items.at(-1)?.archived_at > 2 };
    },
    hosts,
    browse,
  );
  const rows = [];
  for (let i = 0; i < 4; i++) {
    const page = await next();
    assert.ok(page.items.length <= 50);
    rows.push(...page.items);
    if (!page.more) break;
  }
  assert.deepEqual(
    rows.map((r) => r.archived_at),
    Array.from({ length: 162 }, (_, i) => 162 - i),
  );
  assert.equal(rows[1].id, key('remote', '161'));
  assert.equal(rows[1].project_id, key('remote', 'app'));
  assert.deepEqual(calls, [
    ['', undefined],
    ['remote', undefined],
    ['', '64'],
    ['remote', '63'],
  ]);
});

test('quick search sends the native project only to its owner and ranks exact matches on other hosts', async () => {
  const calls = [];
  const page = archivePager(
    async (_, args) => {
      calls.push(args);
      return { items: [], more: false };
    },
    ['', 'remote'],
    { ...browse, project: key('remote', 'app'), q: 'issue', kind: 'all', includeExact: true },
  );
  await page();
  assert.deepEqual(
    calls.map((a) => [a.hostId, a.project_id, a.include_exact]),
    [
      ['', undefined, true],
      ['remote', 'app', true],
    ],
  );
});

test('a failed archive host can retry without duplicating items and recent ids stay on their owner', async () => {
  const calls = [];
  const next = archivePager(
    async (_, args) => {
      calls.push(args);
      if (!args.hostId && calls.length === 1) throw Error('offline');
      return { items: [row(args.hostId ? 2 : 1)], more: false };
    },
    ['', 'remote', 'unrelated'],
    { ...browse, ids: ['1', key('remote', '2')], kind: 'all' },
  );
  const first = await next();
  assert.equal(first.error.message, 'offline');
  assert.equal(first.more, true);
  assert.equal(first.items[0].id, key('remote', '2'));
  const second = await next();
  assert.deepEqual(second.items, [row(1)]);
  assert.equal(second.more, false);
  assert.deepEqual(
    calls.map((a) => [a.hostId, JSON.parse(a.ids)]),
    [
      ['', ['1']],
      ['remote', ['2']],
      ['', ['1']],
    ],
  );
  const hit = await findArchived(
    async (_, args) => {
      assert.equal(args.hostId, 'remote');
      return { items: [{ ...row(2), topic_id: 'abc' }], more: false };
    },
    'personal',
    key('remote', '2'),
  );
  assert.equal(hit.topic_id, key('remote', 'abc'));
});

test('reading positions and card states retain only the last 200 interactions', () => {
  const state = new RecentMap(200);
  for (let i = 0; i < 10000; i++) state.set(String(i), i);
  state.set('9800', -1);
  state.set('10000', 10000);
  assert.equal(state.size, 200);
  assert.equal(state.get('9800'), -1);
  assert.equal(state.has('9801'), false);
});

test('Go To opens the matching message on the correct device', async () => {
  const session = { ...row(1), topic_id: 'topic', status: 'completed', event_id: 17, snippet: 'matching reply' };
  const next = archivePager(
    async () => ({ items: [{ ...session, archived_at: null }], more: false }),
    ['remote'],
    { ...browse, kind: 'task', q: 'reply' },
  );
  const [active] = (await next()).items.map((item) => archiveDestination(item, [], 'reply'));
  assert.equal(active.kind, 'task');
  assert.equal(active.id, key('remote', '1'));
  assert.equal(active.topicId, key('remote', 'topic'));
  assert.deepEqual(active.match, { task: active.id, event: 17, query: 'reply' });
  assert.equal(active.snippet, 'matching reply');
  assert.equal(active.status, 'completed');
  assert.equal(active.archived, false);
});
