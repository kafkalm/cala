const assert=require('node:assert/strict');
if(require.main===module)process.env.CALA_DESKTOP_BENCH='1';
const {withCore,through}=require('./core.cjs');
const {native}=require('./native.cjs');
const {longSession}=require('./performance.cjs');
async function branch(ctx){
 const {api,until}=ctx;
 const t=(await api("snapshot")).tasks.find(t=>t.title==="核对退款金额");
 const fork=await api("tasks",{topic_id:t.topic_id,agent:"codex",fork_from:t.id,title:"分叉核对",prompt:"单独确认订单状态"});
 await api('tasks/'+fork.id+'/run',{});
 await until(async()=>(await api("snapshot")).tasks.find(q=>q.id===fork.id)?.status==="completed");
 return {parent:t,fork};
}
async function children(ctx){
 const {api,until}=ctx;
 const t=(await api("snapshot")).tasks.find(t=>t.title==="核对退款金额");
 const rows=async()=>(await api('snapshot')).tasks.filter(row=>row.parent_task_id===t.id);
 await api('tasks/'+t.id+'/reply',{prompt:'fixture-children'});
 await until(async()=>(await rows()).length===2);
 const tasks=await rows();
 await api('tasks/'+tasks[0].id+'/run',{});
 await until(async()=>(await rows()).some(t=>t.status==='completed'));
 return {parent:t,tasks};
}
async function fork(c){
  await branch(c);
  await native(c,'wait=615 wait=1850 click=58,355 move=5,3 wait=420 fork-board click=1339,269 move=5,3 wait=430 fork-group click=1149,352 move=5,3 wait=920 fork expect=ancestor:true,parent_open:false,turns:1 click=1085,198 move=5,3 wait=780 fork-history expect=parent_open:true,parent_loading:false,parent_turns:1,parent_more:false,parent_cutoff:true click=1377,198 move=5,3 wait=690 fork-parent expect=ancestor:false,related:1 click=998,88 wait=680 expect=ancestor:true,related:0 click=998,88 wait=320 expect=session:false'.split(" "));
  console.log('Opened the fold, jumped to parent, returned to fork and dismissed.');
}
async function forkHistory(c){
  await longSession(c,40);
  const {parent}=await branch(c);
  await c.api("tasks/"+parent.id+"/reply",{prompt:"核对退款记录 #41",expected_idle:true});
  await c.until(async()=> (await c.api("snapshot")).tasks.find(t=>t.id===parent.id)?.status==="completed");
}
async function cutoff(c){
  await forkHistory(c);
  await native(c,"wait=645 wait=2140 click=58,355 move=5,3 wait=370 click=1339,269 move=5,3 wait=460 cutoff-group tap=分叉核对~·~已完成 move=5,3 until=ancestor:true,parent_open:false wait=340 click=1061,196 move=5,3 until=parent_open:true,parent_loading:false,parent_more:true,parent_cutoff:true wait=410 fork-old scroll=4,1200,451 wait=710 scroll=8,1200,451 wait=710 scroll=12,1200,451 wait=710 scroll=20,1200,451 wait=710 scroll=20,1200,451 wait=710 scroll=52,1200,451 wait=690 fork-paged expect=parent_turns:41,parent_more:false,parent_cutoff:true,turns:1,error:false".split(" "));
  console.log('All 41 parent prompts paged to the cutoff. Omitted a later parent reply.');
}
async function split(c){
  const {parent,tasks}=await children(c);
  const first='tap=协作~·~检查重试次数';
  const next='tap=协作~·~核对订单状态';
  const close='tap=关闭|bottom move=5,3 until=split_session:false,turns:2,draft:5,error:false';
  await native(c,[
    'wait=570 wait=1820 click=58,355 move=5,3 wait=390 children-board',
    'click=753,271 move=5,3 until=child_events:1,turns:2 wait=720 children',
    'tap=展开会话 move=5,3 until=rail_width:240,tools:true,files:true wait=740 children-wide',
    first,'move=3,2 until=split_session:true,split_main:false,other_turns:2,turns:1,split_ratio:56 wait=610 children-pane',
    next,'move=3,2 until=status:queued,other_turns:2 wait=430 children-other',
    first,'move=4,3 until=turns:1 wait=320 click=1377,765 text=右侧草稿 wait=390',
    'click=795,765 text=主会话草稿 wait=540 children-typed expect=split_main:true,draft:5,other_draft:4',
    next,'move=5,3 until=status:queued,other_draft:5',
    first,'move=3,2 until=draft:4,turns:1 wait=380 children-back',
    'key=enter click=740,762 until=split_main:true,draft:5,other_draft:0,other_turns:2,other_status:completed wait=520 children-sent',
    'drag=1022,472,891,471 wait=690 children-resized expect=split_ratio:42',
    close,'until=tools:true,files:true wait=360 children-closed',
    first,'until=split_session:true,split_main:false',close,'until=tools:true,files:true',
    'key=cmd-shift-b until=tools:false,explorer_preferred:false',
    first,'until=split_session:true,split_main:false',close,'wait=440 expect=tools:false,explorer_preferred:false',
  ].join(' ').split(' '));
  const events=async t=>JSON.stringify((await c.api("events?task_id="+t.id+"&after=0")).events);
  const main=await events(parent),child=await events(tasks[0]);
  assert.ok(!main.includes("右侧草稿")&&!main.includes("主会话草稿"));
  assert.ok(child.includes("右侧草稿")&&!child.includes("主会话草稿"));
  assert.equal((await c.api("tasks/"+tasks[1].id)).status,"queued");
  console.log("Only the addressed child received the text. Parent draft retained across focus changes, switch, resize and closing.");
}
// Finish a real move in the parent while the child owns the focused pane.
async function filePending(c){
  const fs=require('node:fs');
  const path=require('node:path');
  const {workspace,context}=require('./tools-fixture.cjs');
  const {parent}=await children(c);
  const {root}=await workspace(c);
  const source=path.join(root,'totals.txt');
  const moved=path.join(root,'明细.txt');
  const original=fs.readFileSync(source,'utf8');
  let deferred=false, split=false;
  await through(c,async (request,status)=>{
    if(request.method==='PUT' && request.url==='/v1/tasks/'+parent.id+'/files'){
      assert.equal(status,200);
      deferred=true;
      await c.until(()=>split);
    }
  }, async proxy=>{
    await native(proxy,[
      'wait=570','wait=1820','click=58,355','move=5,3','wait=390','click=753,271',
      'until=child_events:1,turns:2','wait=580','tap=展开会话','until=tools:true,files:true','wait=600',
      'tap=totals.txt|top','until=tab:file,loaded:true,dirty:false','wait=420',
      ...context('totals.txt'),'tap=重命名','wait=240','button=重命名','text=明细','key=enter',
      'until=tree_busy:true','wait=280','tap=协作~·~检查重试次数',
      'until=split_session:true,split_main:false,turns:1','probe=child','expect=split_main:false,draft:0',
      'tap=关闭|bottom','until=split_session:false,tools:true,files:true,tabs:1,tree_busy:false,tree_error:false',
      'button=明细.txt','button=关闭~明细.txt','tap=源码','key=cmd-a','text=复核完成',
      'until=dirty:true','until=dirty:false,file_bytes:12','probe=saved'
    ],stage=>{
      if(stage==='child'){
        assert(deferred);
        assert.equal(fs.readFileSync(moved,'utf8'),original);
        split=true;
      }
    });
  });
  assert(split);
  assert.equal(fs.existsSync(source),false);
  assert.equal(fs.readFileSync(moved,'utf8'),'复核完成');
}
module.exports={branch,children,forkHistory};
if(require.main===module)(async()=>{
 for(const [name,test]of Object.entries({fork,cutoff,split,filePending})){
   if(process.argv.length>2&&!process.argv.includes(name))continue;
   await withCore(test);
 }
})().catch(e=>{console.error(e);process.exitCode=1});

