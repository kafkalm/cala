const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const snapshot=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
const enter='click=1291,87 wait=380 key=end key=enter wait=750 ';
async function add(c,titles){
  const b=await snapshot(c);
  const ids=[];
  for(let [i,title] of titles.entries()){
    const project_id=b.projects[1+i%2].id;
    const p=await c.api('topics',{project_id,title,prompt:title});
    await c.api('topics/'+p.id+'/archive',{});
    ids.push(p.id);
    await sleep(4);
  }
  return ids;
}
async function scenes(c){
  let ids;
  const steps='wait=640 wait=1660 click=1291,87 wait=420 board-menu click=1170,169 wait=730 archive-empty expect=archive_rows:0 '+
    'probe=seed click=331,106 wait=520 '+enter+
    'expect=archive_rows:3,archive_more:false archive click=507,170 wait=220 text=退款 wait=710 expect=archive_rows:1 archive-hit '+
    'click=1341,241 wait=850 expect=archive_rows:0,archive_error:false archive-restored click=55,352 move=5,3 wait=760 expect=scoped:true,archive_rows:1 archive-project';
  await native(c,steps.split(/\s+/),async name=>{
    if(name==='seed')ids=await add(c,['重新检查终端环境变量','整理仓库接入清单','确认批量退款记录']);
  });
  const b=await snapshot(c);
  assert.deepEqual(b.topics.filter(t=>ids.includes(t.id)).map(t=>t.id),[ids[2]]);
  console.log('Scope, query, keyboard menu, restore in place and Core snapshot verified.');
}
async function paging(c){
  let ids=await add(c,Array.from({length:65},(_,i)=>'已归档条目'+String(i+1).padStart(3,'0')));
  const steps='wait=630 wait=1730 '+enter+
    'expect=archive_rows:50,archive_more:true click=508,170 wait=210 key=tab wait=230 expect=archive_selected:0 key=down key=down key=enter wait=660 '+
    'expect=archive_rows:49,archive_selected:2,archive_error:false archive-keyboard scroll=-44,690,473 wait=880 expect=archive_rows:64,archive_more:false '+
    'key=end wait=450 expect=archive_selected:63 archive-last key=enter wait=720 expect=archive_rows:63,archive_selected:62,error:false archive-next '+
    'key=home wait=440 key=shift-tab wait=380 text=条目064 wait=530 expect=archive_rows:1';
  await native(c,steps.split(/\s+/));
  const b=await snapshot(c);
  assert.deepEqual(b.topics.filter(t=>ids.includes(t.id)).map(t=>t.id).sort(),[ids[62],ids[0]].sort());
  console.log('65 topics, first and last page restores, keyboard focus and result identities verified.');
}
// The device page contains the workspace policy above the session trash.
const bottom=['scroll=-40,1167,548','wait=350'];
const devices=['until=connected:true','tap=用户设置','until=settings:0',
  'tap=设备','until=settings:3',...bottom];
async function policy(c,days,ids){
  const result=await c.api('session-retention');
  assert.equal(result.trash_days,days);
  assert.equal(result.trashed,ids.length);
  assert.deepEqual(result.sessions.map(s=>s.id).sort(),[...ids].sort());
}
async function retention(c){
  const row=(await c.api('snapshot')).tasks.find(t=>t.title==='核对退款金额');
  const task=await c.api('tasks/'+row.id);
  assert.ok(task.session.native_session_id);
  await c.api('tasks/'+task.id,undefined,'DELETE');
  await policy(c,30,[task.id]);
  const open=['tap=30~天|bottom','until=preference:true'];
  const shorten=[...open,'tap=7~天|bottom','until=preference:false','button=保存|bottom'];
  await native(c,[...devices,'until=trash_count:1',...open,'key=up','key=escape',
    'until=settings:3,preference:false','button=30~天|bottom',...shorten,'tap=取消|bottom','button=30~天|bottom','probe=cancel',
    ...shorten,'tap=保存|bottom','button=已删除的会话~·~1','button=7~天|bottom','probe=saved',
    'tap=已删除的会话~·~1',...bottom,'button=恢复','trash-restore','tap=恢复',
    'until=trash_count:0','key=escape','button=核对退款金额~·~已完成',
    'tap=核对退款金额~·~已完成','until=task_id:'+task.id+',status:completed'],async name=>{
    await policy(c,name==='cancel'?30:7,[task.id]);
  });
  await policy(c,7,[]);
  const restored=await c.api('tasks/'+task.id);
  assert.equal(restored.topic_id,task.topic_id);
  assert.equal(restored.session.native_session_id,task.session.native_session_id);
}
async function purge(c){
  const {parent,fork}=await require('./related-test.cjs').branch(c);
  await c.api('tasks/'+parent.id+'?cascade=true',undefined,'DELETE');
  await policy(c,30,[parent.id,fork.id]);
  const remove='tap=永久删除~·~分叉核对';
  await native(c,[...devices,'until=trash_count:2','tap=已删除的会话~·~2',...bottom,
    remove,'tap=取消|bottom','probe=cancel-one',remove,'tap=永久删除|bottom',
    'until=trash_count:1','button=已删除的会话~·~1','probe=one',
    'tap=清空回收站','tap=取消|bottom','probe=cancel-all','tap=清空回收站',
    'button=清空回收站~·~1','trash-empty-confirm','tap=清空回收站~·~1',
    'until=trash_count:0','trash-empty'],async name=>{
    await policy(c,30,name==='cancel-one'?[parent.id,fork.id]:[parent.id]);
  });
  await policy(c,30,[]);
  assert.ok(!(await c.api('snapshot')).tasks.some(t=>[parent.id,fork.id].includes(t.id)));
}
module.exports={add};
if(require.main===module) (async()=>{
  for(const [key,test]of Object.entries({scenes,paging,retention,purge})){
    if(process.argv.length>2&&!process.argv.includes(key))continue;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
