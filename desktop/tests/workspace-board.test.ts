import assert from 'node:assert/strict';
import test from 'node:test';
import {
  indexBoard,
  activityGroups,
  cardProgress,
  mergeQueue,
  retainUnavailable,
  gitSessions,
  latestSession,
  boardView,
  boardTaskStatus,
  boardDestination,
  runningTasks,
  searchDestinations,
  type Snapshot,
} from '../src/shared/spaces/boardModel.ts';
import { workspaceReader, pollWhileVisible } from '../src/shared/spaces/workspacePolling.ts';
import { formatTaskPreview, previewPlainText } from '../src/shared/topics/taskPreview.ts';

function fixture() {
  return indexBoard({
    projects: [
      { id: 'a', name: 'Alpha' },
      { id: 'b', name: 'Beta' },
    ],
    topics: [
      { id: 'one', project_id: 'a', title: 'One', status: 'working' },
      { id: 'two', project_id: 'a', title: 'Two', status: 'archived' },
      { id: 'three', project_id: 'a', title: 'Three', status: 'needs_you' },
      { id: 'four', project_id: 'b', title: 'Four', status: 'done' },
    ],
    tasks: [
      { id: 'first', topic_id: 'one', status: 'running', title: 'First' },
      { id: 'second', topic_id: 'one', status: 'running', title: 'Second' },
      { id: 'old', topic_id: 'two', status: 'done', title: 'Old' },
      { id: 'ask', topic_id: 'three', status: 'waiting_for_approval', title: 'Ask' },
    ],
  } as Snapshot);
}
test('archived topics stay searchable and undo preserves position without affecting counts', () => {
  const index = fixture();
  assert.deepEqual(index.counts.get('a'), { total: 2, working: 1, attention: 1 });
  assert.deepEqual(index.counts.get('b'), { total: 1, working: 0, attention: 0 });
  const undo = { ...index.cards[0], title: 'Two', id: 'two' };
  const view = boardView(index, 'a', [undo], []);
  assert.deepEqual(
    view.visibleBoardRows.map((card) => card.id),
    ['one', 'two', 'three'],
  );
  assert.equal(boardView(index, 'b', [undo], []).receipts.length, 0);
  assert.deepEqual(
    searchDestinations(index, 'Space')
      .filter((item) => item.archived)
      .map((item) => item.id),
    ['two', 'old'],
  );
});
test('done cards follow latest completion across projects and after a rerun', () => {
  const topics: Snapshot['topics'] = [
    { id: 'old', project_id: 'a', title: 'Old', status: 'done', timing: { finished_at: 10 } },
    { id: 'unknown', project_id: 'a', title: 'Unknown', status: 'done' },
    { id: 'new', project_id: 'b', title: 'New', status: 'done', timing: { finished_at: 30 } },
    { id: 'tie', project_id: 'a', title: 'Tie', status: 'done', timing: { finished_at: 30 } },
  ];
  const order = (project = 'ALL') => {
    const index = indexBoard({ topics, tasks: [], projects: [] });
    return boardView(index, project, [], []).visibleBoardRows.map(card => card.id);
  };
  assert.deepEqual(order(), ['new', 'tie', 'old', 'unknown']);
  assert.deepEqual(order('a'), ['tie', 'old', 'unknown']);
  topics[0].timing = { finished_at: 40 };
  assert.deepEqual(order(), ['old', 'new', 'tie', 'unknown']);
});
test('mobile attention spans projects and shows each pending approval once', () => {
  const view = boardView(fixture(), 'b', [], [
    {
      id: 'request',
      task_id: 'ask',
      status: 'pending',
      interaction: { kind: 'approval', detail: { reason: 'Confirm' } },
    },
  ] as Snapshot['requests']);
  assert.deepEqual(
    view.pending.map((item) => item.requestTitle),
    ['Confirm'],
  );
  assert.deepEqual(
    runningTasks(fixture()).map((item) => item.id),
    ['first', 'second'],
  );
});
test('review keeps the session idle and only actionable results enter notifications', () => {
  const index = fixture();
  const task = index.tasksById.get('first')!;
  const pending = () => boardView(index, 'ALL', [], []).pending;
  task.status = 'completed';
  task.attention = { id: 'check', kind: 'checking' };
  assert.equal(boardTaskStatus(task), 'running');
  assert.deepEqual(pending().map((entry) => entry.id), ['ask']);
  task.attention = { id: 'check', kind: 'reply', title: '确认设计稿' };
  assert.equal(boardTaskStatus(task), 'needs_input');
  assert.equal(task.status, 'completed');
  assert.deepEqual(pending().map((entry) => entry.kind), ['pendingInput', 'pendingApproval']);
  assert.equal(pending()[0].requestTitle, '确认设计稿');
  task.attention.dismissed = true;
  assert.equal(boardTaskStatus(task), 'completed');
  assert.deepEqual(pending().map((entry) => entry.id), ['ask']);
  task.status = 'failed';
  task.attention = { id: 'issue:8', kind: 'issue' };
  assert.equal(pending()[0].kind, 'pendingIssue');
  task.attention.dismissed = true;
  assert.deepEqual(pending().map((entry) => entry.id), ['ask']);
  assert.equal(boardTaskStatus(task), 'completed');
  assert.equal(task.status, 'failed');
  task.status = 'completed';
  task.attention = { id: 'later', kind: 'unknown' };
  assert.equal(pending()[0].kind, 'pendingVerification');
  task.race_state = 'inactive';
  assert.deepEqual(pending().map((entry) => entry.id), ['ask']);
});
test('polls share a read and multiple writes invalidate it just once', async () => {
  const first = Promise.withResolvers<number>();
  const published: number[] = [];
  let calls = 0;
  const reader = workspaceReader(
    () => (++calls === 1 ? first.promise : Promise.resolve(2)),
    (value) => published.push(value),
  );
  const start = reader.poll();
  assert.equal(start, reader.poll());
  const writes = [reader.refresh(), reader.refresh()];
  assert.equal(calls, 1);
  first.resolve(1);
  await Promise.all([start, ...writes]);
  assert.equal(calls, 2);
  assert.deepEqual(published, [2]);
});
test('a poll predating task creation cannot clear selection while the run is pending', async () => {
  const old = Promise.withResolvers<string[]>();
  let selected = 'new';
  let calls = 0;
  const reader = workspaceReader(
    () => (++calls === 1 ? old.promise : Promise.resolve(['new'])),
    (ids) => {
      if (!ids.includes(selected)) selected = '';
    },
  );
  const poll = reader.poll();
  reader.invalidate();
  old.resolve([]);
  await poll;
  assert.equal(selected, 'new');
  assert.equal(calls, 2);
});
test('a superseded failure is ignored and an actual failure can be retried', async () => {
  const published: number[] = [];
  let calls = 0;
  const reader = workspaceReader(
    async () => {
      if (++calls % 2) throw Error('offline');
      return calls;
    },
    (value) => published.push(value),
  );
  await Promise.all([reader.poll(), reader.refresh()]);
  await assert.rejects(reader.poll(), /offline/);
  await reader.poll();
  assert.deepEqual(published, [2, 4]);
});
test('background polling pauses, resumes immediately and stops on unmount', async (t) => {
  let locked = true;
  const doc = Object.assign(new EventTarget(), {
    hidden: true,
    documentElement: { hasAttribute: (name: string) => name === 'data-display-paused' && locked },
  });
  const win = new EventTarget();
  Object.assign(globalThis, { document: doc, window: win });
  let calls = 0;
  const stop = pollWhileVisible(async () => {
    calls++;
  }, assert.fail);
  t.after(() => {
    stop();
    Reflect.deleteProperty(globalThis, 'document');
    Reflect.deleteProperty(globalThis, 'window');
  });
  win.dispatchEvent(new Event('online'));
  assert.equal(calls, 0);
  doc.hidden = false;
  doc.dispatchEvent(new Event('visibilitychange'));
  win.dispatchEvent(new Event('online'));
  assert.equal(calls, 0);
  locked = false;
  doc.dispatchEvent(new Event('visibilitychange'));
  await Promise.resolve();
  assert.equal(calls, 1);
  win.dispatchEvent(new Event('online'));
  await Promise.resolve();
  stop();
  win.dispatchEvent(new Event('online'));
  assert.equal(calls, 2);
});

