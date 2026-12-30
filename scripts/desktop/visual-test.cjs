// Real WKWebView lifetime and clipping, including an off-screen recycled row.
const path=require('node:path');
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
withCore(async ctx=>{
  const chart=path.join(ctx.out,'chart');
  await native(ctx,[
    'wait=600','wait=1550','click=65,354','wait=320','click=1150,302','wait=520','wait=350',
    'text=切换网络，看看任务怎么发送','key=enter','until=turns:2,status:completed',
    // A mounted fragment may be hidden while it measures, never visible before it's ready.
    ...Array(12).fill(['web=inline','wait=40']).flat(),'wait=640','web=1/1/1',
    // The scrollbar reduces the width after first paint. Verify the responsive
    // iframe has reflowed before comparing the final visible viewport.
    ...(process.env.CALA_TEST_SCROLLBARS==='Always'?['native=surface:size:chat,217']:[]),
    'wait=350','visual',
    'web=1/1/1,'+chart,'wait=360','key=cmd-f','wait=300','text=直连','wait=350','wait=200',
    'visual-find','expect=hit:true','web=1/1/1','key=escape','wait=290',
    'key=cmd-k','wait=290','web=1/1/1','key=escape','wait=290','web=1/1/1',
    // Click clear space in the editor, away from the live completion.
    'click=1370,767','expect=draft:0','text=fixture-race-images','expect=draft:19','key=enter',
    'until=turns:3,status:completed,draft:0','wait=940','anchor=end',
    'visual-after','web=0/0/0','key=cmd-f','wait=240','key=cmd-a','text=直连','wait=310','key=enter','wait=900','wait=700',
    'visual-back','web=1/1/1','click=998,88','wait=300','anchor=closed','web=0/0/0',
  ]);
  const {tasks}=await ctx.api('snapshot');
  const id=tasks.find(t=>t.title==='核对退款金额').id;
  const {events}=await ctx.api('events?task_id='+id+'&after=0');
  assert(events.some(e=>e.payload?.prompt==='fixture-race-images'));

}).catch(err=>{console.error(err);process.exitCode=1});
