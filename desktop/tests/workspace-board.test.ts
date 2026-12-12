import assert from 'node:assert/strict';
import test from 'node:test';
import {
  indexBoard,
  boardView,
  searchDestinations,
  type Snapshot,
} from '../src/features/spaces/boardModel.ts';
import { workspaceReader, pollWhileVisible } from '../src/features/spaces/workspacePolling.ts';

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
  const view = boardView(index, 'a', [undo], false, []);
  assert.deepEqual(
    view.visibleBoardRows.map((card) => card.id),
    ['one', 'two', 'three'],
  );
  assert.equal(boardView(index, 'b', [undo], false, []).receipts.length, 0);
  assert.deepEqual(
    searchDestinations(index, 'Space')
      .filter((item) => item.archived)
      .map((item) => item.id),
    ['two', 'old'],
  );
});
test('mobile attention spans projects and shows each pending approval once', () => {
  const view = boardView(fixture(), 'b', [], true, [
    {
      id: 'request',
      task_id: 'ask',
      status: 'pending',
      interaction: { kind: 'approval', detail: { reason: 'Confirm' } },
    },
  ] as Snapshot['requests']);
  assert.deepEqual(
    view.mobilePending.map((item) => item.requestTitle),
    ['Confirm'],
  );
  assert.deepEqual(
    view.mobileWorking.map((item) => item.id),
    ['first', 'second'],
  );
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
    ids => { if (!ids.includes(selected)) selected = ''; },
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
  const doc = Object.assign(new EventTarget(), { hidden: true });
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
  await Promise.resolve();
  assert.equal(calls, 1);
  win.dispatchEvent(new Event('online'));
  await Promise.resolve();
  stop();
  win.dispatchEvent(new Event('online'));
  assert.equal(calls, 2);
});