test('race history stays searchable without creating alerts or replacing the adopted checkout', () => {
  const index = indexBoard({
    projects: fixture().projects,
    topics: [{ id: 'race', project_id: 'a', title: 'Race', status: 'done', git: { state: 'dirty' } }],
    tasks: [
      {
        id: 'old',
        topic_id: 'race',
        status: 'completed',
        title: 'Prior',
        worktree: '/old',
        timing: { finished_at: 300 },
      },
      {
        id: 'winner',
        topic_id: 'race',
        status: 'completed',
        title: 'A',
        worktree: '/chosen',
        timing: { finished_at: 200 },
      },
      {
        id: 'loser',
        topic_id: 'race',
        status: 'interrupted',
        title: 'B',
        worktree: '/unused',
        race_state: 'inactive',
      },
    ],
  } as Snapshot);
  const stale = { id: 'prior', task_id: 'loser', status: 'pending', interaction: { kind: 'approval' } };
  assert.equal(boardView(index, 'a', [], [stale] as Snapshot['requests']).pending.length, 0);
  assert.deepEqual(
    mergeQueue(index).pending.map((item) => item.taskId),
    ['winner'],
  );
  assert.ok(searchDestinations(index, 'Space').some((item) => item.id === 'loser'));
});
test('Topic Git actions use the most recently finished session in the active checkout', () => {
  const tasks = [
    {id:'previous',worktree:'old',status:'completed',timing:{finished_at:500}},
    {id:'recent',worktree:'active',status:'completed',timing:{finished_at:300}},
    {id:'newer',worktree:'active',status:'completed',timing:{finished_at:100}},
    {id:'busy',worktree:'active',status:'running'},
    {id:'racer',worktree:'race',race_state:'candidate',status:'completed',timing:{finished_at:600}},
  ] as Snapshot['tasks'];
  const checkout = gitSessions(tasks);
  assert.deepEqual(checkout.map(t => t.id), ['recent','newer','busy']);
  assert.equal(latestSession(checkout.filter(t => t.status === 'completed'))?.id, 'recent');
  assert.equal(latestSession([]), undefined);
});

