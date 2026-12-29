// Verify cross-device behavior through paired, throwaway local Core instances.
const assert = require('node:assert/strict');
const {randomUUID} = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const {once} = require('node:events');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {tap, primary} = require('./settings-steps.cjs');
const {pair,remoteLaunch} = require('./host-test.cjs');
const {electron} = require('./electron.cjs');
const {botSeed} = require('./bot-test.cjs');

async function through(a, drop, run) {
  let failure;
  const proxy = http.createServer((request, response) => {
    const forward = http.request(new URL(request.url, a.env.CALA_URL),
      {method: request.method, headers: request.headers}, async incoming => {
        let discard;
        try { discard = await drop(request, incoming.statusCode); }
        catch (error) { failure ??= error; discard = true; }
        if (discard) {
          incoming.resume();
          incoming.once('end', () => response.destroy());
        } else {
          response.writeHead(incoming.statusCode, incoming.headers);
          incoming.pipe(response);
        }
      });
    forward.on('error', () => response.destroy());
    request.pipe(forward);
  });
  proxy.listen(0, '127.0.0.1');
  await once(proxy, 'listening');
  try {
    await run({...a, env: {...a.env, CALA_URL:'http://127.0.0.1:' + proxy.address().port}});
  } finally {
    proxy.close();
    proxy.closeAllConnections();
    if (failure) throw failure;
  }
}

async function receipts(a, b, manual) {
  const id = await pair(a, b);
  const base = '/v1/hosts/' + id + '/';
  const launch = async c => (await c.api('agents/installations')).agents.find(t => t.id === 'codex').launch;
  const before = await launch(a);
  const writes = [];
  let reads = 0;
  const drop = (req, status) => {
    if (req.method === 'PUT' && req.url === base + 'agents/codex/launch' && status < 300) {
      writes.push(req.headers['idempotency-key']);
      // The destination already committed. Lose only the first response.
      return writes.length === 1;
    }
    if (req.method === 'GET' && req.url === base + 'operations/' + writes[0] && status === 200) {
      reads++;
      return manual && writes.length === 1;
    }
    return false;
  };
  const steps = [
    'wait=700 wait=1670 click=209,835 wait=380 click=339,402 wait=870 wait=1160 expect=settings:4,remote:false',
    'click=1317,116 wait=420 click=1232,199 wait=1340 expect=remote:true,online:true',
    'click=1333,233 wait=440 click=736,300 text=--remote-receipt wait=370 click=1320,410 wait=1500',
    ...(manual ? ['expect=launch_error:true,advanced:1 remote-pending click=1320,410 wait=1500'] : []),
    'expect=advanced:0,error:false,launch_error:false,remote:true',
  ];
  await through(a, drop, c => process.env.REFERENCE ? electron(c,async screen=>{
    const {args}=await remoteLaunch(screen);
    const save=screen.one('.am-agent .settings-primary');
    await args.fill('--remote-receipt');
    await save.click();
    if(manual){
      await screen.one('.am-agent [role=alert]').waitFor();
      assert.equal(await args.inputValue(),'--remote-receipt');
      await screen.shot('remote-pending');
      await save.click();
    }
    await args.waitFor({state:'hidden'});
  }) : native(c, steps.join(' ').split(' ')));
  assert.equal(writes.length, manual ? 2 : 1);
  assert.ok(writes[0] && writes.every(key => key === writes[0]));
  assert.ok(reads > 0, 'missing receipt lookup');
  assert.equal((await launch(b)).arguments, '--remote-receipt');
  assert.deepEqual(await launch(a), before);
  console.log('PASS remote receipt', {writes:writes.length, reads, unique:new Set(writes).size});
}

