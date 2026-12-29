// Exercise live board projections in both clients against a single private Core.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {electron}=require('./electron.cjs');
const path=require('node:path');
const fs=require('node:fs');
const assert=require('node:assert/strict');
process.env.EMPTY='1';
process.env.CALA_DESKTOP_BENCH='1';
const snapshot=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
async function progress(c){
  const workdir=path.join(c.dir,'Checkout');
  fs.mkdirSync(workdir);
  const {id:project_id}=await c.api('projects',{workdir,name:'Checkout',icon:'🛒',space_id:'personal'});
  const start=(title,extra)=>c.api('topics/start',{project_id,title,prompt:title,agent:'codex',...extra});
  await start('核对退款金额');
  await start('检查回调重试');
  await start('跟进实现计划');
  await start('交叉核对订单');
  await start('运行订单回归测试');
  await start('验证局域网设备配对');
  const ready=await c.until(async()=>{
    const b=await snapshot(c);
    return b.requests?.length===2&&['plan','tool','text'].every(kind=>b.tasks.some(t=>t.status==='running'&&t.preview?.kind===kind))&&b;
  });
  assert.equal(ready.tasks.find(t=>t.preview?.kind==='tool').preview.action,'run');
  const id=ready.requests.find(q=>q.interaction.kind==='approval').task_id;
  await c.api('tasks/'+id+'/interrupt',{});
  await c.until(async()=> (await snapshot(c)).tasks.some(t=>t.id===id&&t.status==='interrupted'));
  if(!process.env.NATIVE_ONLY)await electron(c,async({open,shot,page})=>{
    await open();
    const card=t=>page.locator('.execution-card').filter({hasText:t}).first();
    await card('检查回调重试').locator('[data-kind=tool]').waitFor();
    await card('跟进实现计划').locator('[data-kind=plan]').waitFor();
    await card('验证局域网设备配对').getByText('查看中断').first().waitFor();
    await shot('board-progress');
    await open('dark');
    await shot('board-progress-dark');
  });
  if(!process.env.REFERENCE_ONLY){
    await native(c,('wait=750 wait=1600 button=验证局域网设备配对~·~查看中断 move=5,3 wait=330 board-progress '+
      'click=36,30 move=5,3 wait=740 board-progress-dark tap=验证局域网设备配对~·~查看中断 until=session:true,status:interrupted,pending:0').split(' '));
  }
  console.log('PASS board progress');
}
withCore(progress).catch(e=>{console.error(e);process.exitCode=1});

