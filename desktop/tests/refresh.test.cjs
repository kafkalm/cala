const { test } = require('node:test');
const assert = require('node:assert/strict');
const { buildSync } = require('esbuild');

function load(source, window = {calaMobile: {scope: 'phone', paired: true}}, storage = {getItem: key => key.endsWith('.bot.host') ? 'a' : null}) {
  const code = buildSync({
    entryPoints: [require('node:path').join(__dirname, '../src/', source)],
    bundle: true, platform: 'node', packages: 'external', write: false,
  }).outputFiles[0].text;
  const loaded = { exports: {} };
  new Function('module','exports','require','window','localStorage',code)(
    loaded, loaded.exports, require, window, storage,
  );
  return loaded.exports;
}

test('iOS merges Bot history but sends all writes via the selected Core across gateway changes and restarts', async () => {
  const data = new Map();
  const storage = { getItem: key => data.get(key) ?? null, setItem: (k, v) => data.set(k, v) };
  const phone = { calaMobile: { scope: 'phone', paired: true } };
  const open = () => load('api/mesh.ts', phone, storage);
  const mesh = open();
  const a = {host_id:'a', name:'Book', available:true};
  const b = {host_id:'b', name:'Mini', available:true};
  const listing = {phone:true, host_id:'', default_host:'a', targets:[a,b]};
  const calls = [];
  const core = async (op, args) => {
    if (op === 'mesh') return listing;
    calls.push([op, args]);
    return {items:[{id:'1', at:args.hostId==='a'?1:2, seq:1}], jobs:[], unread:['2'], version:3, watermark:4};
  };
  const api = mesh.withMesh(core);
  const chat = await api('botActivity', {tab:'chat'});
  assert.deepEqual(chat.sources, ['a','b']);
  assert.deepEqual(chat.unread, ['a~2','b~2']);
  assert.deepEqual(chat.watermarks, {a:4,b:4});
  assert.deepEqual(chat.items.map(i=>i.id), ['b~1','a~1']);
  listing.default_host = 'b';
  a.gateway = 'b';
  mesh.invalidateDirectory();
  await api('botSend', {id:'msg', host:'b', project:'same'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', id:'msg', idempotencyKey:'msg', host:'b', project:'same'});
  await api('botSend', {host:'a', project:'same'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', project:'same'});
  await api('botSend', {flow:'a~f', host:'b', project:'other'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', flow:'f'});
  await api('botSend', {source:'a', flow:'b~f', reference:'b~r', host:'a', project:'other'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', botOwner:'b', flow:'f', reference:'r'});
  await assert.rejects(api('botSend', {flow:'b~f', reference:'a~r'}));
  await api('botSend', {flow:'b~f', appendTo:'b~turn'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', botOwner:'b', flow:'f', appendTo:'turn'});
  await assert.rejects(api('botSend', {flow:'b~f', appendTo:'a~turn'}));
  await api('botStop', {id:'b~f', anchor:'b~turn'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', botOwner:'b', id:'f', anchor:'turn'});
  await assert.rejects(api('botStop', {id:'b~f', anchor:'a~turn'}));
  const topic = JSON.stringify(['b', 'topic']);
  const task = JSON.stringify(['b', 'session']);
  const schedules = await api('botSchedules', {topic});
  assert.deepEqual(calls.at(-1), ['botSchedules', {hostId:'b', topic:'topic'}]);
  assert.equal(schedules.items[0].id, 'b~1');
  await api('botSaveSchedule', {id:schedules.items[0].id, task});
  assert.deepEqual(calls.at(-1), ['botSaveSchedule', {hostId:'a', botOwner:'b', id:'1', task:'session'}]);
  await assert.rejects(api('botSaveSchedule', {task, topic:'["a","topic"]'}));
  await assert.rejects(api('botSaveSchedule', {id:'b~1', task, project:'["a","project"]'}));
  for (const op of ['botMemory','botSchedules','botFiles','botJobs','botClientActions']) {
    await api(op);
    assert.deepEqual(calls.slice(-2).map(([,args])=>args.hostId), ['a','b']);
  }
  for (const op of ['getBotAgent','saveBotAgent']) {
    await api(op);
    assert.equal(calls.at(-1)[1].hostId, 'a');
  }
  for (const [op, args] of [
    ['botRead',{ids:['b~1','b~2']}], ['botAction',{id:'b~1',cancel:true}],
    ['botStop',{id:'b~1'}], ['botClientResult',{id:'b~1'}], ['botWatch',{topic:'["b","topic"]'}],
    ['botDeleteSchedule',{id:'b~1'}], ['botSaveSchedule',{project:'["b","project"]'}],
    ['botRun',{id:'b~1'}], ['botRemember',{source:'b'}], ['botForget',{source:'b',revision:2}],
  ]) {
    await api(op,args);
    assert.equal(calls.at(-1)[1].hostId, 'a', op);
    assert.equal(calls.at(-1)[1].botOwner, 'b', op);
  }
  await api('botFile', {id:'b~1'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'b', id:'1'});
  const count = calls.length;
  a.available = false;
  mesh.invalidateDirectory();
  await assert.rejects(api('botSend', {text:'unsent'}));
  await assert.rejects(api('botSend', {flow:'b~f'}));
  assert.equal(mesh.phoneBotHost(), 'a');
  assert.equal(calls.length, count);
  const partial = await api('botActivity', {tab:'chat'});
  assert.deepEqual(partial.sources, ['a','b']);
  assert.deepEqual(partial.versions, {b:3});
  mesh.selectBotHost('b');
  a.available = true;
  listing.default_host = 'a';
  const reopened = open().withMesh(core);
  await assert.rejects(reopened('botSend', {source:'a'}));
  await assert.rejects(reopened('saveBotAgent', {hostId:'a'}));
  assert.equal(calls.length, count+1);
  await reopened('botSend', {flow:'a~f'});
  assert.deepEqual(calls.at(-1)[1], {hostId:'b', botOwner:'a', flow:'f'});
  assert.deepEqual((await reopened('botActivity')).sources, ['a','b']);
  await reopened('botSend', {text:'send'});
  assert.equal(calls.at(-1)[1].hostId, 'b');
  phone.calaMobile.scope = 'new-pairing';
  assert.deepEqual((await reopened('botActivity')).sources, ['a','b']);
  await reopened('botSend', {text:'send'});
  assert.equal(calls.at(-1)[1].hostId, 'a');
});

test('iOS confirms navigation with the original destination IDs on the action owner', async () => {
  const { withMesh } = load('api/mesh.ts');
  const calls = [];
  const api = withMesh(async (op, args) => {
    if (op === 'mesh') return {default_host:'a', targets:[{host_id:'a'}, {host_id:'b'}]};
    if (op === 'botClientActions') return {items:[
      {id:'first', effect:{action:'reveal', project:'p', topic:'t', task:'s', request:'r'}},
      {id:'second', effect:{action:'navigate', view:'kanban', project:'p'}},
    ]};
    calls.push([op, args]);
    return {};
  });
  await api('botSend', {flow:'b~flow', text:'show topic'});
  const {items} = await api('botClientActions', {client_id:'client'});
  assert.equal(items.length, 2);
  for (const {id, effect} of items) {
    const {action, ...actual} = effect;
    assert.equal(actual.project, '["b","p"]');
    await api('botClientResult', {id, status:'applied', actual});
    assert.equal(actual.project, '["b","p"]');
    assert.deepEqual(calls.at(-1), ['botClientResult', {
      hostId:'a', botOwner:'b', id:id.slice(2), status:'applied',
      actual:action === 'reveal' ? {project:'p', topic:'t', task:'s', request:'r'} : {project:'p', view:'kanban'},
    }]);
  }
  await assert.rejects(api('botClientResult', {id:'b~first', status:'applied', actual:{project:'["a","p"]'}}));
});

test('iOS verifies an uncertain Bot write through the same receiver and owner without replay', async () => {
  const calls = [];
  const id = 'operation-id';
  const calaMobile = {
    paired: true, scope: 'phone',
    async call(req) {
      calls.push(req);
      const result = req.method === 'POST'
        ? {operation_id:id, state:'delivery_unknown'}
        : {operation_id:id, state:'finished', status:200, result:{flow:'f'}};
      return {status:200, mime:'application/json', data:btoa(JSON.stringify(result))};
    },
  };
  const { pairedHost } = load('api/host.ts', {calaMobile});
  const result = await pairedHost('botSend', {
    hostId:'a', botOwner:'b', idempotencyKey:id, id, flow:'f', text:'follow',
  });
  assert.deepEqual(result, {flow:'f'});
  const prefix = '/v1/workspace/v2/hosts/a/workspace/v2/hosts/b/';
  assert.deepEqual(calls.map(c=>[c.method,c.path]), [
    ['POST',prefix+'bot/send'],['GET',prefix+'operations/'+id],
  ]);
  assert.deepEqual(calls[0].body, {id, flow:'f', text:'follow'});
  assert.equal(calls[0].key, id);
});

test('Bot unread counts survive partial mesh results but clear on empty reads and revocation', async () => {
  const { withMesh } = load('api/mesh.ts');
  const { mergeUnread } = load('shared/bot/useConversation.ts');
  let failed, remote = ['1','2'];
  const api = withMesh(async (op, { hostId } = {}) => {
    if (op === 'mesh') return { phone:true, host_id:'', default_host:'a', targets:[{host_id:'a'},{host_id:'b'}] };
    if (hostId === failed) throw Error('timeout');
    if (failed === 'revoked' && hostId === 'b') throw Object.assign(Error(), {status:403});
    return { unread:hostId === 'b' ? remote : ['3'], items:[], version:1 };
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
  failed = 'a';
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
    if (op === 'mesh') return { phone:true, host_id:'', default_host:'a', targets:[{host_id:'a'},{host_id:'b'}] };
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
  assert.deepEqual(calls.at(-1)[1], {hostId:'a', botOwner:'b', id:'daily', task:'session'});
  const history = await api('botRuns', {id:saved.id});
  assert.equal(history.items[0].task, remote('session'));
  await assert.rejects(api('botSaveSchedule', {id:saved.id,task:'local'}));
  assert.equal((await api('botSchedules', {archived:'false'})).archivedCount, 4);
});
