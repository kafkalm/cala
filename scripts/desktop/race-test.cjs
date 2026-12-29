// End-to-end competition UI. Records and mutations are scoped to withCore.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const assert=require('node:assert/strict');
async function round(c){
  const b=await c.api('workspace/spaces/personal/snapshot?cards=true');
  return b.topics.find(t=>t.title==='对比终端布局方案').races[0];
}
async function prompts(c,id){
  const events=(await c.api('events?task_id='+id+'&tail=true')).events;
  return events.map(e=>e.payload?.prompt).filter(Boolean);
}
async function recall(c) {
  const fs=require('node:fs'), path=require('node:path');
  const {roots:[left,right]}=await round(c);
  const file=path.join(c.dir,'review.txt'), other=path.join(c.root,'README.md');
  fs.writeFileSync(file,'review');
  const prefs=()=>JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
  await native(c,[
    'until=connected:true,done_cards:2','click=814,273','wait=460',
    'tap=B~·~Codex~·~fixture-worker~超高','until=comparison:true,entry:1,task_id:'+right+',staged:1,status:running',
    'click=1150,820','text=补充说明','key=enter','until=queue:1,draft:0,staged:0','probe=queued',
    'tap=撤回排队消息','until=queue:0,draft:4,staged:1',
    'tap=移除~review.txt','until=staged:0,draft:4','key=enter','until=queue:1,draft:0',
  ], step=>{
    if(step==='queued') assert.deepEqual(prefs().queue[0].uploads.map(f=>f.name),['review.txt']);
  }, {queue_default:true,draft_files:{[left]:[other],[right]:[file]}});
  const saved=prefs();
  assert.deepEqual(saved.draft_files[left],[other]);
  assert.deepEqual(saved.queue.map(m=>[m.task,m.text,m.uploads||[]]),[[right,'补充说明',[]]]);
  assert.equal(saved.draft_uploads?.[right],undefined);
}
async function routing(c) {
  const r=await round(c);
  const moveLane=process.env.CALA_TEST_SCROLLBARS==='Always'
    ? 'expect=working_scrolled:false drag=1021,327,1021,560 wait=410 expect=working_scrolled:true '+
      'drag=1021,560,1021,327 wait=410 expect=working_scrolled:false '
    : '';
  await native(c,('wait=640 wait=2110 click=814,273 move=5,3 wait=620 race-open '+moveLane+
    'click=789,502 wait=640 wait=550 race-compare expect=comparison:true,entry:2,columns:2,pinned:0 click=408,378 wait=440 race-running expect=entry:1 click=1383,95 wait=370 until=config_loaded:true wait=360 race-chat expect=comparison:false,columns:1 click=1320,135 wait=440 expect=comparison:true click=399,432 wait=450 expect=entry:2 click=701,818 wait=450 text=左侧草稿 wait=360 expect=entry:0,draft:4 click=1150,820 wait=500 text=右栏测试 wait=360 expect=entry:2,draft:4 race-drafts key=enter wait=800 wait=830 race-sent expect=entry:2,turns:2,draft:0,error:false click=713,821 wait=450 expect=entry:0,draft:4,turns:1').split(' '));
  const histories=await Promise.all(r.roots.map(id=>prompts(c,id)));
  assert.deepEqual(histories.map(h=>h.filter(p=>p==='右栏测试'||p==='左侧草稿')),[[],[],['右栏测试'],[],[]]);
  console.log('Core received one message in C only');
}
async function adopt(c) {
  const r=await round(c);
  await native(c,`wait=640 wait=2110 click=814,273 wait=620 click=981,397 wait=880 wait=730 race-stop-one click=589,657 wait=850 wait=800 race-stop-two click=589,486 wait=750 until=session:false,done_cards:3 move=5,3 wait=680 expect=done_cards:3 race-winner click=1132,272 move=5,3 wait=690 race-history click=1132,273 wait=520 click=1178,314 wait=750 expect=session:true,task_id:${r.roots[2]} race-adopted`.split(' '));
  const tasks=await Promise.all(r.roots.map(id=>c.api('tasks/'+id)));
  assert.equal((await round(c)).decision,r.roots[2]);
  assert((await prompts(c,r.roots[2])).some(p=>p.startsWith('采用这个方案')));
  assert.deepEqual(tasks.map(t=>t.status),['completed','interrupted','completed','completed','interrupted']);
}
// Delay adoption *before* forwarding to Core. A board refresh must
// not see the new decision until the user has seen the pending state.
async function pending(c){
  const http=require('node:http');
  const {once}=require('node:events');
  const gate=Promise.withResolvers();
  const r=await round(c);
  let attempts=0;
  const server=http.createServer((req,res)=>{
    const send=()=>{
      const forward=http.request(new URL(req.url,c.env.CALA_URL),{method:req.method,headers:req.headers},response=>{
        res.writeHead(response.statusCode,response.headers);
        response.pipe(res);
      });
      forward.on('error',()=>res.destroy());
      req.pipe(forward);
    };
    if(req.method==='POST'&&req.url.split('?')[0].endsWith('/adopt')){
      attempts++;
      gate.promise.then(send);
    }else send();
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  const context={...c,env:{...c.env,CALA_URL:'http://127.0.0.1:'+server.address().port}};
  const release=async()=>{
    await c.until(()=>attempts>0);
    assert.equal((await round(c)).decision,null);
    gate.resolve();
  };
  try{
    if(process.argv[2]==='electron'){
      await require('./electron.cjs').electron(context,async({page,open,one,shot})=>{
        await open();
        await one('.race-bar').click();
        const stop=page.locator('.race-panel .race-stop:enabled');
        await stop.first().click();
        await page.waitForTimeout(1500);
        await stop.first().click();
        const button=page.locator('.race-panel .execution-task').nth(2).locator('.race-choose');
        await button.click();
        await c.until(async()=>await button.getAttribute('aria-busy')==='true');
        await shot('race-adopting');
        await release();
        await one('[data-stage=SHIPPED] .race-result').waitFor();
      });
    }else{
      await native(context,[
        'wait=580 wait=2100 click=814,273 wait=620 click=981,397 wait=990 wait=670',
        'click=589,657 wait=990 wait=690 click=589,486 wait=330 button=正在采用~C',
        'move=4,3 wait=300 race-adopting click=589,486 wait=220 expect=busy:true,session:false probe=forward',
        'until=done_cards:3,busy:false expect=error:false,session:false'
      ].join(' ').split(' '),release);
    }
    assert.equal(attempts,1);
    assert.equal((await round(c)).decision,r.roots[2]);
  }finally{
    server.close();
    server.closeAllConnections();
  }
}
async function checks(c){
  const snapshot=()=>c.api('workspace/spaces/personal/snapshot?cards=true');
  const {id:project_id}=(await snapshot()).projects.find(p=>p.name==='Checkout');
  const prompt='为订单列表增加 CSV 导出，保留筛选条件。';
  const agent={agent:'codex'};
  const discuss=history=>c.api('race-criteria',{project_id,prompt,agent,history,branches:[],
    request_id:require('node:crypto').randomUUID(),feedback:history.length?'导出所有分页':''});
  const first=await discuss([]);
  const {base,criteria}=await discuss([{user:'',message:first.message,criteria:first.criteria}]);
  const contestants=['fixture-lead','fixture-worker'].map(model=>({agent:{...agent,model}}));
  const {topic}=await c.api('topics/start',{project_id,title:'订单导出',prompt,agent:'codex',
    race:{kind:'individual',contestants,acceptance:{agent,base,criteria}}});
  const current=async()=>(await snapshot()).topics.find(t=>t.id===topic.id).races[0];
  const race=await c.until(async()=>{
    const r=await current();
    const [a,b]=r.roots.map(id=>r.acceptance.checks[id]);
    return a?.state==='passed'&&b?.state==='failed'&&r;
  });
  const id=race.roots[1];
  const report=await c.api('races/'+race.id+'/checks/'+id);
  assert.deepEqual(report.results.map(r=>r.state),['failed','passed']);
  const feedback=report.criteria[0].description+'\n'+report.results[0].evidence;
  await native(c,[
    'until=connected:true','button=验收~·~通过~1/2','tap=验收~·~通过~1/2',
    'until=race_sheet:true','race-checks-pending','tap=B~·~Codex~·~fixture-worker~超高',
    'until=race_sheet:false,task_id:'+id,'tap=验收~1/2~·~未通过','button=发回~B','race-checks-evidence',
    'tap=发回~B','until=draft:'+Array.from(feedback).length,'race-checks-feedback',
    'key=cmd-a','key=backspace','until=draft:0','tap=采用~B~并继续',
    'button=确认切换~·~B','race-checks-warning','probe=unconfirmed',
    'tap=确认切换~·~B','until=busy:false,error:false','race-checks-adopted',
  ],async()=>assert.equal((await current()).decision,null),{project:project_id});
  await c.until(async()=>(await current()).decision===id);
  const sent=await prompts(c,id);
  assert.equal(sent.filter(text=>text.startsWith('采用这个方案')).length,1);
  assert(!sent.includes(feedback));
}
async function seedTwenty(c){
  const {execFileSync}=require('node:child_process');
  const path=require('node:path');
  const fs=require('node:fs');
  const workdir=path.join(c.dir,'Grid');
  fs.mkdirSync(workdir);
  const git=(...args)=>execFileSync('git',args,{cwd:workdir});
  git('init','-qb','main');
  git('config','user.email','demo@example.com');
  git('config','user.name','Cala');
  git('config','commit.gpgsign','false');
  git('commit','--allow-empty','-qm','chore(grid): initialize');
  const {id:project_id}=await c.api('projects',{name:'Grid',icon:'🛠️',workdir,space_id:'personal'});
  const contestants=['ask_for_approval','approve_for_me'].flatMap(permission_mode=>
    ['low','medium','high','xhigh',null].flatMap(reasoning_effort=>
      ['fixture-lead','fixture-worker'].map(model=>({agent:{agent:'codex',model:'fixture-lead',permission_mode,reasoning_effort},worker:{agent:'codex',model}}))));
  await c.api('topics/start',{title:'对比 20 个模型组合',prompt:'设置页的模型连接怎么分组？先给我看设计稿。',project_id,agent:'codex',race:{kind:'team',contestants}});
  const b=await c.until(async()=>{
    const b=await c.api('workspace/spaces/personal/snapshot?cards=true');
    return b.tasks?.filter(t=>t.status==='completed').length===20&&b;
  });
  assert.equal(b.topics[0].races[0].roots.length,20);
  return b;
}
async function addProject(c){
  const workdir=require('node:path').join(c.dir,'Elsewhere');
  require('node:fs').mkdirSync(workdir);
  await c.api('projects',{workdir,name:'Elsewhere',space_id:'personal'});
}
module.exports={seedTwenty,addProject};
async function twenty(c){
  const {projects}=await seedTwenty(c);
  // Same single delta as Electron in references.cjs. Subsequent wheel
  // steps exercise scroll chaining to the board column at the boundary.
  await native(c,('wait=540 wait=1750 move=450,316 wait=330 race-many click=410,269 move=5,3 wait=920 race-roster scroll=-1,399,526,2900 wait=500 move=5,3 wait=780 race-last expect=needs_scrolled:false scroll=-43,399,526 wait=500 move=5,3 wait=540 race-chained expect=needs_scrolled:true,projects:'+projects.length+' probe=refresh until=projects:'+(projects.length+1)+' wait=350 expect=needs_scrolled:true click=401,701 move=5,3 wait=820 wait=440 race-twenty expect=comparison:true,entry:19,pinned:0,columns:2,entry_visible:true click=340,234 wait=320 text=fixture-worker wait=560 expect=race_search:true race-filter click=471,234 wait=370 expect=race_search:false click=934,188 wait=550 expect=pinned:null,columns:2').split(' '),()=>addProject(c));
}
function checkRoster(c, action) {
  require('node:child_process').execFileSync('python3',
    [require('node:path').join(__dirname, 'race-check.py'), c.out, action],
    {stdio:'inherit'});
}
async function reverse(c){
  await seedTwenty(c);
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const last=board.topics[0].races[0].roots[19];
  await native(c,[
    'wait=640','wait=1730','move=450,316','wait=340',
    'click=410,269','wait=84','race-mid-open','click=410,269','wait=490','race-reversed',
    'click=410,269','wait=95','click=410,269','wait=74','click=410,269','move=5,3','wait=640','race-reopened',
    'click=410,269','wait=95','race-mid-closed','wait=520','move=586,449','wait=360','race-hover-last',
    'reduce-motion=true','click=410,269','wait=39','race-reduced-open',
    'click=410,269','wait=39','race-reduced-closed',
    'click=586,449','until=comparison:true,entry:19,pinned:0,columns:2','expect=task_id:'+last,'wait=300','race-direct'
  ]);
  checkRoster(c, 'reverse');
}
async function sheet(c){
  await seedTwenty(c);
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const roots=board.topics[0].races[0].roots;
  // Keep drawing the fade on an occluded Mac where the display link stops.
  const settle=['wait=65','wait=115','wait=180','wait=165','wait=125','wait=160','wait=140'];
  await native(c,[
    'wait=640','wait=1710','click=586,449','move=5,3','until=comparison:true,entry:19','wait=670',
    'click=1383,95','move=5,3','until=comparison:false','wait=620','race-tabs-end',
    'click=1268,134','move=5,3','until=race_sheet:true',...settle,'race-sheet',
    'key=escape','until=race_sheet:false','wait=290','key=shift-tab','wait=240',
    'key=right','wait=210','expect=entry:19,task_id:'+roots[19],'key=enter',
    'until=entry:0','expect=task_id:'+roots[0],'wait=620','race-tabs-start',
    'key=end','wait=210','key=space','until=entry:19','expect=task_id:'+roots[19],'wait=610',
    'click=1268,134','move=5,3','until=race_sheet:true','wait=350','text=fixture-worker',
    'until=race_search:true',...settle,'race-sheet-query',
    'scroll=48,685,357','wait=470','click=682,325','move=5,3',
    'until=race_sheet:false,entry:1','expect=task_id:'+roots[1],'wait=770','race-tabs-second',
  ]);
}
async function keyboard(c){
  await seedTwenty(c);
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const second=board.topics[0].races[0].roots[1];
  await native(c,[
    'wait=630','wait=1850','click=410,269','move=5,3','wait=550','key=space','wait=470',
    'key=tab','wait=330','key=tab','wait=380','race-focus-second',
    'key=enter','until=comparison:true,entry:1','expect=task_id:'+second,'wait=790',
    'click=340,234','move=5,3','wait=240','key=tab','wait=220','key=right','wait=220','expect=race_filter:0',
    'key=enter','wait=390','expect=race_filter:1','race-needs',
    'key=end','wait=170','key=space','wait=390','expect=race_filter:2','race-done',
    'key=right','wait=180','key=enter','wait=190','expect=race_filter:0',
    'click=340,234','wait=290','text=fixture-worker','wait=310','expect=race_search:true','key=escape','until=session:false',
  ]);
  checkRoster(c, 'keyboard');
}
if (require.main===module) (async()=>{
  if(process.argv[2]==='electron')return withCore(pending);
  const tests={routing,adopt,pending,recall};
  if(process.platform==='darwin')tests.checks=checks;
  for(const [key,fn] of Object.entries({...tests,twenty,reverse,keyboard,sheet})){
    if(process.argv.length>2&&!process.argv.includes(key))continue;
    if(['twenty','reverse','keyboard','sheet'].includes(key))process.env.EMPTY='1';
    await withCore(fn);
    console.log('PASS',key);
  }
})().catch(e=>{console.error(e);process.exitCode=1})