async function reconnect(a, b) {
  const host = await pair(a, b);
  const {id} = await b.api('projects', {space_id:'personal', name:'恢复连接'});
  const project = JSON.stringify([host, id]);
  const board = 'workspace/spaces/personal/snapshot?cards=true';
  await a.until(async () => (await a.api(board)).projects.some(p => p.id === project));
  const base = '/v1/hosts/' + host + '/';
  const writes = [], lookups = [];
  const watch = async (req, status) => {
    if (req.method === 'POST' && req.url === base + 'topics/start') {
      writes.push({key:req.headers['idempotency-key'], status});
      // Lose the committed reply. Restore the peer only once a real second
      // request has reached the gateway and failed to find that destination.
      if (writes.length === 1) return true;
      if (writes.length === 2) assert.equal(await pair(a, b), host);
    }
    if (req.method === 'GET' && req.url.startsWith(base + 'operations/')) {
      lookups.push([req.url, status]);
      if (lookups.length === 1) {
        await a.api('peers/' + host, undefined, 'DELETE');
        return true;
      }
    }
    return false;
  };
  const submit = 'key=' + primary + '-enter';
  const retained = 'until=busy:false,error:true,form:true,prompt:4,submit:true,connection_failure:';
  const steps = [
    'until=connected:true,scoped:true', 'key=' + primary + '-n', 'until=form_kind:Topic',
    'text=重连重试', 'until=submit:true', submit, retained + 'true',
    submit, retained + 'false', submit, 'until=session:true,form:false,error:false',
  ];
  await through(a, watch, ctx => native(ctx, steps, null, {project}));
  const key = writes[0]?.key;
  assert.ok(key);
  assert.deepEqual(writes, [200, 404, 200].map(status => ({key, status})));
  assert.deepEqual(lookups, [[base + 'operations/' + key, 200]]);
  const topics = (await b.api(board)).topics.filter(t => t.project_id === id);
  assert.equal(topics.length, 1);
  const receipt = await b.api('operations/' + key);
  assert.equal(receipt.result.task.id, topics[0].entry_task_id);
  console.log('PASS one remote topic after losing both replies, removing the peer and re-pairing');
}

async function restore(a, b) {
  const host = await pair(a, b);
  const project = await b.api('projects', {space_id:'personal', name:'远端会话'});
  const {task} = await b.api('topics/start', {
    project_id:project.id, title:'远端已完成', prompt:'核对退款金额', agent:'codex',
  });
  const id = JSON.stringify([host, task.id]);
  const base = '/v1/hosts/' + host + '/tasks/' + task.id;
  const row = await a.until(async () => {
    const board = await a.api('workspace/spaces/personal/snapshot?cards=true');
    return board.tasks.find(t => t.id === id && t.status === 'completed');
  });
  assert.ok(row.session.native_session_id);
  const messages = ['远端待发甲', '远端待发乙'];
  for (const mode of ['plain', 'disconnected', 'queued']) {
    const lost = mode === 'disconnected';
    const queue = mode === 'plain' ? [] : messages.map(text => ({
      id:randomUUID(), task:id, text, stage:'Waiting',
    }));
    const restores = [], replies = [], reads = [];
    // Control the order of real responses. Let preload finish before the
    // outbox can act on its first task poll, including on a fast machine.
    const preload = Promise.withResolvers(), poll = Promise.withResolvers();
    const watch = async (req, status) => {
      if (req.method === 'GET' && req.url === base) await poll.promise;
      if (req.method === 'POST' && req.url === base + '/session/restore') {
        restores.push(status);
        await preload.promise;
        return lost;
      }
      if (req.method === 'POST' && req.url === base + '/reply') {
        replies.push([req.headers['idempotency-key'], status]);
        // Losing a *sent* reply should recover its receipt, never replay it.
        return replies.length === 1;
      }
      if (req.method === 'GET' && req.url === '/v1/hosts/' + host + '/operations/' + queue[0]?.id) {
        reads.push(status);
      }
      return false;
    };
    const steps = [
      'until=connected:true,done_cards:1', tap(row.title + ' · 已完成', '1233,317'),
      'until=session:true,restoring:true,queue:' + queue.length, 'mark=preload',
      'until=restoring:false,send_failed:' + lost, 'mark=poll',
      mode === 'queued' ? 'until=queue:0,turns:3,status:completed' : 'until=turns:1',
      'expect=send_failed:' + lost + ',queue:' + (lost ? queue.length : 0),
    ];
    try {
      await through(a, watch, ctx => native(ctx, steps, step => {
        if (step === 'preload') preload.resolve();
        if (step === 'poll') poll.resolve();
      }, {queue}));
    } finally {
      preload.resolve();
      poll.resolve();
    }
    assert.deepEqual(restores, [404]);
    const saved = JSON.parse(fs.readFileSync(path.join(a.env.CALA_DATA_DIR, 'desktop.json')));
    if (lost) {
      assert.deepEqual(saved.queue.map(m => m.text), messages);
      assert.ok(saved.queue.every(m => m.stage === 'Paused' && m.error === '连接失败'));
    } else {
      assert.deepEqual(saved.queue, []);
    }
    assert.deepEqual(replies, lost ? [] : queue.map(m => [m.id, 200]));
    assert.deepEqual(reads, mode === 'queued' ? [200] : []);
  }
  const {events} = await b.api('events?task_id=' + task.id + '&after=0');
  assert.deepEqual(events.map(e => e.payload?.prompt).filter(p => messages.includes(p)), messages);
  console.log('PASS remote session preload, connection loss and ordered delivery with a lost receipt');
}

