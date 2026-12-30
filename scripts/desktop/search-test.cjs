// Real search, recent destinations and topic launch in isolated Core workspaces.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {longSession}=require('./performance.cjs');
const run=(c,steps,prefs)=>native(c,('wait=670 wait=1600 key=cmd-k wait=440 '+steps).trim().split(/\s+/),null,prefs);
const snapshot=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
async function screens(c){
  await run(c,'expect=goto:true,matches:0 go click=438,86 wait=450 expect=goto_menu:true go-scope key=escape wait=300 '+
    'text=回调 wait=770 expect=matches:3,goto_active:Quick,snippets:1 go-text key=down wait=250 expect=goto_active:Topic go-next '+
    'key=cmd-a text=核对退款金额 wait=730 expect=goto_active:Topic,matches:3 go-exact key=cmd-a text=> wait=360 expect=matches:2,goto_active:Create go-actions '+
    'text=无效 wait=350 expect=matches:0 go-empty key=escape wait=390 click=62,354 wait=320 key=cmd-k wait=380 expect=goto_scoped:true go-project '+
    'text=退款 wait=750 expect=matches:3,goto_active:Quick go-scoped key=down key=enter wait=760 expect=goto:false,scoped:true key=cmd-k wait=430 expect=matches:1,goto_active:Topic go-recent '+
    'click=347,129 wait=430 expect=matches:0 click=388,129 wait=410 expect=matches:1 text=验证局域网设备配对 wait=700 expect=matches:2,goto_active:Topic key=enter wait=500 '+
    'key=cmd-k wait=430 text=>设置 wait=340 key=enter wait=540 expect=settings:0,error:false');
  await run(c,'expect=matches:1,goto_active:Topic key=escape wait=220 key=cmd-k wait=350 text=选项草稿 wait=620 click=326,186 wait=500 expect=form_kind:Topic,prompt:4',null);
  console.log('Exact and partial ranks, scoped visit, command mode, persisted recents, creation options verified.');
}
async function quick(c){
  const old=await snapshot(c);
  await run(c,'marked=zhongwen wait=180 expect-mark=8 commit=中文 wait=390 expect-mark=0 expect=goto:true,session:false text=快捷创建 wait=600 key=enter wait=360 expect=goto_menu:true '+
    'key=end key=enter wait=560 expect=goto_scoped:true,goto_menu:false key=enter wait=110 key=enter until=status:completed,turns:1 wait=440 expect=session:true,goto:false,error:false go-quick');
  const board=await snapshot(c);
  const created=board.topics.filter(t=>!old.topics.some(o=>o.id===t.id));
  assert.equal(created.length,1);
  const p=board.projects.find(p=>p.id===created[0].project_id);
  assert.equal(p.name,'Checkout');
  const task=board.tasks.find(t=>t.topic_id===created[0].id);
  const events=await c.api('events?task_id='+task.id+'&after=0');
  assert.equal(events.events.filter(e=>e.payload?.prompt==='中文快捷创建').length,1);
  console.log('IME, no implicit project, scope keyboard changes and one quick submission verified.');
}
async function message(c){
  await longSession(c,Number(process.env.TURNS||120));
  const query='001';
  const results=await c.api('spaces/personal/archive?kind=task&q='+query);
  assert.equal(results.items.length,1);
  const id=results.items[0].event_id;
  await run(c,'text=退款 wait=130 key=cmd-a text=不存在 wait=170 key=cmd-a text='+query+' wait=740 expect=matches:2,snippets:1 go-message '+
    'key=up wait=210 expect=goto_active:Task key=enter wait=1030 go-match expect=goto:false,session:true,find_open:false,find_event:'+id+',hit:true,later:true,error:false anchor=search '+
    'key=cmd-f until=find_open:true,find_event:'+id+',hit:true wait=340 go-refind key=escape until=find_open:false,session:true');
  console.log('Deep message jump resolved to the exact Core event. Earlier results did not replace it.');
}
async function repeated(c){
  const task=await require('./story-test.cjs').prepareStory(c,'按序检查入账流水');
  const q=await c.api('tasks/'+task.id+'/session/history?q='+encodeURIComponent('等待复核'));
  assert.equal(q.matches.length,1);
  assert.equal(q.matches[0].count,3);
  const id=q.matches[0].event;
  const check=n=>' until=find_open:true,find_event:'+id+',hit:true,find_aligned:true,find_ordinal:'+n+' wait=470 ';
  const steps='wait=670 wait=1690 click=62,354 wait=630 click=1150,302 wait=1360 key=cmd-f wait=380 text=等待复核'+check(0)+'go-repeat-first key=enter'+check(1)+'go-repeat-mid key=enter'+check(2)+'go-repeat-last key=enter'+check(0)+'go-repeat-wrap key=shift-enter'+check(2)+'go-repeat-back';
  await native(c,steps.split(' '));
}
async function seedTitles(c){
  const project_id=(await snapshot(c)).projects.find(p=>p.name==='Checkout').id;
  for(let i=0;i<90;i++){
    const title='定位分组'+String(i).padStart(3,'0');
    await c.api('topics',{project_id,title,prompt:title});
  }
}
async function list(c){
  await seedTitles(c);
  await run(c,'text=定位分组 wait=730 expect=matches:91 key=up wait=510 expect=cursor:90,goto_active:Topic go-last key=enter wait=680 expect=goto:false,scoped:true,error:false '+
    'key=cmd-k wait=400 expect=matches:1 key=escape wait=300');
  const prefs=JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
  assert.equal((await snapshot(c)).topics.find(t=>t.id===prefs.visits.personal[0]).title,'定位分组089');
  console.log('90 titles, wraparound navigation to the final virtualized item and recent visit verified.');
}
module.exports={seedTitles};
if(require.main===module) (async()=>{
  for(const [key,test] of Object.entries({screens,quick,list,message,repeated})){
    if(process.argv.length>2&&!process.argv.includes(key))continue;
    if(key==='message'||key==='repeated')process.env.CALA_DESKTOP_BENCH='1';
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
