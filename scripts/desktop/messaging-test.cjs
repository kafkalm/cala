// Message routing, restart and real Core receipts in a temporary workspace.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore,through}=require('./core.cjs');
const {native}=require('./native.cjs');
const startup=['wait=700','wait=1750','click=65,354','wait=330'];
const running=['click=768,248','wait=930','anchor=end','expect=turns:1'];
const snapshot=ctx=>JSON.parse(fs.readFileSync(path.join(ctx.env.CALA_DATA_DIR,'desktop.json')));
async function exercising(ctx){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const id=board.tasks.find(t=>t.title==='排查重复的支付回调').id;
  const events=async()=>(await ctx.api('events?task_id='+id+'&after=0')).events;
  const done=async()=>await ctx.until(async()=> (await ctx.api('tasks/'+id)).status==='completed');
  return {id,events,done}
}
async function queue(ctx){
  const {id,events,done}=await exercising(ctx);
  await native(ctx,[...startup,...running,'running','text=排队第一条','key=enter','wait=620','expect=queue:1,draft:0','queue-1',
    'text=排队第二条','key=enter','wait=500','expect=queue:2,draft:0','queue-2','key=escape','wait=430','anchor=closed'],null,{queue_default:true});
  assert.deepEqual(snapshot(ctx).queue.map(m=>m.text),['排队第一条','排队第二条']);
  const active=await ctx.api('tasks/'+id+'?metrics=true');
  await ctx.api('tasks/'+id+'/steer',{expected_turn_id:active.session.active_turn_id,prompt:'继续'});
  await done();
  await native(ctx,['wait=620','wait=5700','expect=session:false'],null,null);
  await done();
  assert.deepEqual(snapshot(ctx).queue,[]);
  const log=await events();
  const prompts=log.map(e=>e.payload?.prompt).filter(v=>String(v).startsWith('排队'));
  assert.deepEqual(prompts,['排队第一条','排队第二条']);
}
async function steer(ctx){
  const {events,done}=await exercising(ctx);
  await native(ctx,[...startup,...running,'text=补充说明','key=enter','until=status:completed','wait=600','expect=draft:0,queue:0,error:false','steered','until=display_status:completed']);
  await done();
  assert(JSON.stringify(await events()).includes('Steered: 补充说明'));
}
async function completions(ctx) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const {id} = board.tasks.find(t => t.title === '核对退款金额');
  const message = '请看@missing-file-xyz';
  await native(ctx, [...startup, 'click=1150,302', 'until=task_id:' + id + ',turns:1,restoring:false',
    'text=@', 'until=completion:true', 'key=backspace', 'until=draft:0,completion:false',
    'text=/', 'until=completion:true', 'key=left', 'until=draft:1,completion:false',
    'key=cmd-a', 'text=/cle', 'until=completion:true', 'key=tab', 'until=draft:7,completion:false',
    'key=cmd-a', 'text=@', 'until=completion:true', 'marked=zhong', 'expect-mark=5',
    'until=completion:false', 'commit=中', 'until=draft:2,completion:true',
    'key=cmd-a', 'until=completion:false', 'text=' + message, 'until=completion:true',
    'tap=发送', 'until=draft:0,completion:false,turns:2', 'expect=session:true,send_failed:false']);
  const {events} = await ctx.api('events?task_id=' + id + '&tail=true');
  assert.equal(events.filter(e => e.payload?.prompt === message).length, 1);
}
async function prediction(ctx){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const id=board.tasks.find(t=>t.title==='核对退款金额').id;
  const next='帮我检查这次提交的改动';
  await native(ctx,[...startup,'click=1150,302','until=task_id:'+id+',prediction:true','wait=340',
    'move=5,3','prediction-blank','key=escape','expect=session:true,draft:0,prediction:false',
    'text=帮我','wait=300','expect=draft:2,prediction:true','prediction-prefix',
    'key=left','key=right','expect=draft:2','key=right','expect=draft:'+next.length,
    'key=cmd-a','text=帮','wait=250','key=tab','expect=draft:'+next.length,
    'key=cmd-a','key=backspace','until=prediction:true,draft:0','wait=310',
    'click=1116,774','expect=draft:'+next.length,'move=5,3','wait=240','prediction-filled',
    'key=enter','wait=2000','expect=queue:0,draft:0,error:false']);
  const {events}=await ctx.api('events?task_id='+id+'&tail=true');
  assert.equal(events.filter(e=>e.payload?.prompt===next).length,1);
}
const longNote='请逐个检查支付回调的重试和去重逻辑，确认每笔订单只入账一次。'.repeat(8);
const batch=n=>Array.from({length:n},(_,i)=>'单'+String(i+1).padStart(2,'0')+'，').join('');
const summary=batch(72)+'已核对 72 笔。';
const streamPrompt='逐笔核对回调';
// The first click only changes state inside the sandboxed HTML. Recreating
// the WebView on a text delta or the final receipt would collapse the chart.
async function streamChart(ctx) {
  await native(ctx, [...startup, 'click=1150,302', 'until=turns:1,restoring:false',
    'text=分批解释退款分布', 'key=enter', 'until=turns:2', 'native=surface:size:chat,149',
    'native=surface:34,16', 'native=surface:size:chat,443', 'mark=explain',
    'until=status:completed', 'native=surface:size:chat,443', 'web=1/1/1',
    'native=surface:34,16', 'stream-chart-collapse', 'native=surface:size:chat,149'], step => {
      if (step === 'explain') fs.writeFileSync(path.join(ctx.env.CALA_DATA_DIR, step), '1');
    });
}
// A placeholder can move earlier messages outside the virtual viewport.
// Count real file requests across measurement, 12 deltas and the final receipt.
async function streamImages(ctx) {
  const file = path.join(ctx.env.CALA_DATA_DIR, 'uploaded.png');
  fs.writeFileSync(file, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=', 'base64'));
  const counts = {uploaded: 0, generated: 0, inline: 0, detail: 0};
  await through(ctx, (req, status) => {
    const url = new URL(req.url, ctx.env.CALA_URL);
    if (url.pathname.endsWith('/file')) {
      const key = path.basename(url.searchParams.get('path') || '', '.png');
      if (Object.hasOwn(counts, key)) {
        assert.equal(status, 200);
        counts[key]++;
      }
    }
  }, async c => {
    await native(c, [...startup, 'click=1150,302', 'until=turns:1,restoring:false',
      'drop=1172,784,' + file, 'until=staged:1', 'text=分批解释退款截图', 'key=enter',
      'until=turns:2,generated:1', 'mark=explain', 'until=status:completed',
      'text=下一条', 'until=draft:3'], async step => {
        if (step !== 'explain') return;
        await ctx.until(() => Object.values(counts).every(n => n > 0));
        fs.writeFileSync(path.join(ctx.env.CALA_DATA_DIR, step), '1');
      });
  });
  assert.deepEqual(counts, {uploaded: 1, generated: 1, inline: 1, detail: 1});
}
async function streaming(ctx){
  const timing=process.env.CALA_TEST_STREAM_TIMING==='1';
  const samples=await native(ctx,[...startup,'click=1150,302','until=turns:1','wait=620','text='+streamPrompt,'key=enter',
    'until=turns:2,answer_bytes:'+Buffer.byteLength(batch(36)),'wait=300',...(timing?['window=state']:[]),'spot=preview','stream-paused',
    ...(timing?['wait=950','spot=settled','stream-a','wait=1000','stream-b']:[]),
    'until=status:completed,answer_bytes:'+Buffer.byteLength(summary),'wait=520','anchor=end','stream-resumed',
    ...(timing?['wait=1500','window=state','stream-c']:[])]);
  // The card must have left "thinking" before a 3 s burst stops.
  assert.ok(samples.preview.replyPreviewBytes>0,'no response preview while streaming');
  if(timing)assert.equal(samples.settled.replyPreviewBytes, Buffer.byteLength(batch(36)));
}
const refs={
  streamReplies:{env:{CALA_DESKTOP_BENCH:'1'},run:async({page,checkout,shot})=>{
    await checkout();
    const field=page.locator('.session-compose textarea').first();
    await field.fill(streamPrompt);
    await field.press('Enter');
    for(const [name,text] of [['stream-paused',batch(36)],['stream-resumed',summary]]){
      const match=page.locator('.session-scroll .chat-assistant').last().getByText(text,{exact:true});
      await match.first().waitFor({timeout:15000});
      await shot(name);
      assert(await match.count());
    }
  }},

  queuedMessages:{run:async({page,open,shot,click})=>{
    await page.evaluate(()=>localStorage.setItem('cala.session.sendMode','queue'));
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await click('[data-stage=EXECUTING] .board-task-link');
    const field=page.locator('.session-compose textarea').first();
    const queue=page.locator('.session-queue>div');
    const enqueue=async(text,n,scene)=>{
      await field.fill(text);
      await field.press('Enter');
      await queue.nth(n-1).waitFor();
      assert.equal(await field.inputValue(),'');
      assert.equal(await queue.count(),n);
      await shot(scene);
    };
    await enqueue('排队第一条',1,'queue-1');
    await enqueue('排队第二条',2,'queue-2');
    await field.fill('草稿');
    await queue.first().getByRole('button').click();
    assert.equal(await field.inputValue(),'草稿\n排队第一条');
    await shot('queue-restore');
    await enqueue(longNote,2,'queue-long');
    await enqueue('检查完成后汇总',3,'queue-full');
  }},
  steerMessage:{run:async({ctx,page,shot,click})=>{
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await click('[data-stage=EXECUTING] .board-task-link');
    const {events,done}=await exercising(ctx);
    const field=page.locator('.session-compose textarea').first();
    await field.fill('补充说明');
    await field.press('Enter');
    await done();
    assert(JSON.stringify(await events()).includes('Steered: 补充说明'));
    await shot('steered');
  }},
};
module.exports=refs;
async function recall(ctx){
  const {id}=await exercising(ctx);
  const steps=[...startup,...running,
    'text=排队第一条','key=enter','wait=590','expect=queue:1,draft:0',
    'text=排队第二条','key=enter','wait=530','expect=queue:2,draft:0',
    'text=草稿','click=1398,672','wait=480','move=5,3','expect=queue:1,draft:8','queue-restore',
    'key=cmd-a','text='+longNote,'key=enter','wait=710','expect=queue:2,draft:0','queue-long',
    'text=检查完成后汇总','key=enter','wait=670','expect=queue:3,draft:0','queue-full',
    // The last recall button shifts by 15 px with a permanent scrollbar.
    'scroll=-9,1000,689','wait=390','click=1388,716','wait=630','expect=queue:2,draft:7'
  ];
  await native(ctx,steps,null,{queue_default:true});
  const stored=snapshot(ctx);
  assert.deepEqual(stored.queue.filter(m=>m.task===id).map(m=>m.text),['排队第二条',longNote]);
}
// Commit through Core, but lose both its response and lookups until restart.
// No replay is allowed. A later edit is independent of the original receipt.
async function interrupted(ctx, steer) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const id = board.tasks.find(t => t.title === (steer ? '排查重复的支付回调' : '核对退款金额')).id;
  const route = '/v1/tasks/' + id + (steer ? '/steer' : '/reply');
  const writes = [];
  const message = steer ? '补充说明' : '核对完成';
  const draft = '后写的草稿';
  let offline = true, missed = 0, resolved = 0;
  await through(ctx, (req, status) => {
    if (req.method === 'POST' && req.url === route) {
      const key = req.headers['idempotency-key'];
      assert.ok(key);
      const stored = snapshot(ctx).unknown[id];
      assert.equal(stored.item.id, key, 'persist before sending');
      assert.equal(stored.item.text, message);
      assert.equal(Boolean(stored.turn), steer);
      assert.ok(status >= 200 && status < 300);
      writes.push(key);
      return true;
    }
    if (writes.length && req.url === '/v1/operations/' + writes[0]) {
      assert.equal(status, 200);
      if (offline) missed++; else resolved++;
      return offline;
    }
    return false;
  }, async c => {
    const open = [...startup, steer ? 'click=768,248' : 'click=1150,302', 'until=task_id:' + id, 'wait=800'];
    await native(c, [...open, 'text=' + message, 'key=enter',
      'until=send_failed:true,unconfirmed:true,draft:' + message.length,
      ...(steer ? ['key=cmd-a', 'text=' + draft, 'until=draft:' + draft.length] : []),
      'wait=540', 'expect=unconfirmed:true,queue:0']);
    assert.ok(missed > 0);
    assert.equal(snapshot(ctx).unknown[id].item.id, writes[0]);
    offline = false;
    await ctx.until(async () => {
      const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
      const done = board.tasks.find(t => t.id === id);
      return done?.status === 'completed' && done.attention?.kind !== 'checking';
    });
    const title = steer ? '排查重复的支付回调' : '核对退款金额';
    const reopen = require('./settings-steps.cjs').tap(title + ' · 已完成', '1150,302');
    await native(c, [...startup, reopen, 'until=task_id:' + id, 'until=unconfirmed:false,queue:0,draft:' + (steer ? draft.length : 0),
      'expect=send_failed:false', 'wait=400'], null, null);
  });
  assert.ok(resolved > 0);
  assert.equal(writes.length, 1, 'must never replay a sent message');
  assert.equal(snapshot(ctx).unknown[id], undefined);
  assert.equal(snapshot(ctx).drafts[id], steer ? draft : undefined);
  const {events} = await ctx.api('events?task_id=' + id + '&tail=true');
  if (steer) assert.ok(JSON.stringify(events).includes('Steered: ' + message));
  else assert.equal(events.filter(e => e.payload?.prompt === message).length, 1);
}
// Hold the upload response until another turn owns the session. Only the
// desktop loses the resulting 409 and its receipt, never the temporary Core.
async function attachmentReceipt(ctx) {
  const title = '核对退款金额';
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const {id} = board.tasks.find(t => t.title === title);
  const task = 'tasks/' + id;
  const message = '复核原始附件';
  const file = path.join(ctx.dir, 'refund.txt');
  const original = 'original refund details';
  fs.writeFileSync(file, original);
  const upload = {name: path.basename(file), id: require('node:crypto').createHash('sha256').update(original).digest('hex')};
  const writes = [];
  let uploads = 0, missed = 0, resolved = 0, restarted = false, manual = false;
  await through(ctx, async (req, status) => {
    if (req.method === 'POST' && req.url === '/v1/attachments') {
      assert.equal(++uploads, 1, 'retry must not upload the replacement');
      assert.ok(status >= 200 && status < 300);
      await ctx.api(task + '/reply', {prompt: 'hold', expected_idle: true});
      await ctx.until(async () => (await ctx.api(task + '?metrics=true')).session.active_turn_id);
    }
    if (req.method === 'POST') assert.notEqual(req.url, '/v1/' + task + '/steer');
    if (req.method === 'POST' && req.url === '/v1/' + task + '/reply') {
      const key = req.headers['idempotency-key'];
      assert.ok(key);
      const {item} = snapshot(ctx).unknown[id];
      assert.equal(item.id, key);
      assert.equal(item.text, message);
      assert.deepEqual(item.uploads, [upload]);
      writes.push(key);
      if (writes.length === 1) {
        assert.equal(status, 409);
        return true;
      }
      assert.ok(manual, 'rejection must not trigger an automatic reply');
      assert.notEqual(key, writes[0]);
      assert.ok(status >= 200 && status < 300);
    }
    if (writes.length && req.url === '/v1/operations/' + writes[0]) {
      assert.equal(status, 200);
      if (restarted) resolved++; else missed++;
      return !restarted;
    }
    return false;
  }, async c => {
    await native(c, [...startup, 'click=1150,302', 'until=task_id:' + id + ',status:completed', 'wait=500',
      'drop=1172,784,' + file, 'until=staged:1', 'text=' + message, 'key=enter',
      'until=send_failed:true,unconfirmed:true,queue:0,staged:1', 'wait=400']);
    assert.ok(missed > 0);
    assert.equal(snapshot(ctx).unknown[id].item.id, writes[0]);
    const receipt = await ctx.api('operations/' + writes[0]);
    assert.equal(receipt.state, 'finished');
    assert.equal(receipt.status, 409);
    assert.match(JSON.stringify(receipt.result), /Task is still active/);
    fs.writeFileSync(file, 'replacement refund details');
    const active = await ctx.api(task + '?metrics=true');
    await ctx.api(task + '/steer', {expected_turn_id: active.session.active_turn_id, prompt: '继续'});
    await ctx.until(async () => {
      const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
      const done = board.tasks.find(t => t.id === id);
      return done?.status === 'completed' && done.attention?.kind !== 'checking';
    });
    restarted = true;
    const reopen = require('./settings-steps.cjs').tap(title + ' · 已完成', '1150,302');
    await native(c, [...startup, reopen, 'until=task_id:' + id + ',status:completed',
      'until=unconfirmed:false,send_failed:true,queue:0,staged:1,missing_files:0,draft:' + message.length,
      'probe=retry', 'wait=350', 'key=enter',
      'until=attachments:1,staged:0,draft:0,queue:0,send_failed:false,unconfirmed:false'], step => {
      if (step !== 'retry') return;
      assert.ok(resolved > 0);
      assert.equal(writes.length, 1);
      const saved = snapshot(ctx);
      assert.equal(saved.unknown[id], undefined);
      assert.equal(saved.draft_files[id], undefined);
      assert.deepEqual(saved.draft_uploads[id], [upload]);
      manual = true;
    }, null);
  });
  assert.equal(uploads, 1);
  assert.equal(writes.length, 2);
  const {events} = await ctx.api('events?task_id=' + id + '&tail=true');
  const prompts = events.map(e => e.payload?.prompt).filter(p => p?.startsWith(message));
  assert.equal(prompts.length, 1);
  const stored = prompts[0].split('\nCala attachment: ')[1];
  assert.equal(prompts[0], message + '\nCala attachment: ' + stored);
  assert.equal(path.basename(stored), upload.name);
  assert.equal(path.basename(path.dirname(stored)), upload.id);
  assert.equal(fs.readFileSync(stored, 'utf8'), original);
}

