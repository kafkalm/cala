const { test } = require('node:test');
const assert = require('node:assert/strict');
const { buildSync } = require('esbuild');
const { join } = require('node:path');

const source = buildSync({
  entryPoints: [join(__dirname, '../src/shared/session/sideConversation.ts')],
  bundle: true, platform: 'node', packages: 'external', write: false,
}).outputFiles[0].text;
const key = 'cala.mobile.phone.cala.session.side.["mini","task"]';
const draft = key + '.draft';
const old = { question: '旧', answer: '文', agent: 'pi', sentAt: '2026-01-01T00:00:01Z', answeredAt: '2026-01-01T00:00:02Z' };
const other = { id: 'other', question: '从电脑发的', answer: '已回答', agent: 'codex' };

function phone(api, data = new Map()) {
  const mod = { exports: {} };
  const calaMobile = { scope: 'phone', paired: true };
  const storage = {
    getItem: key => data.get(key) ?? null,
    setItem: (key, value) => data.set(key, value),
    removeItem: key => data.delete(key),
  };
  new Function('module', 'require', 'window', 'localStorage', source)(mod, require, { calaMobile }, storage);
  const open = () => mod.exports.sideConversation(api, 'task', key);
  return { open, data, calaMobile };
}

test('opening and inline /side share one import, followed by Core history including other devices', async () => {
  const calls = [];
  let turns = [other];
  const otherKey = key.replace('mini', 'book');
  const saved = JSON.stringify([old]);
  const { open, data } = phone(async (op, args) => {
    calls.push(op);
    assert.equal(args.id, 'task');
    if (op === 'sideImport') {
      assert.deepEqual(args.turns, [{ question: '旧', answer: '文', agent: 'pi', sent_at: old.sentAt, answered_at: old.answeredAt }]);
      turns = [{ ...args.turns[0], id: 'legacy' }, ...turns];
      return { imported: 1 };
    }
    if (op === 'sideHistory') return { turns };
    if (op === 'sideAsk') assert.deepEqual(args, { id: 'task', prompt: '继续', request: args.request });
    if (op === 'sideStatus') {
      turns = [...turns, { id: args.request, question: '继续', answer: '好的', agent: 'claude', answered_at: old.answeredAt }];
      return { text: '好的' };
    }
  }, new Map([[key, saved], [otherKey, saved], [draft, '草稿']]));
  const chat = open();
  assert.deepEqual(calls, []);
  const send = chat.ask('继续', 'codex', true);
  assert.equal(data.get(draft), '继续\n\n草稿');
  await Promise.all([send, chat.refresh()]);
  assert.deepEqual(calls, ['sideImport', 'sideHistory', 'sideAsk', 'sideStatus', 'sideHistory', 'sideStop']);
  assert.deepEqual(chat.snapshot().turns, turns);
  assert.deepEqual([...data], [[otherKey, saved], [draft, '草稿']]);
  turns = [...turns, { ...other, id: 'second' }];
  await chat.refresh();
  assert.deepEqual(chat.snapshot().turns, turns);
  await open().refresh();
  assert.deepEqual(calls.slice(6), ['sideHistory', 'sideHistory']);
});

test('interrupted migration keeps the full source and stable offsets until acknowledgement and readback', async () => {
  const small = { ...old, answer: '文'.repeat(2000) };
  const saved = JSON.stringify([...Array(22).fill(small), { ...old, answer: '\n'.repeat(131072) }, old]);
  const batches = [], imported = new Map();
  let attempt = 0;
  const { open, data } = phone(async (op, { turns, offset }) => {
    if (op === 'sideImport') {
      batches.push([offset, turns.length]);
      assert.ok(turns.length === 1 || Buffer.byteLength(JSON.stringify({ turns, offset })) <= 128 * 1024);
      const before = imported.size;
      turns.forEach((turn, i) => imported.set(offset+i, turn));
      if (offset === 21 && attempt === 0) return {};
      return { imported: imported.size - before };
    }
    assert.equal(op, 'sideHistory');
    if (attempt === 1) throw Error('offline');
    if (attempt === 2) return { turns: [...imported.values()].slice(1) };
    return { turns: [...imported.values()] };
  }, new Map([[key, saved]]));
  const chat = open();
  await chat.ask('继续', 'pi', true);
  assert.equal(chat.snapshot().draft, '继续');
  assert.equal(data.get(key), saved);
  attempt++;
  await chat.refresh();
  assert.equal(chat.snapshot().error, 'offline');
  assert.equal(data.get(key), saved);
  attempt++;
  await chat.refresh();
  assert.equal(data.get(key), saved);
  attempt++;
  await chat.refresh();
  assert.equal(data.has(key), false);
  assert.equal(data.get(draft), '继续');
  const all = [[0,21],[21,1],[22,1],[23,1]];
  assert.deepEqual(batches, [...all.slice(0,2), ...all, ...all, ...all]);
  assert.equal(chat.snapshot().turns.length, 24);
  assert.equal(chat.snapshot().turns[22].answer, '\n'.repeat(131072));
});

