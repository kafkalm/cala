// Only writes to the ephemeral fixture workspace.
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const board=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
const entry='wait=720 wait=1880 click=612,204 wait=340 click=461,280 move=5,3 wait=785';
const shortTitle='验证局域网设备配对';
const arrow='click=305,233';
const longTitle='验证局域网设备配对后连续重连，处理 Checkout/支付与离线设备的重复回调';
async function extendTitle(c,extend=true){
  const previous=extend?shortTitle:longTitle;
  const topic=(await board(c)).topics.find(t=>t.title===previous);
  await c.api('topics/'+topic.id,{previous,title:extend?longTitle:shortTitle,project_id:topic.project_id},'PATCH');
}
async function slide(c){
  const state=await native(c,[
    'wait=720 wait=1880 click=65,354 wait=450 reduce-motion=false',
    'click=1150,302 wait=0 wait=43 spot=opening wait=460 spot=open',
    'tap=展开会话 wait=0 wait=64 spot=growing wait=340 spot=wide',
    'tap=收回会话 wait=0 wait=40 spot=shrinking tap=展开会话 wait=0 wait=64 spot=back wait=310 spot=wideAgain',
    'expect=tools:true,rail_width:240 key=cmd-shift-b wait=0 wait=62 spot=toolsOut wait=320 expect=tools:false key=cmd-shift-b wait=340 expect=tools:true',
    'tap=收起~Topic~侧栏 wait=0 wait=22 spot=railOut wait=250 expect=rail_width:0',
    'tap=展开~Topic~侧栏 wait=0 wait=22 spot=railIn wait=250 expect=rail_width:240',
    'tap=返回看板 wait=0 key=cmd-shift-b wait=68 spot=fullExit wait=280 expect=session:false,rail_width:0,global_tools:false,explorer_preferred:true',
    'click=1150,302 wait=390 tap=展开会话 wait=0 key=escape wait=0 spot=abortExpand wait=270 expect=session:false',
    'click=1150,302 wait=390 tap=展开会话 wait=360 tap=收回会话 wait=0 key=escape wait=0 spot=abortShrink wait=270 expect=session:false',
    'click=1150,302 wait=390 tap=展开会话 wait=360 tap=收回会话 wait=360 spot=small',
    'click=995,86 wait=0 wait=85 spot=leaving wait=270 expect=session:false',
    'click=1150,302 wait=0 wait=28 spot=partial key=cmd-w wait=0 wait=78 spot=reverse',
    // A second open before the close timer fires must not lose the new chat.
    'click=781,238 wait=0 wait=530 expect=session:true spot=reopened',
    'click=995,86 wait=260 expect=session:false reduce-motion=true click=1150,302 wait=0 spot=immediate',
    'tap=展开会话 wait=0 spot=instantWide tap=收回会话 wait=0 spot=instantSmall',
    'click=995,86 wait=0 expect=session:false'
  ].join(' ').split(' '));
  const x=Object.fromEntries(Object.entries(state).filter(([,s])=>s.sessionLeft!=null).map(([k,s])=>[k,s.sessionLeft]));
  console.log('Session viewport left',JSON.stringify(x));
  const clip = name => state[name].clip;
  console.log('Session clip',JSON.stringify(Object.fromEntries(Object.keys(state).filter(k=>clip(k)!=null).map(k=>[k,clip(k)]))));
  assert.equal(x.wide, 260 + 240); // project sidebar and Topic rail
  const fullWidth=1431-x.wide+240; // The clip includes the rail.
  assert(clip('growing')>461 && clip('growing')<fullWidth);
  assert(clip('shrinking')>461 && clip('shrinking')<fullWidth);
  assert(clip('back')>clip('shrinking') && clip('back')<fullWidth);
  for(const name of ['railOut','railIn']){
    assert(x[name]>260 && x[name]<x.wide);
    assert(Math.abs(x[name]-state[name].railLeft-(x.wide-state.wide.railLeft))<=0.5);
    assert.equal(clip(name),null);
  }
  for(const name of ['abortExpand','abortShrink']){
    assert(clip(name)>461 && clip(name)<fullWidth);
  }
  const railTravel=state.fullExit.railLeft-state.wideAgain.railLeft;
  assert(railTravel>0 && railTravel<fullWidth);
  assert(Math.abs(railTravel-(x.fullExit-x.wideAgain))<=0.5);
  assert.equal(x.growing,x.wide);
  assert.equal(x.shrinking,x.open);
  assert.equal(x.wideAgain,x.wide);
  assert.equal(x.small,x.open);
  assert(Math.abs(clip('toolsOut') - fullWidth) <= 0.5); // Retina pixel rounding
  assert.equal(clip('instantWide'),null);
  assert.equal(x.instantWide,x.wide);
  assert.equal(x.instantSmall,x.open);
  assert(x.open>900 && x.open<1040);
  assert(x.opening>x.open && x.opening<1432);
  assert(x.leaving>x.open && x.leaving<1432);
  assert(x.partial>x.open && x.reverse>x.partial);
  assert.equal(x.reopened,x.open);
  assert.equal(x.immediate,x.open);
  console.log('PASS session open, close, reversal, interrupted close and reduced motion');
}
async function disclosure(c){
  // Sample animation from the immediate chevron, independent of title click arbitration.
  const samples=await native(c,('wait=600 wait=1810 spot=expanded reduce-motion=false '+
    `${arrow} wait=0 wait=48 spot=closing ${arrow} wait=0 wait=402 spot=restored `+
    `${arrow} wait=0 wait=420 spot=folded ${arrow} wait=0 wait=53 spot=opening wait=454 spot=reopened `+
    `reduce-motion=true ${arrow} wait=0 wait=25 spot=instantFold ${arrow} wait=0 wait=25 spot=instantExpand`).split(' '));
  const h=Object.fromEntries(Object.entries(samples).filter(([,v])=>v.boardFirst!=null).map(([k,v])=>[k,v.boardFirst]));
  console.log('Topic disclosure heights',h);
  assert(h.expanded>h.closing && h.closing>h.folded);
  assert(h.folded<h.opening && h.opening<h.expanded);
  assert.equal(h.restored,h.expanded);
  assert.equal(h.reopened,h.expanded);
  assert.equal(h.instantFold,h.folded);
  assert.equal(h.instantExpand,h.expanded);
  console.log('PASS Topic collapse, reverse in flight and reduced motion');
}
async function heading(c){
  const snapshot=await board(c);
  const topic=snapshot.topics.find(t=>t.title===shortTitle);
  const task=snapshot.tasks.find(t=>t.topic_id===topic.id);
  const title='420,232';
  const onBoard=folded=>`expect=session:false,folded:${folded},error:false`;
  // capture's double= dispatches only the second down/up pair (click_count=2).
  const fullscreen=(folded,late=false)=>[
    `click=${title}`,late?'idle=340':'idle=75',onBoard(late?1-folded:folded),
    `double=${title}`,`until=session:true,session_full:true,task_id:${task.id}`,
    'wait=410',`expect=session_full:true,folded:${folded},error:false`,
    'tap=返回看板','until=session:false','wait=420',onBoard(folded),'selected=',
  ];
  const steps=[
    'wait=640','wait=1860',onBoard(0),
    'drag=321,233,456,233','wait=380',`selected=${shortTitle}`,onBoard(0),'heading-mark',
    'right=410,233','wait=430','expect=copy_menu:text,card_menu:false',
    'key=escape','wait=350',onBoard(0),
    ...fullscreen(0),
    // Bound the 280 ms timer without forcing extra renders between observations.
    `click=${title}`,'idle=200',onBoard(0),'idle=160',onBoard(1),'move=5,3','wait=360','heading-fold',
    ...fullscreen(1),
    // macOS may still report a double click after the single-click timer fired.
    ...fullscreen(1,true),
    arrow,'wait=35',onBoard(0),'wait=360',onBoard(0),
    `native=ax:focus:Topic~·~${shortTitle}`,'key=enter','wait=35',onBoard(1),'wait=360',onBoard(1),
    'key=space','wait=35',onBoard(0),'wait=360',onBoard(0),
    'click=494,204','wait=360',onBoard(1),arrow,'wait=360',onBoard(0),
    'click=330,204','move=5,3','wait=440',onBoard(1),
    'right=334,226','until=card_menu:true','wait=280','key=end','key=up','key=enter','until=form:true','wait=340',
    'click=712,425','key=cmd-a','text='+longTitle,'key=enter','until=form:false,error:false',
    'button=Topic~·~'+longTitle.replaceAll(' ','~'),'move=5,3','wait=520','heading-long',
    'drag=321,233,386,233','move=5,3','wait=380','selected=验证局域',onBoard(1),'heading-partial',
    `click=${title}`,'idle=200',onBoard(1),'idle=160',onBoard(0),'move=5,3','wait=380',onBoard(0),
  ];
  await native(c,steps);
  assert.equal((await board(c)).topics.find(t=>t.id===topic.id).title,longTitle);
  console.log('PASS Topic selection and copy menu, delayed title toggle, fullscreen round trips, immediate arrow and keyboard');
}
async function counts(c){
  const {parent}=await require('./related-test.cjs').branch(c);
  await c.api('bot/schedules',{task:parent.id,name:'每日退款核对',prompt:'核对退款',rule:{every:60}});
  if(!process.env.NATIVE_ONLY)await require('./electron.cjs').electron(c,async({page,open,shot,resize})=>{
    await open();
    const name=page.locator('.execution-topic-name').filter({hasText:'核对退款金额'});
    await name.locator('.topic-clock').waitFor();
    assert.equal(await name.locator('.card-task-progress').textContent(),'2/2');
    await shot('heading-counts');
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await name.locator('.topic-clock').waitFor();
    await shot('heading-project');
    await resize(1100,840);
    await shot('heading-compact');
  });
  if(process.env.REFERENCE_ONLY)return;
  await native(c,[
    'until=connected:true','wait=1850','move=5,3','heading-counts',
    'tap=Checkout','until=scoped:true','move=5,3','wait=600','heading-project',
    'resize=1100,840','wait=760','heading-compact',
    'tap=定时任务|right','until=schedule_open:true,schedule_scope:'+parent.topic_id+',schedule_count:1,folded:0',
    'tap=每日退款核对','tap=编辑任务','until=bot_edit:true','wait=360',
    'marked=zhong','expect-mark=5','key=escape','wait=120','expect-mark=0','expect=bot_edit:true,schedule_open:true',
    'key=escape','until=bot_edit:false,schedule_open:true','key=escape','wait=220','expect=schedule_open:true',
    'key=escape','until=schedule_open:false','expect=folded:0,session:false,error:false',
  ]);
  console.log('PASS Topic schedule, completion count and IME Escape in a compact lane');
}
async function menu(c){
  await native(c,("wait=800 wait=1700 click=612,204 move=5,3 wait=460 expect=card_menu:true card-menu key=end key=up key=enter move=5,3 until=form:true wait=450 card-rename key=escape wait=400 right=403,228 wait=480 move=5,3 wait=200 card-context key=escape wait=400 click=1382,203 wait=510 move=5,3 wait=200 card-done-menu key=end key=enter move=5,3 until=receipts:1 wait=360 card-undo"+
    " right_button=Topic~·~核对退款金额 until=card_menu:true wait=300 key=end key=enter until=receipts:2,error:false wait=360 probe=two"+
    " tap=撤销~·~恢复工具标签页 until=receipts:1,error:false wait=360 card-undo-last probe=one"+
    " tap=撤销~·~核对退款金额 until=receipts:0,error:false probe=none").split(' '), async stage=>{
    const visible=(await board(c)).topics.filter(t=>t.status!=='archived').length;
    assert.equal(visible,({two:4,one:5,none:6})[stage]);
  });
  console.log('Archived two adjacent cards and restored both independently.');
}
async function background(c){
  const topic=(await board(c)).topics.find(t=>t.title.startsWith('排查重复'));
  const original=topic.title,changed='同步到账单核对';
  const steps='wait=600 wait=1600 click=61,355 wait=400 click=1150,302 wait=780 move=5,3 expect=session:true window=state board-behind probe=rename button=Topic~·~同步到账单核对 wait=310 board-updated probe=restore button=Topic~·~排查重复的支付回调 wait=350 expect=session:true,error:false board-restored click=996,86 wait=520 expect=session:false';
  await native(c,steps.split(' '),async phase=>{
    const [previous,title]=phase==='rename'?[original,changed]:[changed,original];
    await c.api('topics/'+topic.id,{previous,title,project_id:topic.project_id},'PATCH');
    assert.equal((await board(c)).topics.find(t=>t.id===topic.id).title,title);
  });
  // Compare the title itself, ignoring activity timers and status badges.
  require('node:child_process').execFileSync('python3',['-c',`
from PIL import Image, ImageChops
from pathlib import Path
import sys
def area(name):
    path=Path(sys.argv[1])/('native-board-'+name+'.png')
    with Image.open(path) as src:
        s=src.width/1440
        return src.crop(tuple(round(v*s) for v in (690,191,940,217))).convert('RGB')
a,b,c=map(area,['behind','updated','restored'])
assert ImageChops.difference(a,b).getbbox(), 'The board did not update behind the session'
assert not ImageChops.difference(a,c).getbbox(), 'The board did not restore its original title'
`,c.out]);
  console.log('Core rename and restore reached the visible board while the chat stayed open.');
}
async function rename(c){
  const id=(await board(c)).topics.find(t=>t.title.includes('局域网')).id;
  await native(c,"wait=740 wait=1980 right=334,226 wait=330 key=end key=up key=enter wait=735 expect=form:true click=712,425 key=cmd-a text=中文标题🍏 key=enter wait=1060 expect=form:false,error:false".split(" "));
  assert.equal((await board(c)).topics.find(t=>t.id===id).title,'中文标题🍏');
  console.log('Right click, keyboard selection, and UTF-8 title persisted.');
}
async function sources(c){
  const t=(await board(c)).topics.find(t=>t.title.includes('局域网'));
  const get=()=>c.api('workspace/topics/'+t.id+'/sources?offset=0');
  await native(c,"wait=720 wait=1880 click=612,204 wait=300 click=461,280 move=5,3 wait=690 expect=links_open:true,source_count:0,source_error:false card-sources click=810,394 move=5,3 wait=465 expect=adding_source:true source-form text=https://github.com/example/cala/issues/257 key=enter wait=920 expect=source_count:1,adding_source:false source-one click=813,363 wait=335 text=https://example.invalid/documents/report key=enter move=5,3 wait=940 expect=source_count:2,adding_source:false source-two key=escape wait=720 source-board click=424,317 move=5,3 wait=770 expect=session:true source-session click=1386,173 move=5,3 wait=870 expect=links_open:true,source_count:2 source-popover click=1388,405 wait=940 expect=source_count:1,source_error:false key=escape wait=580 source-removed".split(' '));
  const data=await get();
  assert.equal(data.target_count,1);
  assert.equal(data.items[0].label,'cala #257');
  assert.equal((await board(c)).topics.find(row=>row.id===t.id).source_summary.target_count,1);
  console.log('Added two independent sources, removed one through the session, verified the board summary.');
}
async function paging(c){
  const t=(await board(c)).topics.find(t=>t.title.includes('局域网'));
  for(let i=0;i<25;i++)await c.api('topics/'+t.id+'/sources',{url:'https://example.invalid/report/'+i});
  await native(c,(entry+' expect=source_count:20,source_more:true source-page scroll=-28,738,552 wait=890 expect=source_count:25,source_more:false source-more').split(' '));
  console.log('All 25 links loaded in two pages.');
}
async function cardScroll(c){
  const workdir=require('node:path').join(c.dir,'Checkout');
  require('node:fs').mkdirSync(workdir);
  const {id:project_id}=await c.api('projects',{workdir,name:'Checkout',space_id:'personal'});
  // Both the session list and the lane must overflow to see a duplicated wheel step.
  for(const [title,count] of [['排查支付回调',15],['核对退款金额',5]]){
    const {id:topic_id}=await c.api('topics',{project_id,title});
    for(let i=1;i<=count;i++){
      await c.api('tasks',{topic_id,title:'验收会话 '+i,prompt:title+' '+i,agent:'codex'});
    }
  }
  await native(c,[
    'until=connected:true,working_cards:2','expect=working_scrolled:false,stack_offset:0',
    'scroll=-1,832,406,86','expect=stack_offset:1,working_scrolled:false',
    'scroll=-12,832,406','expect=working_scrolled:false',
    'scroll=14,832,406','expect=stack_offset:0,working_scrolled:false',
    // Scroll down over the header and back up over the second list, which fits.
    'scroll=-1,832,211','expect=working_scrolled:true,stack_offset:0',
    'scroll=1,832,738','expect=working_scrolled:false,stack_offset:0',
  ]);
}
async function directorySeed(ctx,n=119){
 const t=(await ctx.api('snapshot')).topics.find(t=>t.title.startsWith("排查重复"));
 const tasks=[];
 for(let i=1;i<=n;i++){
    const title="验收会话 "+String(i).padStart(3,"0");
    tasks.push(await ctx.api("tasks",{topic_id:t.id,title,prompt:"检查支付回调 "+i,agent:"codex",model:i%2===0?"fixture-lead":"fixture-worker"}));
 }
 // Keep one completed session outside the search term so both the result
 // and the zero-count state exercise the same live directory.
 const first='tasks/'+tasks[0].id;
 await ctx.api(first+'/run',{});
 await ctx.until(async()=>(await ctx.api(first)).status==='completed');
 return tasks;
}
async function directory(c){
  const tasks=await directorySeed(c);
  const zh=require('../../desktop/src/i18n/locales/zh-CN.json');
  const choose=(key,index,count)=>['tap='+zh[key]+'|right','move=5,3',
    'until=directory_rows:'+count+',directory_filter:'+index,'wait=360'];
  const project=['until=connected:true','wait=1860','tap=Checkout','until=scoped:true','move=5,3','wait=660'];
  const open=['tap='+zh.allSessions+'~120','move=5,3','until=directory:true,directory_rows:120','wait=460'];
  const last=tasks.at(-1);
  await native(c,[
    ...project,'directory-board',
    'scroll=-32,832,406','wait=760','directory-scroll','scroll=42,832,406','until=stack_offset:0',
    'wait=250',...open,'directory',
    ...choose('boardDone',3,1),'directory-done',...choose('all',0,120),
    'text=验收会话 11','wait=486','expect=directory_rows:10','directory-match',
    'key=down','wait=350','expect=directory_selected:1','directory-next',
    ...choose('sessionsAttention',1,0),'directory-empty',...choose('boardDone',3,0),'directory-done-empty',
    ...choose('boardWorking',2,10),'directory-working','key=up','wait=580','expect=directory_selected:9',
    'key=enter','wait=1100','expect=directory:false,session:true,status:queued,task_id:'+last.id,'directory-result',
    'click=1018,260','wait=660','expect=error:false',
  ]);
  // Confirm the Core result independently, then find it again after restart.
  await c.until(async()=>(await c.api('tasks/'+last.id)).status==='completed');
  await native(c,[...project,...open,...choose('boardDone',3,2),'text='+last.title,
    'until=directory_rows:1','key=enter','until=status:completed,error:false,task_id:'+last.id,
    'wait=880','directory-started'],null,null);
  const records=(await board(c)).tasks.filter(t=>tasks.some(q=>q.id===t.id));
  assert.equal(records.filter(t=>t.status==='queued').length,117);
  assert.deepEqual(records.filter(t=>t.status==='completed').map(t=>t.id).sort(),[tasks[0].id,tasks.at(-1).id].sort());
  console.log('Only the requested last session 119 ran after scrolling, filtering and keyboard wrap.');
}
async function changes(c){
  await native(c,"wait=740 wait=1880 click=1377,525 move=5,3 wait=485 expect=git_menu:true git-task key=escape wait=360 right=1180,532 move=5,3 wait=485 expect=git_menu:true git-context key=escape wait=360 click=1369,297 move=5,3 wait=485 expect=git_menu:true git-team key=escape wait=360 click=1096,264 move=5,3 wait=485 expect=git_menu:true git-clean key=escape wait=360 right=430,277 move=5,3 wait=485 expect=git_menu:true git-blocked key=escape wait=360 click=1101,481 move=5,3 wait=485 expect=git_menu:true git-whole click=1140,551 move=5,3 wait=740 expect=changes:true,changed_files:1,change_rows:1 git-change click=420,230 move=5,3 wait=730 git-file expect=patch_lines:8 click=422,280 wait=380 expect=patch_folded:true move=5,3 git-patch key=escape wait=390 click=612,204 wait=400 click=472,246 move=5,3 wait=770 expect=changes:true,changed_files:0 git-empty".split(' '));
  console.log("Shared vs individual menus, denied commands, actual Git additions, hunk disclosure and empty changes verified.");
}
async function drag(c){
  const item=async()=> (await board(c)).tasks.find(t=>t.title==='核对退款金额');
  const t=await item();
  assert.ok(t.completed_event);
  await native(c,("wait=720 wait=1890 window=state reduce-motion=false git-drag-start drag_button=核对退款金额~·~已完成:411,713 "+
    "button=核对退款金额~·~稍后回复 wait=95 count-rise wait=1170 git-drag probe=needs "+
    "reduce-motion=true drag_button=核对退款金额~·~稍后回复:1210,720 button=核对退款金额~·~已完成 wait=95 count-reduced wait=1120 git-back probe=done").split(' '),async stage=>{
      const task=await item();
      assert.equal(task.attention.kind,'reply');
      assert.equal(!!task.attention.dismissed,stage==='done');
      assert.equal((await board(c)).topics.find(x=>x.id===task.topic_id).status,stage==='done'?'done':'needs_you');
  });
  console.log('Dragged the completed session to Needs You and back. Both updates accepted by the Core.');
}
async function command(c){
  const task=(await board(c)).tasks.find(t=>t.title==='核对退款金额');
  const events=async()=>JSON.stringify((await c.api("events?task_id="+task.id+"&after=0")).events);
  const scope='请只处理本次会话的改动';
  assert.ok(!(await events()).includes(scope));
  await native(c,"wait=735 wait=1900 click=1377,523 wait=580 expect=git_menu:true click=1247,677 wait=1800 expect=error:false,git_menu:false".split(" "));
  assert.ok((await events()).includes(scope));
  console.log('Passed the session-scoped Git prompt to the isolated fixture only.');
}
const sessionTitle='核对已退款订单在跨月结算后重新支付时的账单明细';
async function titleSeed(c){
  const b=await board(c);
  const project_id=b.projects.find(p=>p.name==='Checkout').id;
  await c.api('topics/start',{project_id,title:sessionTitle,prompt:sessionTitle,agent:'codex'});
  return c.until(async()=>(await board(c)).tasks.find(t=>t.title===sessionTitle&&t.status==='completed'));
}
async function titleTip(c){
  const t=await titleSeed(c);
  await native(c,[
    'wait=720','wait=1650','tap='+sessionTitle+'~·~已完成','until=session:true,task_id:'+t.id,
    'move=5,3','wait=790','title-clipped','move=1092,127','wait=930','title-tip',
    'move=5,3','wait=460','click=1403,87','wait=710','move=814,86','wait=890','title-full',
    'expect=session:true,task_id:'+t.id+',session_full:true',
  ]);
}
module.exports={directorySeed,extendTitle,longTitle,titleSeed,sessionTitle};
if(require.main===module)(async()=>{
 for(const [name,test] of Object.entries({heading,counts,titleTip,disclosure,slide,menu,rename,background,sources,paging,changes,drag,command,directory,cardScroll})){
   if(process.argv.length>2&&!process.argv.includes(name))continue;
   if(name==='cardScroll')process.env.EMPTY='1';
   await withCore(test);
 }
})().catch(e=>{console.error(e);process.exitCode=1});
