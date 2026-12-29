const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');

const scenarios={
  question:'wait=610 wait=1700 click=72,354 wait=380 tap=运行订单回归测试~·~允许重试退款吗？ wait=560 wait=280 request expect=pending:1 text=请暂停 wait=340 request-text click=998,86 wait=380 tap=运行订单回归测试~·~允许重试退款吗？ wait=610 request-return key=enter wait=750 wait=910 until=status:completed,display_status:completed,answered:1,pending:0 wait=330 request-result',
  approvalKey: 'wait=610 wait=1700 click=72,313 wait=370 tap=验证局域网设备配对~·~允许局域网配对吗？ until=pending:1 wait=300 key=enter key=space wait=480 expect=pending:1,answered:0 key=tab wait=140 key=down key=down wait=230 approval-decline key=enter until=status:completed,display_status:completed,answered:1,pending:0',
  approval:'wait=610 wait=1700 click=72,313 wait=370 tap=验证局域网设备配对~·~允许局域网配对吗？ wait=640 wait=270 approval expect=pending:1 click=1065,441 wait=360 approval-details click=1065,441 wait=320 click=1044,403 wait=750 wait=680 until=status:completed,display_status:completed,answered:1,pending:0 wait=330 approval-result'
};
async function run(ctx,kind,steps){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const item=board.requests.find(r=>r.interaction.kind===(kind==='approvalKey'?'approval':kind));
  await native(ctx,steps.split(' '));
  const task=await ctx.api('tasks/'+item.task_id);
  const messages=await ctx.api('events?task_id='+item.task_id+'&tail=true&requests=true');
  const result=messages.events.filter(e=>e.kind==='request.answered');
  assert.equal(result.length,1);
  assert.equal(result[0].payload.id,item.id);
  const answer=result[0].payload.reply;
  if(kind==='question')assert.equal(answer.answers[0].text,'请暂停');
  else assert.equal(answer.action_id,'decline');
  assert.equal(task.status,'completed');
}
async function expired(ctx) {
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const item=board.requests.find(r=>r.interaction.kind==='question');
  const steps='wait=640 wait=1700 click=72,354 wait=360 tap=运行订单回归测试~·~允许重试退款吗？ until=pending:1 text=不应发送 probe=expire until=status:interrupted,pending:0,answered:0,request_closed:1 wait=500 request-expired click=998,86 wait=460 until=session:false interrupted-board';
  await native(ctx,steps.split(' '),()=>ctx.api('tasks/'+item.task_id+'/interrupt',{}));
  const log=await ctx.api('events?task_id='+item.task_id+'&tail=true&requests=true');
  const related=log.events.filter(e=>e.payload?.id===item.id);
  // A terminal transition expires pending requests in place. It need
  // not emit a separate request.expired event for each interrupted form.
  assert(log.events.some(e=>e.kind==='interrupted'));
  assert(related.some(e=>e.kind==='request.pending'));
  assert(!(await ctx.api('tasks/'+item.task_id+'/requests')).requests.some(q=>q.id===item.id));
  assert(!JSON.stringify(log.events).includes('不应发送'));
  assert(!related.some(e=>e.kind==='request.answered'));
  assert(!fs.readFileSync(path.join(ctx.env.CALA_DATA_DIR,'desktop.json'),'utf8').includes('不应发送'));
}
async function secret(ctx) {
  const prefix='wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 text=secret key=enter wait=1100 wait=470 expect=pending:1 text=合成样本 wait=270 click=998,85 wait=340 anchor=closed';
  await native(ctx,prefix.split(' '));
  const file=path.join(ctx.env.CALA_DATA_DIR,'desktop.json');
  const parsed=fs.readFileSync(file,'utf8');
  assert(!parsed.includes('合成样本'),'secret persisted');
}
(async()=>{
  for (const [name,steps] of Object.entries({...scenarios,secret:'',expired:''})) {
    if (process.argv.length>2&&!process.argv.includes(name)) continue;
    await withCore(ctx=>name==='secret'?secret(ctx):name==='expired'?expired(ctx):run(ctx,name,steps));
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