test('merge queue counts shared checkouts once, across projects, after execution finishes', () => {
  const states = [
    'dirty',
    'pending',
    'unpushed',
    'merged',
    'unknown',
    'checking',
    undefined,
    'dirty',
    'pending',
    'dirty',
  ];
  const topics = states.map((state, i) => ({
    id: String(i),
    title: String(i),
    project_id: i % 2 ? 'a' : 'b',
    status: ['working', 'archived', 'needs_you'][i - 7] ?? 'done',
    git: state && { state },
  }));
  const tasks = topics.map(({ id }) => ({ id, topic_id: id, timing: { finished_at: Number(id) } }));
  tasks.unshift({ id: 'newest', topic_id: '0', timing: { finished_at: 42 } });
  const index = indexBoard({ projects: fixture().projects, topics, tasks } as Snapshot);
  const queue = mergeQueue(index);
  assert.deepEqual(index.cards.filter(card => card.unmerged).map(card => card.id), ['0', '1', '2']);
  assert.equal(index.counts.get('a')?.merge, 1);
  assert.equal(index.counts.get('b')?.merge, 2);
  const activity = activityGroups(index, []);
  assert.equal(activity.count, 0);
  assert.equal(activity.empty, false);
  assert.deepEqual(activity.merges, queue.pending);
  assert.deepEqual(activity.uncertain, queue.uncertain);
  assert.deepEqual(
    queue.pending.map((item) => [item.taskId, item.project]),
    [
      ['newest', 'Beta'],
      ['2', 'Beta'],
      ['1', 'Alpha'],
    ],
  );
  assert.deepEqual(
    queue.merged.map((item) => item.topicId),
    ['3'],
  );
  assert.deepEqual(queue.uncertain.map(item => item.topicId), ['4']);
  assert.equal(queue.checking, true);
});

test('notifications share the Space across projects and preserve per-host request targets', () => {
  const { projects, topics, tasksById } = fixture();
  const tasks = [...tasksById.values()];
  const remote = JSON.stringify(['host-b', 'ask']);
  const index = indexBoard({
    projects,
    topics,
    tasks: [...tasks, { ...tasks[3], id: remote }, { ...tasks[0], id: 'failed', status: 'failed' }],
  } as Snapshot);
  const requests = [
    ['ask', '1'],
    ['ask', '1'],
    ['ask', '2'],
    [remote, '1'],
    ['old', 'archived'],
  ].map(([task_id, id]) => ({
    id,
    task_id,
    status: 'pending',
    interaction: { kind: 'approval', detail: { reason: id } },
  })) as Snapshot['requests'];
  const view = boardView(index, 'b', [], requests);
  assert.deepEqual(
    view.filteredCards.map((card) => card.id),
    ['four'],
  );
  assert.deepEqual(
    view.pending.map((item) => [item.id, item.requestId]),
    [
      ['ask', '1'],
      ['ask', '2'],
      [remote, '1'],
      ['failed', undefined],
    ],
  );
  assert.equal(new Set(view.pending.map((item) => item.key)).size, 4);
  const activity = activityGroups(index, view.pending);
  assert.equal(activity.count, 3);
  assert.deepEqual(activity.needsYou.map(item => item.id), ['ask', remote, 'failed']);
  assert.equal(activity.needsYou[0].requestId, '1');
  assert.equal(activityGroups(index, view.pending.slice(1)).needsYou[0].requestId, '2');
  assert.deepEqual(view.pending, boardView(index, 'ALL', [], requests).pending);
});

