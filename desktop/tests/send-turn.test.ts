import test from 'node:test';
import assert from 'node:assert/strict';
import { sendTurn } from '../src/shared/session/sendTurn.ts';

function delivery(steerError = '', replyError = '') {
  const calls: string[] = [];
  return {
    calls,
    steer: async (id: string) => {
      calls.push('steer ' + id);
      if (steerError) throw Error(steerError);
    },
    reply: async () => {
      calls.push('reply');
      if (replyError) throw Error(replyError);
    },
    enqueue: () => calls.push('queue'),
    samePairing: () => true,
    workspaceError: (error: unknown) => (error as Error).message,
  };
}

test('a turn that ended before send starts one follow-up', async () => {
  const d = delivery();
  await sendTurn(undefined, d);
  assert.deepEqual(d.calls, ['reply']);
});

test('an accepted steer is never sent again', async () => {
  const d = delivery();
  await sendTurn('current', d);
  assert.deepEqual(d.calls, ['steer current']);
});

test('an idle runtime rejecting a stale steer starts one follow-up', async () => {
  const d = delivery('HTTP 409 · No active turn to steer');
  await sendTurn('old', d);
  assert.deepEqual(d.calls, ['steer old', 'reply']);
});

test('a competing turn leaves the message in the existing queue', async () => {
  const d = delivery('HTTP 409 · Active turn changed; refresh before steering', 'HTTP 409 · Task is still active');
  await sendTurn('old', d);
  assert.deepEqual(d.calls, ['steer old', 'reply', 'queue']);
});

test('unknown delivery and unrelated conflicts never trigger a resend', async () => {
  for (const error of ['HTTP 504 · Delivery unknown', 'HTTP 409 · Session closed; refresh state', 'fetch failed']) {
    const d = delivery(error);
    await assert.rejects(sendTurn('current', d), { message: error });
    assert.deepEqual(d.calls, ['steer current']);
  }
});

test('changing pairing prevents the fallback', async () => {
  const d = delivery('HTTP 409 · No live session');
  d.samePairing = () => false;
  await sendTurn('old', d);
  assert.deepEqual(d.calls, ['steer old']);
});

test('a prompt racing compaction waits, unsupported commands stay in the composer', async () => {
  const busy = delivery('', 'HTTP 409: Session compaction in progress');
  await sendTurn(undefined, busy);
  assert.deepEqual(busy.calls, ['reply', 'queue']);
  const rejected = delivery('', 'HTTP 409: unsupported');
  await assert.rejects(sendTurn(undefined, rejected), /unsupported/);
  assert.deepEqual(rejected.calls, ['reply']);
});

test('a composer message during a scheduled turn gets its own interactive reply', async () => {
  const d = { ...delivery(), scheduled: true };
  await sendTurn('scheduled', d);
  assert.deepEqual(d.calls, ['queue']);
  d.samePairing = () => false;
  await sendTurn('scheduled', d);
  assert.deepEqual(d.calls, ['queue']);
});
