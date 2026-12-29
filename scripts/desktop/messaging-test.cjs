// Message routing, restart and real Core receipts in a temporary workspace.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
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
    'scroll=-9,1000,689','wait=390','click=1380,716','wait=630','expect=queue:2,draft:7'
  ];
  await native(ctx,steps,null,{queue_default:true});
  const stored=snapshot(ctx);
  assert.deepEqual(stored.queue.filter(m=>m.task===id).map(m=>m.text),['排队第二条',longNote]);
}
const cases={queue,steer,prediction,recall,streaming};
if(require.main===module)(async()=>{
  for(const [name,test]of Object.entries(cases)){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    if(name==='streaming')process.env.CALA_DESKTOP_BENCH='1';
    await withCore(test);console.log('PASS',name)
  }
})().catch(e=>{console.error(e);process.exitCode=1});