async function mesh(a, b, c) {
  for (const core of [a,b,c]) await core.api('pairing/endpoints', {local_url:core.env.CALA_URL}, 'PUT');
  for (const peer of [a,c]) {
    const offer = await b.api('pairing/code?mesh=true',{});
    const preview = await peer.api('peers/code/preview', {code:offer.link});
    const joined = await peer.api('peers/code', {code:offer.link, expected_host:preview.host_id, mesh:true});
    assert.ok(joined.reverse_connected);
  }
  const target = (await c.api('workspace/v2')).host_id;
  const middle = (await b.api('workspace/v2')).host_id;
  const directory = await a.until(async () => {
    const data = await a.api('workspace/v2');
    return data.targets.find(t => t.host_id === target && t.available);
  });
  assert.equal(directory.via, middle);
  assert.ok(!(await a.api('peers')).peers.some(t => t.host_id === target));
  const space = await c.api('spaces',{name:'发布协作',icon:'⛵'});
  const catalog = await a.api('workspace/v2/hosts/'+target+'/spaces');
  assert.ok(catalog.some(item => item.id === space.id));
  await botSeed(c,'memory');
  const route = 'workspace/v2/hosts/' + target + '/workspace/activity';
  const entries = (await a.api(route + '?tab=chat&limit=60')).items.length;
  assert.ok(entries > 0);
  let reads = 0;
  const gate = Promise.withResolvers();
  let refresh = false;
  const watch = async (req, status) => {
    if (refresh && req.url === '/v1/workspace/v2/hosts/'+target+'/spaces') await gate.promise;
    if (req.method === 'GET' && req.url.startsWith('/v1/'+route) && status === 200) reads++;
    return false;
  };
  const steps = 'wait=720 until=connected:true wait=1710 expect=spaces:2 probe=new wait=910 click=81,84 wait=390 ' +
    'expect=switcher:true,spaces:2 key=end wait=270 probe=refresh until=spaces:3 remote-spaces ' +
    'key=enter wait=410 expect=form_kind:Space key=escape wait=580 click=1357,30 move=5,3 wait=1200 until=bot_entries:' + entries +
    ' wait=620 expect=bot_error:false remote-mesh';
  try {
    const addSpace=async()=>{
      refresh=true;
      await c.api('spaces',{name:'新增空间',icon:'🍃'});
    };
    await through(a, watch, ctx => process.env.REFERENCE ? electron(ctx,async ({page,one,open,shot})=>{
      await open();
      await page.waitForTimeout(1650);
      await addSpace();
      await page.mouse.click(81,84);
      await page.getByText('发布协作',{exact:true}).first().waitFor();
      await page.keyboard.press('End');
      gate.resolve();
      await page.getByText('新增空间',{exact:true}).first().waitFor({timeout:15000});
      await shot('remote-spaces');
      await page.keyboard.press('Escape');
      await page.mouse.click(1357,30);
      await one('.bot-transcript').waitFor();
      await page.getByText('记住，周报按项目分组。',{exact:true}).first().waitFor();
      await shot('remote-mesh');
    }) : native(ctx, steps.split(' '), async step => {
      if(step==='new')await addSpace();
      else if(step==='refresh')gate.resolve();
    }));
  } finally { gate.resolve(); }
  assert.ok(reads > 0);
  console.log('PASS two-hop Bot history', {entries, reads});
}

process.env.EMPTY='1';
(async()=>{
  for (const test of process.argv.slice(2)) {
    await withCore(a => withCore(b => {
      if (test === 'mesh') return withCore(c => mesh(a,b,c));
      if (test === 'reconnect') return reconnect(a,b);
      if (test === 'restore') return restore(a,b);
      return receipts(a,b,test === 'retry');
    }));
  }
})().catch(error => { console.error(error); process.exitCode=1; });

