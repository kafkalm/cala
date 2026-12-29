const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { buildSync } = require('esbuild');

function loadModule(rel) {
  const code = buildSync({
    entryPoints: [path.join(__dirname, rel)],
    bundle: true,
    platform: 'node',
    format: 'cjs',
    write: false,
  }).outputFiles[0].text;
  const loaded = { exports: {} };
  new Function('module', 'exports', 'require', code)(loaded, loaded.exports, require);
  return loaded.exports;
}

const { indexBoard } = loadModule('../src/shared/spaces/boardModel.ts');
const {
  formatBadgeCount,
  hasProjectActivity,
  projectPeekItems,
  railIndicatorTone,
  sumProjectCounts,
} = loadModule('../src/desktop/projects/projectActivity.ts');

test('sidebar project activity helpers aggregate counts and format large numbers', () => {
  assert.equal(hasProjectActivity({ total: 4, working: 0, attention: 0 }), false);
  assert.equal(hasProjectActivity({ total: 4, working: 1, attention: 0 }), true);
  assert.equal(hasProjectActivity({ total: 2, working: 0, attention: 0, unread: 1 }), true);
  assert.equal(hasProjectActivity({ total: 2, working: 0, attention: 0, merge: 1 }), true);
  assert.equal(formatBadgeCount(99), '99');
  assert.equal(formatBadgeCount(100), '99+');
  assert.equal(railIndicatorTone({ total: 2, working: 0, attention: 0 }), null);
  assert.equal(railIndicatorTone({ total: 2, working: 0, attention: 0, unread: 1 }), 'unread');
  assert.equal(railIndicatorTone({ total: 2, working: 2, attention: 0, unread: 1 }), 'unread');
  assert.equal(railIndicatorTone({ merge: 1 }), null);
  assert.equal(railIndicatorTone({ working: 2, merge: 1 }), 'working');
  assert.equal(railIndicatorTone({ working: 2, merge: 1, unread: 1 }), 'unread');
  assert.equal(railIndicatorTone({ total: 2, working: 2, attention: 1, unread: 1 }), 'attention');

  const counts = new Map([
    ['a', { total: 4, working: 2, attention: 1 }],
    ['b', { total: 3, working: 1, attention: 0, merge: 1, unread: 2 }],
  ]);
  assert.deepEqual(sumProjectCounts(['a', 'b', 'missing'], counts), {
    total: 7,
    working: 3,
    attention: 1,
    merge: 1,
    unread: 2,
  });
});

test('projectPeekItems orders by priority, applies live progress, and reports overflow', () => {
  const snapshot = {
    projects: [{ id: 'p1', name: 'seller_data_harness', default_agent: 'codex' }],
    topics: [
      { id: 't-unread', project_id: 'p1', title: 'Unread done', status: 'done', git: { state: 'merged' } },
      { id: 't-merge', project_id: 'p1', title: 'Pending merge', status: 'done', git: { state: 'pending', target: 'main' } },
      { id: 't-work-1', project_id: 'p1', title: 'Working one', status: 'working' },
      { id: 't-work-2', project_id: 'p1', title: 'Working two', status: 'working' },
      { id: 't-attn', project_id: 'p1', title: 'Needs approval', status: 'needs_you' },
      { id: 't-arch', project_id: 'p1', title: 'Archived', status: 'archived' },
    ],
    tasks: [
      { id: 'k-unread', topic_id: 't-unread', title: 'Unread done', status: 'completed', unread_event: 9, session: { agent: 'codex' } },
      { id: 'k-merge', topic_id: 't-merge', title: 'Pending merge', status: 'completed', session: { agent: 'codex' } },
      { id: 'k-work-1', topic_id: 't-work-1', title: 'Working one', status: 'running', session: { agent: 'codex' }, preview: { kind: 'text', text: 'stale' } },
      { id: 'k-work-2', topic_id: 't-work-2', title: 'Working two', status: 'running', session: { agent: 'claude' }, preview: { kind: 'tool', action: 'run', text: 'pytest' } },
      { id: 'k-attn', topic_id: 't-attn', title: 'Needs approval', status: 'waiting_for_approval', session: { agent: 'codex' }, attention: { id: 'a1', kind: 'approval', title: 'Run deploy' } },
    ],
  };

  const index = indexBoard(snapshot);
  const { items, overflow } = projectPeekItems(
    'p1',
    index,
    {
      snapshot_at: 1000,
      topics: {},
      tasks: {
        'k-work-1': { preview: { kind: 'tool', action: 'run', text: 'cargo test' } },
      },
    },
    4,
  );

  assert.equal(overflow, 1);
  assert.deepEqual(
    items.map((item) => [item.kind, item.title]),
    [
      ['attention', 'Needs approval'],
      ['unread', 'Unread done'],
      ['working', 'Working one'],
      ['working', 'Working two'],
    ],
  );
  assert.equal(items[0].detail, 'Run deploy');
  assert.equal(items[2].mono, true);
  assert.match(items[2].detail ?? '', /cargo test/);
});

test('the project preview keeps an unread result visible until read, then shows the unmerged Topic', () => {
  const snapshot = {
    projects: [{ id: 'p', name: 'Project' }],
    topics: [{ id: 't', project_id: 'p', title: 'Topic', status: 'done', git: { state: 'pending', target: 'main' } }],
    tasks: [{ id: 's', topic_id: 't', title: 'Session', status: 'completed', unread_event: 5 }],
  };
  const peek = () => projectPeekItems('p', indexBoard(snapshot)).items;
  assert.deepEqual(peek().map(item => item.kind), ['unread']);
  assert.match(peek()[0].detail, /main/);
  delete snapshot.tasks[0].unread_event;
  assert.deepEqual(peek().map(item => item.kind), ['merge']);
  const verified = peek()[0].detail;
  snapshot.topics[0].git.stale = true;
  assert.ok(peek()[0].detail.startsWith(verified + ' · '));
  snapshot.topics[0].git.state = 'unknown';
  assert.deepEqual(peek(), []);
});
