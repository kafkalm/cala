import test from 'node:test';
import assert from 'node:assert/strict';
import { outstanding, outcome, reconcile } from '../src/shared/session/delivery.ts';

test('a lookup needs the specific committed write, not a successful GET or matching text', () => {
  const finished = { operation_id: 'k', state: 'finished', status: 200, result: { id: 't', status: 'running' } };
  assert.deepEqual(outcome(finished, 'k', 't'), { error: '' });
  for (const changed of [
    { operation_id: 'older' },
    { state: 'pending' },
    { status: 202 },
    { state: 'delivery_unknown' },
    { status: 503 },
    { result: { id: 'other', status: 'running' } },
  ])
    assert.equal(outcome({ ...finished, ...changed }, 'k', 't'), undefined);
  assert.equal(outcome(finished, 'k', 't', 'turn'), undefined);
  assert.deepEqual(outcome({ ...finished, result: { turnId: 'turn' } }, 'k', 't', 'turn'), { error: '' });
  assert.match(outcome({ ...finished, status: 409, result: { error: 'busy' } }, 'k', 't')!.error, /busy/);
  assert.equal(outstanding('pending'), undefined);
});

test('20 sessions recover independently and concurrent reads of one receipt coalesce', async () => {
  const calls: string[] = [];
  const api = async (action: string, args: any) => {
    assert.equal(action, 'operation');
    assert.equal(args.hostId, 'mini');
    calls.push(args.id);
    throw Error('HTTP 404');
  };
  const results = await Promise.all(
    Array.from({ length: 40 }, (_, i) => reconcile(api, 'mini', 't' + (i % 20), 'k' + (i % 20))),
  );
  assert.equal(calls.length, 20);
  assert.ok(results.every((v) => v === undefined));
});
