const { test } = require('node:test');
const assert = require('node:assert/strict');
const { buildSync } = require('esbuild');

function load(source) {
  const code = buildSync({
    entryPoints: [require('node:path').join(__dirname, '../src/', source)],
    bundle: true, platform: 'node', packages: 'external', write: false,
  }).outputFiles[0].text;
  const loaded = { exports: {} };
  new Function('module','exports','require','window','sessionStorage',code)(
    loaded, loaded.exports, require, {}, { getItem: () => null },
  );
  return loaded.exports;
}

test('Bot unread counts survive partial mesh results but clear on empty reads and revocation', async () => {
  const { withMesh } = load('api/mesh.ts');
  const { mergeUnread } = load('shared/bot/useConversation.ts');
  let failed, remote = ['1','2'];
  const api = withMesh(async (op, { hostId } = {}) => {
    if (op === 'mesh') return { personal:true, host_id:'a', targets:[{host_id:'b'}] };
    if (hostId === failed) throw Error('timeout');
    if (failed === 'revoked' && hostId) throw Object.assign(Error(), {status:403});
    return { unread:hostId ? remote : ['3'], items:[], version:1 };
  });
  let ids = [];
  async function refresh(expected) {
    ids = mergeUnread(ids, await api('botActivity', {tab:'unread'}));
    assert.deepEqual(ids.slice().sort(), expected);
  }
  const all = ['a~3','b~1','b~2'];
  await refresh(all);
  failed = 'b';
  await refresh(all);
  failed = '';
  await refresh(all);
  failed = undefined;
  remote = [];
  await refresh(['a~3']);
  remote = ['1','2'];
  await refresh(all);
  failed = 'revoked';
  await refresh(['a~3']);
});

test('status reads recover, respect cancellation and stop on definitive errors', async (t) => {
  const { readStatus } = load('api/readStatus.ts');
  t.mock.timers.enable({apis:['setTimeout']});
  let attempts = 0, active = true;
  const read = () => readStatus(async () => {
    if (++attempts < 3) throw Error('timeout');
    return 'connected';
  }, () => active);
  const result = read();
  await new Promise(setImmediate);
  t.mock.timers.tick(1000);
  await new Promise(setImmediate);
  t.mock.timers.tick(2000);
  assert.equal(await result, 'connected');
  attempts = 0;
  const cancelled = read();
  await new Promise(setImmediate);
  active = false;
  t.mock.timers.tick(1000);
  await assert.rejects(cancelled, /timeout/);
  assert.equal(attempts, 1);
  await assert.rejects(readStatus(async () => { throw Object.assign(Error('denied'), {status:403}); }, () => true), /denied/);
});

test('session schedules stay on the Topic executor and retain run destinations', async () => {
  const { withMesh } = load('api/mesh.ts');
  const calls = [];
  const api = withMesh(async (op, args) => {
    if (op === 'mesh') return { personal:true, host_id:'a', targets:[{host_id:'b'}] };
    calls.push([op, args]);
    const item = { id:'daily', task:'session', topic:'topic', project:'project', next:1 };
    if (op === 'botSaveSchedule') return item;
    return { items:[item], archivedCount:2 };
  });
  const remote = id => JSON.stringify(['b', id]);
  const {items} = await api('botSchedules', {topic:remote('topic')});
  assert.deepEqual(calls, [['botSchedules', {hostId:'b', topic:'topic'}]]);
  assert.equal(items[0].id, 'b~daily');
  assert.equal(items[0].task, remote('session'));
  const saved = await api('botSaveSchedule', {id:items[0].id, task:items[0].task});
  assert.equal(saved.topic, remote('topic'));
  assert.deepEqual(calls.at(-1)[1], {hostId:'b', id:'daily', task:'session'});
  const history = await api('botRuns', {id:saved.id});
  assert.equal(history.items[0].task, remote('session'));
  await assert.rejects(api('botSaveSchedule', {id:saved.id,task:'local'}));
  assert.equal((await api('botSchedules', {archived:'false'})).archivedCount, 4);
});