test('stop before the first read completes restores the pending question and newer draft without sending', async () => {
  const first = Promise.withResolvers();
  const calls = [];
  const { open, data } = phone(async op => { calls.push(op); return first.promise; });
  const chat = open();
  const leave = chat.subscribe(() => {});
  const pending = chat.ask('怎么做', 'pi');
  leave();
  assert.equal(open(), chat);
  chat.setDraft('另一个问题');
  assert.equal(data.get(draft), '怎么做\n\n另一个问题');
  chat.stop();
  first.resolve({ turns: [other] });
  await pending;
  assert.deepEqual(calls, ['sideHistory']);
  assert.equal(open().snapshot().draft, '怎么做\n\n另一个问题');
  assert.deepEqual(chat.snapshot().turns, [other]);
});

test('stop releases an accepted request without waiting for a slow status response', async () => {
  const status = Promise.withResolvers();
  const waiting = Promise.withResolvers();
  const stopped = [];
  const { open } = phone(async (op, args) => {
    if (op === 'sideHistory') return { turns: [] };
    if (op === 'sideStatus') {
      waiting.resolve(args.request);
      return status.promise;
    }
    if (op === 'sideStop') stopped.push(args.request);
  });
  const chat = open();
  const send = chat.ask('cancel', 'pi');
  const id = await waiting.promise;
  chat.stop();
  assert.deepEqual(stopped, [id]);
  status.resolve({ text: 'late' });
  await send;
  assert.deepEqual(stopped, [id]);
  assert.equal(chat.snapshot().draft, 'cancel');
  assert.deepEqual(chat.snapshot().turns, []);
});

test('status wins over a slow read and survives a failed history refresh without writing local history', async () => {
  const stale = Promise.withResolvers();
  const status = Promise.withResolvers();
  const calls = [];
  let reads = 0;
  const { open, data } = phone(async op => {
    calls.push(op);
    if (op === 'sideStatus') return status.promise;
    if (op === 'sideHistory') {
      if (++reads === 1) return { turns: [other] };
      if (reads === 2) return stale.promise;
      throw Error('readback failed');
    }
  });
  const chat = open();
  await chat.refresh();
  const pending = chat.ask('next', 'pi');
  const read = chat.refresh();
  chat.setDraft('draft');
  status.resolve({ text: 'reply' });
  await new Promise(resolve => setImmediate(resolve));
  stale.resolve({ turns: [] });
  await Promise.all([pending, read]);
  assert.equal(reads, 3);
  assert.equal(chat.snapshot().error, 'readback failed');
  assert.deepEqual(chat.snapshot().turns.map(t => t.answer), [other.answer, 'reply']);
  assert.deepEqual([...data], [[draft, 'draft']]);
  assert.equal(calls.at(-1), 'sideStop');
});

test('a different pairing cannot receive the next import batch or overwrite the first pairing’s draft', async () => {
  const saved = JSON.stringify([old, { ...old, answer: '文'.repeat(45000) }]);
  const calls = [];
  const { open, data, calaMobile } = phone(async op => {
    calls.push(op);
    calaMobile.scope = 'new';
    return { imported: 1 };
  }, new Map([[key, saved]]));
  const chat = open();
  await chat.ask('question', 'pi');
  assert.deepEqual(calls, ['sideImport']);
  assert.equal(data.get(key), saved);
  assert.equal(data.get(draft), 'question');
  assert.ok(chat.snapshot().error);
});

test('history on resume settles a completed turn even after the polling result expires', async () => {
  const status = Promise.withResolvers();
  const waiting = Promise.withResolvers();
  let turns = [];
  const { open, data } = phone(async (op, args) => {
    if (op === 'sideHistory') return { turns };
    if (op === 'sideStatus') {
      turns = [other, { id: args.request, question: 'next', answer: 'ok', agent: 'codex' }];
      waiting.resolve();
      return status.promise;
    }
  });
  const chat = open();
  const send = chat.ask('next', 'pi');
  await waiting.promise;
  await chat.refresh();
  assert.deepEqual(chat.snapshot().turns, turns);
  assert.equal(chat.snapshot().request, undefined);
  status.reject(Error('HTTP 404'));
  await send;
  assert.deepEqual(chat.snapshot().turns, turns);
  assert.equal(chat.snapshot().error, '');
  assert.equal(data.size, 0);
});

test('an expired status checks durable history before putting the question back in the draft', async () => {
  let turns = [];
  const { open, data } = phone(async (op, args) => {
    if (op === 'sideHistory') return { turns };
    if (op === 'sideStatus') {
      turns = [{ id: args.request, question: 'next', answer: 'ok' }];
      throw Object.assign(Error('expired'), { status: 404 });
    }
  });
  const chat = open();
  await chat.ask('next', 'pi');
  assert.deepEqual(chat.snapshot().turns, turns);
  assert.equal(chat.snapshot().error, '');
  assert.equal(data.size, 0);
});
