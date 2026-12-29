const assert=require("node:assert/strict");
const {withCore}=require("./core.cjs");
const {native}=require("./native.cjs");
const streamDigest = require('node:crypto').createHash('sha256').update('正在整理结果。').digest('hex');
async function botSeed(c,kind="work"){
 const {api,until}=c;
 const send=async(text,extra={})=>{
  const res=await api('bot/send',{id:require('node:crypto').randomUUID(),agent:'codex',space:'personal',zone:'Asia/Shanghai',text,...extra});
  const s=await until(async()=>{let v=(await api('workspace/activity?flow='+res.flow)).items[0];return v&&!["running","stopping"].includes(v.state)?v:null});
  if(s.state==='error')throw Error('Bot fixture error '+s.text?.slice(0,100));
  return res.flow
 };
 if(kind==="memory"||kind==="work")await send('记住，周报按项目分组。');
 if(kind==="files"||kind==="work"){
  await send("fixture-files");await send("帮我找一下最新的登录说明。")
 }
 if(kind==="plans"||kind==="work")await api("bot/schedules",{enabled:false,name:"汇总待合入的改动",prompt:"fixture-brief",space:"personal",time:"09:30",days:[1,2,3,4,5],zone:"Asia/Shanghai"});
 if(kind==="question"||kind==="work")await send("顺便帮我看下订单回归。");
 if(kind==="waiting"||kind==="work"){
  await api("bot/send",{id:require("node:crypto").randomUUID(),space:"personal",agent:"codex",zone:"Asia/Shanghai",text:"把 Tide 本周的改动整理成一页周报。"});
  await until(async()=>(await api("bot/jobs")).items.find(v=>v.progress));
 }
}
const open='wait=660 wait=1760 click=1355,30 wait=550 wait=700 expect=bot:true,bot_pane:Pulse,bot_error:false ';
const run=(ctx,steps)=>native(ctx,steps.trim().split(/\s+/));
async function empty(c){
 await run(c,open+'expect=bot_entries:0 bot-landing click=1366,92 move=5,3 wait=500 expect=bot_side:true bot-side '+
 'click=1290,91 move=5,3 wait=460 bot-side-pulse wait=10000 bot-side-wrap key=escape wait=280 click=1368,89 wait=440 expect=bot_side:false '+
 'click=1084,92 wait=330 bot-search click=1160,91 wait=430 bot-settings click=1121,92 wait=220 bot-pulse click=1122,94 wait=220 bot-chat '+
 'click=1402,90 wait=250 expect=bot:false');
}
async function work(c){
 await botSeed(c);
 await run(c,open+'until=bot_entries:12,bot_questions:1,bot_active:2 move=5,3 bot-work click=1103,161 wait=240 bot-jobs '+
 'key=escape wait=380 bot-jobs-back click=1113,452 until=bot_files:2 wait=290 bot-files click=1292,375 until=bot_versions:2 wait=340 bot-file '+
 'click=1140,386 wait=240 expect=bot_quote:true bot-quote key=escape key=escape wait=260 key=escape wait=170 expect=bot_quote:false,bot_pane:Pulse '+
 'click=1122,638 until=bot_plans:1 wait=320 bot-plans key=escape wait=280 click=1140,682 wait=610 bot-plan-detail key=escape wait=210 '+
 'click=1375,642 wait=590 bot-plan-new key=escape wait=260 click=1085,92 wait=490 bot-history click=1151,160 text=周报 wait=640 bot-search-hit click=1160,94 wait=470 bot-preferences '+
 'click=1105,256 wait=630 bot-memory key=escape wait=370 click=1352,203 wait=940 bot-models key=escape wait=280 click=1122,93 wait=320 expect=bot_pane:Pulse');
}
async function pendingQuestion(c){
 const ask=(await messages(c)).find(e=>e.kind==="ask"&&e.pending);
 assert.ok(ask);
 const {interaction,submit}=ask.data;
 assert.equal(submit,"继续");
 assert.equal(interaction.kind,"question");
 assert.equal(interaction.questions.length,1);
 const [q]=interaction.questions;
 assert.equal(q.mode,"single");
 assert.equal(q.text,"这次回归用哪个环境？");
 assert.deepEqual(q.options.map(o=>o.label),["预发布环境","本地环境"]);
 return {id:ask.id,reply:{kind:"question",answers:[{question_id:q.id,option_ids:[q.options[0].id]}]}};
}
async function answered(c,action){
 const reply=await result(c,"已选择预发布环境。");
 const ask=(await messages(c)).find(e=>e.id===action.id);
 assert.equal(ask.pending,false);
 assert.deepEqual(ask.answer,action.reply);
 assert.equal(reply.flow,ask.flow);
}
async function cancelQuestion(c){
 await botSeed(c,"question");
 const {id}=await pendingQuestion(c);
 await run(c,open+"until=bot_questions:1 tap=取消提问 until=bot_questions:0,bot_active:0,bot_error:false bot-question-cancel");
 const ask=(await messages(c)).find(e=>e.id===id);
 assert.equal(ask.state,"stopped");
 assert.equal(ask.pending,false);
 assert.equal(ask.answer,null);
}
async function lists(c){
 await botSeed(c);
 const count=async q=>(await c.api("workspace/activity?tab=chat&q="+encodeURIComponent(q))).items.length;
 const hits=await count("周报");
 assert.equal(hits,6);
 await run(c,open+"until=bot_entries:12,bot_questions:1,bot_active:2 click=1103,161 until=bot_pane:Jobs bot-list-jobs "+
  "key=escape until=bot_pane:Pulse click=1113,452 until=bot_pane:Files,bot_files:2 bot-list-files "+
  "key=escape until=bot_pane:Pulse click=1122,638 until=bot_pane:Schedules,bot_plans:1 bot-list-plans "+
  "tap=搜索聊天记录 until=bot_pane:Search,bot_history:12 click=1151,160 text=周报 until=bot_history:"+hits+" bot-list-search "+
  "key=cmd-a text=zz-no-hit until=bot_history:0 wait=350 expect=bot_history:0,bot_error:false bot-list-empty key=cmd-a key=backspace until=bot_history:12 "+
  "click=1160,91 until=bot_pane:Settings click=1122,93 until=bot_pane:Pulse,bot_questions:1,bot_active:2,bot_entries:12,bot_error:false bot-list-back");
 await pendingQuestion(c);
}
async function respond(c){
 await botSeed(c);
 const action=await pendingQuestion(c);
 const menu=require('./tools-fixture.cjs').menu.join(' ');
 await run(c,open+'until=bot_entries:12,bot_questions:1,bot_active:2 tap=预发布环境 wait=180 bot-question tap=继续 until=bot_questions:0,bot_active:1 wait=520 bot-answered '+
 'click=1364,92 move=5,3 wait=550 expect=bot_side:true bot-docked click=1291,91 move=5,3 wait=570 bot-docked-pulse click=1128,257 move=5,3 until=config_loaded:true wait=680 '+
 'expect=session:true,session_full:true,session_project:true,bot:true,bot_docked:true,bot_pane:Pulse,bot_error:false bot-opened '+
 menu+' tap=显示目录 move=5,3 until=tool_menu:false,tools:true,bot_docked:false wait=1000 bot-session-tools '+
 menu+' tap=收起目录|left move=5,3 until=tool_menu:false,tools:false,bot_docked:true wait=810 bot-session-back '+
 'tap=收回会话 move=5,3 wait=650 expect=session:true,session_full:false,bot:false bot-collapsed');
 await answered(c,action);
}
async function delivery(c){
 await botSeed(c,"files");
 await run(c,open+'until=bot_entries:7 wait=400 bot-delivery click=1113,408 until=bot_versions:1 wait=570 bot-delivery-open '+
  'click=1150,442 wait=310 expect=bot_quote:true text=看一下引用的是哪一版？ key=enter wait=690 until=bot_sent:true,bot_quote:false,bot_idle:true wait=430 bot-delivery-reply');
 await result(c,"这是第一版。");
}
const openPlan=open+"tap=定时任务 until=bot_pane:Schedules,bot_plans:1 tap=汇总待合入的改动 until=bot_detail:1 ";
async function schedules(c){
 await botSeed(c,"plans");
 const route="bot/schedules";
 const list=async()=> (await c.api(route)).items;
 const plan=(await list())[0];
 await run(c,openPlan+
  'tap=编辑任务 until=bot_edit:true,bot_next:true,bot_valid:true wait=240 bot-plan-edit key=cmd-a text=每日看板 '+
  'tap=重复 key=down key=enter wait=650 until=schedule_rule:daily,bot_valid:true bot-plan-daily tap=保存 '+
  'until=bot_detail:1,bot_writing:false wait=530 expect=bot_error:false bot-plan-saved tap=立即运行 wait=650 '+
  'until=bot_runs:1,bot_writing:false wait=850 bot-plan-run expect=bot_error:false click=1248,556 until=bot_versions:1 wait=440 bot-run-file expect=bot_error:false');
 const saved=(await list())[0];
 assert.equal(saved.name,"每日看板");
 assert(!saved.enabled);
 assert.equal(saved.time,plan.time);
 assert.deepEqual(saved.days,[1,2,3,4,5,6,7]);
 const data=await c.until(async()=>{const rows=(await c.api(route+"/"+plan.id+"/runs")).items;return rows[0]&&rows[0].state!=="running"?rows[0]:null});
 assert.equal(data.state,"idle");
 assert(data.file);
 const file=await c.api("bot/files/"+data.file);
 assert.equal(file.name,"简报.md");
 console.log("schedule delivered",file.bytes);
}
async function remove(c){
 await botSeed(c,"plans");
 await run(c,openPlan+"tap=删除 wait=320 expect=bot_remove:true bot-plan-confirm "+
    "tap=取消 wait=230 expect=bot_remove:false tap=删除 until=bot_remove:true tap=确认删除 until=bot_detail:0,bot_plans:0,bot_writing:false bot-plans-empty");
 assert.equal((await c.api("bot/schedules")).items.length,0);
}
async function memory(c){
 await botSeed(c,"memory");
 await run(c,open+"click=1160,91 wait=390 click=1105,256 until=bot_memory:1 wait=330 click=1368,363 wait=330 bot-memory-edit click=1144,322 key=cmd-a text=按优先级分组 click=1341,462 wait=560 bot-memory-saved");
 const entries=await c.api("bot/memory?space=personal");
 assert.equal(entries.items.length,1);
 assert.equal(entries.items[0].value,"按优先级分组");
 await run(c,open+"click=1160,91 wait=410 click=1105,256 until=bot_memory:1 wait=230 click=1397,361 wait=390 bot-memory-erase click=1340,366 until=bot_memory:0 wait=420 bot-memory-empty");
 assert.equal((await c.api("bot/memory?space=personal")).items.length,0);
}
const messages=async c=>(await c.api("workspace/activity?tab=chat&limit=100")).items;
const result=async(c,text)=>c.until(async()=>{
 const rows=await messages(c);
 if(rows.some(i=>i.kind==="error"))throw Error(rows.find(i=>i.kind==="error").text.slice(-150));
 return rows.find(i=>i.text===text);
});
const type=text=>"click=507,770 text="+text+" key=enter wait=450 until=bot_sent:true,bot_error:false ";
async function markup(c){
 await run(c,open+type("按项目列出本周的进度。")+"until=bot_entries:2,bot_idle:true move=5,3 wait=630 bot-week "+
  type("把发布清单按完成情况列出来。")+"until=bot_entries:4,bot_idle:true move=5,3 wait=640 bot-release-list expect=bot_error:false");
 const entries=await messages(c);
 assert(entries.some(e=>e.text.includes("本周进度")));
 assert(entries.some(e=>e.text.includes("检查退款流程")));
}
async function client(c){
 await run(c,open+type("仅输出文本")+"until=bot_entries:2,bot_idle:true expect=bot_theme:light bot-literal "+
  type("设置深色")+"until=bot_theme:dark,bot_idle:true wait=550 bot-dark "+
  type("设置浅色")+"until=bot_theme:light,bot_idle:true wait=550 bot-light "+
  type("更改管家")+"until=bot_idle:true wait=440 bot-agent-change");
 await result(c,"next agent saved");
 const actions=(await messages(c)).filter(e=>e.kind==="client");
 assert.equal(actions.length,3);
 assert(actions.every(e=>e.answer.status==="applied"));
 assert.equal((await c.api("bot/agent")).selection.model,"fixture-worker");
}
async function navigate(c){
 await run(c,open+type("连续操作")+"until=bot_theme:dark,bot_view:radar,bot_idle:true,bot_side:true wait=340 bot-radar");
 const moves=(await messages(c)).filter(i=>i.data?.action==="navigate");
 assert.equal(moves.length,1);
 assert.deepEqual(moves[0].answer.actual,{view:"radar",project:"inspiration"});
}
async function created(c){
 const file=require('node:path').join(c.dir,"create-request.txt");
 require("node:fs").writeFileSync(file,"新建 Cala Test 2");
 await run(c,open+"click=507,771 textfile="+file+" key=enter wait=390 "+"until=bot_view:radar,bot_idle:true wait=500 bot-created");
 await result(c,"Cala Test 2 Radar opened");
}
function loginTopic(c){
 return c.api("topics/start",{project_id:"inspiration",agent:"codex",title:"登录页",prompt:"登录页"});
}
async function reveal(c){
 const row=await loginTopic(c);
 const pending=async()=> (await c.api("workspace/spaces/personal/snapshot?cards=true"))
   .tasks.find(task=>task.id===row.task.id)?.unread_event;
 const event=await c.until(pending);
 const {focus}=await run(c,open+type("打开登录页会话")+"until=session:true,session_full:true,session_project:true,bot_side:true,bot_idle:true move=5,3 window=state wait=650 bot-reveal wait=820 window=state");
 assert.equal(focus.length,2);
 assert.equal(focus[0],focus[1],"Foreground changed while reading the session");
 const after=await pending();
 console.log("Session completion",focus[0]?"foreground":"background",after?"unread":"read");
 if(focus[0])assert.ok(!after,"A visible completion still shows as unread");
 else assert.equal(after,event,"Opening a background session must preserve the unread event");
 await result(c,"Login session opened");
 const delivered=(await messages(c)).find(i=>i.data?.action==="reveal");
 assert.equal(delivered.answer.actual.task,row.task.id);
}
async function moved(c){
 await loginTopic(c);
 await run(c,open+type("稍后打开登录页会话")+"click=56,357 move=5,3 wait=520 until=bot_idle:true expect=session:false bot-moved");
 await result(c,"已保留当前页面。");
 const delivered=(await messages(c)).find(i=>i.data?.action==="reveal");
 assert.equal(delivered.answer.status,"failed");
}
async function stream(c){
 await run(c,open+"native=activate window=state "+type("fixture-stream")+"wait=260 bot-reply window=state until=bot_live:1,bot_live_digest:"+streamDigest+",bot_entries:1 bot-stream until=bot_live:0,bot_active:0,bot_idle:true,bot_entries:2 wait=500 bot-stream-finished "+
  type("fixture-stream-stop")+"until=bot_active:1,bot_live:1,bot_live_digest:"+streamDigest+",bot_entries:3 wait=470 bot-stop tap=正在处理… until=bot_expanded:1 bot-stop-expanded tap=停止 wait=980 bot-stop-result until=bot_active:0,bot_idle:true,bot_live:0,bot_entries:3,bot_error:false bot-stopped");
 await streamResult(c);
}
async function streamResult(c){
 const entries=(await messages(c)).sort((a,b)=>a.seq-b.seq);
 assert.deepEqual(entries.map(e=>[e.kind,e.text]),[
  ["user","fixture-stream"],["show","正在整理结果。完成"],["user","fixture-stream-stop"]
 ]);
 const stopped=entries[2];
 assert.equal(stopped.state,"stopped");
 assert.equal(stopped.flow,entries[0].flow);
 const live=await c.api("bot/updates?after=0&stream=0");
 assert.equal(live.replies?.[stopped.flow],undefined);
 assert.equal(live.reads?.[stopped.flow],undefined);
}
async function unread(c){
 await botSeed(c);
 const unread=async()=> (await c.api("workspace/activity?tab=unread")).unread;
 const start=await unread();
 assert(start.length>0);
 const {focus}=await run(c,open+"native=activate wait=790 window=state wait=1190 bot-read scroll=23,721,518 wait=800 wait=780 window=state bot-read-all");
 assert.equal(focus.length,2);
 assert.equal(focus[0],focus[1],'Focus changed during the read test');
 const foreground=focus[0];
 if(process.env.ACTIVE_DESKTOP)assert(foreground,'Test requires an active desktop');
 const end=await unread();
 console.log("unread",start.length,end.length,foreground?"active":"inactive");
 if(foreground)assert.equal(end.length,0);
 else assert.deepEqual(end.sort(),start.sort());
}
async function exportRecords(c){
 const flow=(await c.api("bot/send",{id:require('node:crypto').randomUUID(),agent:'codex',space:'personal',text:"分别导出所有发行记录",zone:"Asia/Shanghai"})).flow;
 await c.until(async()=> (await messages(c)).find(e=>e.flow===flow&&e.kind==="file"&&e.data?.name?.includes("66")));
}
// The 68-entry fixture at 1440 x 868 lands 10.5 px into the first
// message in 68b9ac73 when the page is present before the final tick.
// Reaching the same row alone missed a 58 px jump on a slow fetch.
function checkLanding([entries, first, offset]) {
  assert.deepEqual([entries, first], [68, 0]);
  assert.ok(Math.abs(offset - 10.5) <= 2, 'partial wheel tick lost at page boundary: ' + offset);
}
async function paging(c){
 await exportRecords(c);
 const samples=await run(c,open+"wait=590 expect=bot_entries:60 bot-paging-start spot=bot-start scroll=52,513,356 move=5,3 wait=730 wait=520 expect=bot_before_middle:true bot-up spot=bot-up scroll=36,505,394 move=5,3 wait=610 expect=bot_at_start:true bot-older "+
   "until=bot_entries:68 wait=580 bot-archive spot=bot-archive scroll=23,527,481 move=5,3 wait=460 bot-oldest");
 checkLanding(samples['bot-up'].botWindow);
}
// Stop on the tick that starts loading. Measure before and after advancing
// one more tick so network timing cannot change which page receives it.
async function anchoring(c) {
  await exportRecords(c);
  const samples=await run(c, open +
    "wait=590 expect=bot_entries:60 scroll=50,513,356 move=5,3 wait=540 bot-near spot=bot-near " +
    "scroll=1,513,356 move=5,3 until=bot_entries:68 wait=680 bot-loaded spot=bot-loaded " +
    "scroll=1,513,356 move=5,3 wait=570 bot-next-tick spot=bot-next-tick " +
    "scroll=-1,513,356 move=5,3 wait=570 bot-reverse-tick spot=bot-reverse-tick");
  const loaded=samples['bot-loaded'].botWindow;
  const next=samples['bot-next-tick'].botWindow;
  const reverse=samples['bot-reverse-tick'].botWindow;
  checkLanding(next);
  assert.deepEqual(loaded.slice(0,2),[68,0]);
  assert.deepEqual(reverse.slice(0,2),[68,0]);
  assert.ok(Math.abs(loaded[2]-next[2]-86)<=2 && Math.abs(reverse[2]-loaded[2])<=2);
}
async function summarySeed(c,multiple=false){
 await botSeed(c,"waiting");
 if(multiple)await botSeed(c,"question");
 await exportRecords(c);
}
async function summary(c){
 await summarySeed(c);
 await run(c,open+"until=bot_active:1,bot_entries:60 wait=670 bot-summary-pulse click=1122,94 move=5,3 wait=430 until=bot_summary:1 bot-summary "+
   "click=635,143 move=5,3 wait=520 until=bot_summary:0,bot_expanded:1,bot_past:true wait=480 bot-summary-flash wait=1060 bot-summary-open "+
   "click=788,697 move=5,3 wait=520 until=bot_summary:1,bot_past:false wait=1150 bot-summary-return "+
   "click=625,144 wait=740 until=bot_summary:0,bot_expanded:1 click=885,698 wait=560 until=bot_following:true,bot_past:false,bot_summary:1");
}
async function multiple(c){
 await summarySeed(c,true);
 await run(c,open+"until=bot_active:2,bot_entries:60 click=1122,94 move=5,3 wait=480 until=bot_summary:2 bot-summary-many "+
  "click=637,143 move=5,3 wait=780 until=bot_summary:0,bot_pane:Jobs bot-summary-jobs key=escape wait=520 expect=bot_pane:Pulse");
}
async function version(c){
 await botSeed(c,"files");
 await run(c,open+type("更新登录说明。")+"until=bot_idle:true,bot_entries:10 wait=610 bot-latest-version "+
   "click=1116,409 until=bot_versions:2 wait=360 bot-versions click=1152,549 wait=540 bot-old-version "+
   "click=1159,442 wait=260 expect=bot_quote:true text=看一下引用的是哪一版？ key=enter wait=670 until=bot_quote:false,bot_idle:true wait=310 bot-quoted-version");
 await result(c,"这是第一版。");
 await result(c,"已更新重发间隔。");
}
async function zone(c){
 await botSeed(c,"plans");
 await run(c,openPlan+
  "tap=编辑任务 until=bot_edit:true,bot_next:true,bot_valid:true wait=240 "+
  (process.env.CALA_TEST_AX==='1' ? "native=ax:focus:时区 wait=340 key=space wait=350 key=escape wait=320 native=ax:focused:时区 key=space " : "tap=时区 ")+
  "wait=330 bot-zone key=end wait=210 bot-zone-end "+
  "text=New_York wait=300 bot-zone-search key=enter wait=590 bot-zone-chosen until=bot_valid:true tap=保存 wait=640 until=bot_detail:1,bot_writing:false");
 const saved=(await c.api("bot/schedules")).items[0];
 assert.equal(saved.zone,"America/New_York");
 assert(!saved.enabled);
}
const cases={lists,cancelQuestion,summary,markup,multiple,zone,version,stream,paging,anchoring,unread,client,navigate,reveal,moved,created,empty,work,respond,delivery,schedules,remove,memory};
if(require.main===module)(async()=>{
 for(const [name,test]of Object.entries(cases)){
  if(process.argv.length>2&&!process.argv.includes(name))continue;
  await withCore(test);
  console.log("PASS",name);
 }
})().catch(e=>{console.error(e);process.exitCode=1});
module.exports={pendingQuestion,answered,streamResult,botSeed,summarySeed,exportRecords,result,loginTopic};