test('undo keeps its slot when the archive is absent from the snapshot', () => {
  const index = fixture();
  index.topicsById.delete('two');
  index.topics.splice(1, 1);
  const undo = { ...index.cards[0], id: 'two', title: 'Two', position: 1 };
  assert.deepEqual(
    boardView(index, 'a', [undo], []).visibleBoardRows.map((c) => c.id),
    ['one', 'two', 'three'],
  );
  index.topicsById.set('two', { id: 'two', project_id: 'a', title: 'Two', status: 'working' });
  assert.equal(boardView(index, 'a', [undo], []).receipts.length, 0);
});

test('deep links use the same destinations as search and never fall back to a missing task’s topic', () => {
  const index = fixture();
  for (const item of searchDestinations(index, 'Space')) {
    const key = item.kind === 'project' ? 'projectId' : item.kind === 'topic' ? 'topicId' : 'taskId';
    assert.deepEqual(boardDestination(index, 'Space', { [key]: item.id }), item);
  }
  assert.equal(boardDestination(index, 'Space', { taskId: 'missing', topicId: 'one' }), undefined);
});

test('live metric overlays update visible cards without invalidating the board index', () => {
  const { topicsById, tasksByTopic } = fixture();
  const topic = topicsById.get('one')!, tasks = tasksByTopic.get('one')!;
  const progress = {
    snapshot_at: 2000,
    topics: { one: { timing: { elapsed_ms: 400 }, usage: { total_tokens: 100 } } },
    tasks: { first: { usage: { total_tokens: 100 } } },
  };
  const row = cardProgress(topic, tasks, progress);
  assert.equal(row.item.snapshot_at, 2000);
  assert.equal(row.item.title, topic.title);
  assert.equal(row.item.timing?.elapsed_ms, 400);
  assert.equal(row.cardTasks[0].usage?.total_tokens, 100);
  assert.equal(tasks[0].usage, undefined);
  assert.equal(topic.timing, undefined);
  const other = topicsById.get('three')!;
  assert.equal(cardProgress(other, tasks, progress).item, other);
  assert.equal(cardProgress(topic, tasks).cardTasks, tasks);
});

test('task previews update through live progress patches and deduplicate attention labels', () => {
  const index = fixture();
  const topic = index.topicsById.get('one')!, tasks = index.tasksByTopic.get('one')!;
  const progress = {
    snapshot_at: 3000,
    topics: { one: { timing: { elapsed_ms: 900 } } },
    tasks: {
      first: {
        preview: { kind: 'tool' as const, action: 'run', text: 'cargo test -p cala-core' },
      },
    },
  };
  const row = cardProgress(topic, tasks, progress);
  const workingPreview = formatTaskPreview(row.cardTasks[0], 'working')!;
  assert.equal(workingPreview.kind, 'tool');
  assert.equal(workingPreview.mono, true);
  assert.ok(previewPlainText(workingPreview).includes('cargo test -p cala-core'));

  const mobileWorking = runningTasks(index, progress);
  assert.equal(mobileWorking[0].preview?.text, 'cargo test -p cala-core');

  // Duplicate attention title is suppressed; distinct context is shown.
  const waitingTask = {
    status: 'waiting_for_approval',
    preview: { kind: 'tool' as const, action: 'run', text: 'pnpm build' },
  };
  assert.equal(formatTaskPreview(waitingTask, 'attention', 'Allow pnpm build'), undefined);
  assert.equal(
    formatTaskPreview(
      { status: 'waiting_for_approval', preview: { kind: 'text', text: 'Need build output to verify dark contrast' } },
      'attention',
      'Allow pnpm build',
    )?.text,
    'Need build output to verify dark contrast',
  );

  // Issue surfaces real error; idle shows prompt only when present.
  assert.equal(
    formatTaskPreview({ status: 'failed', preview: { kind: 'error', text: 'Quota reached' } }, 'issue')?.text,
    'Quota reached',
  );
  assert.equal(formatTaskPreview({ status: 'queued' }, 'idle'), undefined);
  assert.equal(
    formatTaskPreview({ status: 'queued', preview: { kind: 'prompt', text: 'Audit mobile contrast' } }, 'idle')?.text,
    'Audit mobile contrast',
  );
});