// Steering needs a turn lookup. Input and the local row must not wait for it.
async function slowSteer(ctx) {
  const {id, events} = await exercising(ctx);
  const route = '/v1/tasks/' + id;
  let release, key, armed = false;
  const gate = new Promise(resolve => { release = resolve; });
  await through(ctx, async req => {
    if (armed && req.url === route + '?metrics=true') await gate;
    if (req.url === route + '/steer') key = req.headers['idempotency-key'];
    return false;
  }, async c => {
    try {
      await native(c, [...startup, ...running, 'probe=arm', 'text=补充说明', 'key=enter',
        'until=draft:0,outgoing_visible:1,unconfirmed:false', 'text=下一条', 'probe=send',
        'until=outgoing:0,status:completed,draft:3,unconfirmed:false'], step => {
          if (step === 'arm') armed = true;
          if (step === 'send') {
            assert.equal(key, undefined);
            release();
          }
        });
    } finally {
      release();
    }
  });
  assert.ok(key);
  assert.equal(snapshot(ctx).drafts[id], '下一条');
  assert.deepEqual((await events()).filter(e => e.kind === 'message.steered').map(e => e.payload.operation_id), [key]);
}

// Hold restoration, then hold the history feed after the receipt. The local
// row must be visible across both waits, with a single write to Core.
async function slowRestore(ctx) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const {id} = board.tasks.find(t => t.title === '核对退款金额');
  const message = '请核对退款到账时间';
  const draft = '下一条';
  const route = '/v1/tasks/' + id;
  let ready, showEvents, key;
  const restore = new Promise(resolve => { ready = resolve; });
  const events = new Promise(resolve => { showEvents = resolve; });
  await through(ctx, async (req, status) => {
    if (req.url === route + '/session/restore') await restore;
    if (req.url === route + '/reply') {
      assert.ok(!key, 'duplicate reply');
      assert.equal(status, 200);
      key = req.headers['idempotency-key'];
    }
    if (req.url.startsWith('/v1/events?task_id=' + id) && key) await events;
    return false;
  }, async c => {
    try {
      await native(c, [...startup, 'click=1150,302', 'until=restoring:true,turns:1',
        'text=' + message, 'key=enter',
        'until=outgoing_visible:1,draft:0,restoring:true,turns:1,queue:1',
        'tap=撤回排队消息', 'until=queue:0,outgoing:0,draft:' + message.length,
        'key=enter', 'until=outgoing_visible:1,draft:0,restoring:true,queue:1',
        'local-prompt', 'text=' + draft, 'probe=ready',
        'until=restoring:false,queue:0,outgoing_visible:1,draft:' + draft.length,
        'probe=events', 'until=turns:2,outgoing:0,send_failed:false,draft:' + draft.length], step => {
          if (step === 'ready') {
            assert.equal(key, undefined);
            assert.equal(snapshot(ctx).queue[0].text, message);
            ready();
          } else if (step === 'events') {
            assert.ok(key);
            showEvents();
          }
        });
    } finally {
      ready();
      showEvents();
    }
  });
  const history = await ctx.api('events?task_id=' + id + '&tail=true');
  assert.deepEqual(history.events.filter(e => e.payload?.prompt === message).map(e => e.payload.operation_id), [key]);
}

