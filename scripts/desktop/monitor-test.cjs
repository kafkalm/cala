const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const run=(c,steps,pref)=>native(c,('wait=720 wait=1730 '+steps).trim().split(/\s+/),null,pref);
const read=c=>JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
async function notices(c){
  await run(c,'click=1293,32 wait=580 expect=alerts:true,alert_count:4,awaiting:2,merges:2,unread:0 notices '+
    'key=down key=enter wait=970 expect=session:true,alerts:false,pending:1,full_chat:false notice-pending '+
    'click=998,87 wait=420 click=1293,32 wait=500 click=1100,321 wait=940 expect=session:true,alerts:false,pending:0,full_chat:false notice-git '+
    'click=998,87 wait=440 click=65,357 wait=290 click=1293,32 wait=550 expect=scoped:true,alerts:true,alert_count:4 notice-again');
  const b=await c.api('workspace/spaces/personal/snapshot?cards=true');
  assert.equal(b.requests.filter(r=>r.status==='pending').length,2);
  console.log('Request and merge routing checked. Scope kept all Space activity and both approvals untouched.');
}
async function related(c){
  await run(c,"click=1293,32 wait=510 click=1100,321 wait=840 expect=commander:true,child_events:0,team_open:false team-session click=1142,173 wait=470 expect=team_open:true team-open click=1115,238 wait=780 expect=commander:false,team_open:false,related:1 team-worker click=1141,173 wait=340 team-list click=1403,88 wait=470 expect=team_open:true,full_chat:true team-wide click=473,174 wait=810 expect=commander:true,related:0,full_chat:false team-commander");
  console.log("No duplicate team events, expand member, jump back to commander, restore parent window size.");
}
async function seedUnread(c){
  const snapshot=()=>c.api('workspace/spaces/personal/snapshot?cards=true');
  const workdir=path.join(c.dir,'local');
  fs.mkdirSync(workdir);
  const project_id=(await c.api('projects',{name:'核验',workdir,space_id:'personal'})).id;
  for(const title of ['保存标签页顺序','恢复终端目录']){
    const t=await c.api('topics/start',{project_id,title,prompt:title,agent:'codex'});
    await c.until(async()=> (await c.api('tasks/'+t.task.id)).status==='completed');
  }
  await c.until(async()=> (await snapshot()).tasks.filter(t=>t.unread_event).length===2);
  return snapshot;
}
async function unread(c){
  const snapshot=await seedUnread(c);
  await run(c,'click=1293,32 wait=650 notice-unread expect=alerts:true,unread:2 '+
    'tap=全部已读 move=5,3 until=alerts:true,unread:0,reading_all:false,error:false wait=360 notice-read');
  assert.equal((await snapshot()).tasks.filter(t=>t.unread_event).length,0);
  console.log('Marked only the unread group seen, verified against the Core.');
}
async function meters(c){
  await run(c,'expect=metrics:3 click=1247,88 move=5,3 wait=430 expect=metric_menu:true meters '+
    'key=end key=space wait=24 expect=metrics:11 key=up key=space wait=24 expect=metrics:15 key=down key=space wait=400 expect=metrics:7 click=1230,378 move=5,3 wait=530 expect=metrics:15 meters-all '+
    'key=escape wait=440 meters-bar click=1246,87 wait=390 click=1232,222 wait=385 click=1233,257 move=5,3 wait=400 expect=metrics:12 meters-work '+
    'key=escape wait=350 click=1293,32 move=5,3 wait=440 alerts');
  assert.deepEqual(read(c).telemetry,[false,false,true,true]);
  await run(c,'expect=metrics:12,meter_reads:0 click=55,352 wait=2500 expect=meter_reads:0 click=1246,88 wait=420 key=home key=space wait=620 '+
    'expect=metrics:13 key=down key=enter wait=470 expect=metrics:15 key=escape wait=300 expect=metric_menu:false,error:false',null);
  assert.deepEqual(read(c).telemetry,[true,true,true,true]);
  console.log('Four metric switches, disabled query count across project change, restart and keyboard controls verified.');
}
module.exports={seedUnread};
if(require.main===module) (async()=>{
  for(const [name,test]of Object.entries({meters,notices,unread,related})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