test('activity groups completed results per task and skips archived or internal work', () => {
  const result = { topic_id: 'done', title: 'Research', status: 'completed', unread_event: 12 };
  const index = indexBoard({
    projects: [{ id: 'a', name: 'Alpha' }],
    topics: [
      { id: 'done', project_id: 'a', title: 'Done', status: 'done', git: { state: 'dirty' } },
      { id: 'old', project_id: 'a', title: 'Old', status: 'archived' },
    ],
    tasks: [
      { ...result, id: 'first', timing: { finished_at: 1 } },
      { ...result, id: 'second', unread_event: 20, timing: { finished_at: 2 } },
      { ...result, id: 'read', unread_event: undefined },
      { ...result, id: 'child', parent_task_id: 'first' },
      { ...result, id: 'worker', orchestration_id: 'first' },
      { ...result, id: 'race', race_state: 'inactive' },
      { ...result, id: 'archived', topic_id: 'old' },
      { ...result, id: 'review', attention: { kind: 'reply' } },
    ],
  } as Snapshot);
  assert.deepEqual(index.unread.map(item => item.taskId), ['second', 'first']);
  assert.equal(index.counts.get('a')?.merge, 1);
  assert.equal(index.counts.get('a')?.unread, 2);
});

test('Activity counts unread sessions independently of Git and keeps read Topics discoverable', () => {
  const snapshot = {
    projects: [{ id: 'a', name: 'Alpha' }],
    topics: [{ id: 'one', project_id: 'a', title: 'Topic', status: 'done', git: { state: 'pending' } }],
    tasks: [
      { id: 'older', topic_id: 'one', title: 'Research', status: 'completed', unread_event: 10 },
      { id: 'new', topic_id: 'one', title: 'Changes', status: 'completed', unread_event: 20 },
    ],
  } as Snapshot;
  const groups = () => activityGroups(indexBoard(snapshot), []);
  const pending = groups();
  assert.equal(pending.count, 2);
  assert.equal(pending.needsYou.length, 0);
  assert.equal(pending.merges[0].taskId, 'new');
  assert.equal(pending.merges[0].title, 'Topic');
  assert.ok(pending.hasUnread('new'));
  assert.deepEqual(pending.unread.map(item => item.taskId), ['older', 'new']);
  delete snapshot.tasks[0].unread_event;
  delete snapshot.tasks[1].unread_event;
  const cleared = groups();
  assert.equal(cleared.count, 0);
  assert.equal(cleared.empty, false);
  assert.deepEqual(cleared.merges, pending.merges);
  snapshot.tasks[0].unread_event = 10;
  snapshot.tasks[1].unread_event = 20;
  snapshot.topics[0].git = { state: 'merged' };
  const merged = groups();
  assert.equal(merged.count, 2);
  assert.equal(merged.merged.length, 1);
  assert.equal(merged.merges.length, 0);
  assert.equal(merged.unread.length, 2);
  delete snapshot.tasks[1].unread_event;
  const read = groups();
  assert.equal(read.count, 1);
  assert.equal(read.merged[0].taskId, 'new');
  assert.deepEqual(read.unread.map(item => item.taskId), ['older']);
  snapshot.topics[0].status = 'archived';
  assert.ok(groups().empty);
});

test('an unavailable host retains its session and requests while other hosts update', () => {
  const previous = {
    projects: [{id:'a', hostId:''}, {id:'b', hostId:'remote'}],
    topics: [{id:'r', project_id:'b', device:{name:'Mini'}}],
    tasks: [{id:'open', topic_id:'r'}],
    requests: [{id:'confirm', task_id:'open'}],
  } as Snapshot;
  const live = {
    projects: [{id:'new', hostId:''}], topics: [], tasks: [],
    unavailable: [{host_id:'remote', name:'Mini', state:'unavailable'}],
  } as Snapshot;
  const result = retainUnavailable(live, previous);
  assert.deepEqual(result.projects.map(p => p.id), ['new', 'b']);
  assert.equal(result.topics[0].device?.stale, true);
  assert.equal(result.tasks[0].id, 'open');
  assert.equal(result.requests?.[0].id, 'confirm');
  assert.deepEqual(retainUnavailable(live, result), result);
  // The Core's offline copy takes priority. Successful deletion and unpairing win.
  const cached = {...live, projects:previous.projects};
  assert.equal(retainUnavailable(cached, result), cached);
  for (const unavailable of [[], undefined]) {
    const restored = {...live, unavailable};
    assert.equal(retainUnavailable(restored, result), restored);
  }
  const homeOffline = {...live, projects:[], unavailable:[{host_id:'',name:'Home',state:'unavailable'}]};
  assert.deepEqual(retainUnavailable(homeOffline, previous).projects.map(p => p.id), ['a']);
});