// Keep the POST response in flight while the next draft is being typed.
async function slowReceipt(ctx) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const {id} = board.tasks.find(t => t.title === '核对退款金额');
  const message = '核实到账时间';
  const draft = '接着查下一笔';
  let release, writes = 0;
  const gate = new Promise(resolve => { release = resolve; });
  await through(ctx, async (req, status) => {
    if (req.method === 'POST' && req.url === '/v1/tasks/' + id + '/reply') {
      writes++;
      assert.ok(status >= 200 && status < 300);
      assert.equal(snapshot(ctx).unknown[id].item.text, message);
      await gate;
    }
    return false;
  }, async c => {
    try {
      await native(c, [...startup, 'click=1150,302', 'until=task_id:' + id, 'wait=450',
        'text=' + message, 'key=enter', 'until=unconfirmed:true,draft:0',
        'text=' + draft, 'until=unconfirmed:true,turns:2,outgoing:0,draft:' + draft.length, 'probe=release',
        'until=unconfirmed:false,send_failed:false,draft:' + draft.length], release);
    } finally {
      release();
    }
  });
  assert.equal(writes, 1);
  assert.equal(snapshot(ctx).drafts[id], draft);
}
const cases={queue,steer,prediction,completions,recall,streaming,streamChart,streamImages,slowRestore,slowSteer,slowReceipt,receipt:c=>interrupted(c,false),steerReceipt:c=>interrupted(c,true),attachmentReceipt};
if(require.main===module)(async()=>{
  for(const [name,test]of Object.entries(cases)){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    if(name==='streaming'||name==='streamChart'||name==='streamImages')process.env.CALA_DESKTOP_BENCH='1';
    await withCore(test);console.log('PASS',name)
  }
})().catch(e=>{console.error(e);process.exitCode=1});
