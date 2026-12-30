// The Xcode iOS bundle pairs to an isolated Core, including at tablet widths.
const {chromium,devices}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-real-ui-')),base='http://127.0.0.1:43921',token='cala-real-ui-test-token-0000000000';
const core=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:43921',CALA_SESSION_IDLE_SECS:process.argv.includes('--reclamation')?'2':'300',CALA_DATA_DIR:path.join(dir,'core'),CALA_TOKEN:token,CALA_CODEX_BIN:path.join(root,'scripts/fixtures/codex.py')},stdio:['ignore','ignore','inherit']});
async function api(route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body?JSON.stringify(body):undefined});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
async function checkColdHistory(phone, space, topic, first) {
 const ids=[first.id];
 for(let i=1;i<20;i++){
   const task=await api('/v1/tasks',{topic_id:topic.id,title:'History '+i,
     prompt:'Read docs/plan.md and ![image](docs/sample.png) '+i,agent:'codex'});
   ids.push(task.id);
   await api('/v1/tasks/'+task.id+'/run',{});
 }
 const snapshot=()=>api('/v1/workspace/spaces/'+space.id+'/snapshot');
 const rows=async()=>(await snapshot()).tasks.filter(t=>ids.includes(t.id)&&t.status==='completed');
 for(let i=0;i<200 && (await rows()).length<20;i++)await new Promise(r=>setTimeout(r,100));
 const tasks=await rows();
 assert.equal(tasks.length,20);
 await api('/v1/tasks/read',Object.fromEntries(tasks.filter(t=>t.unread_event).map(t=>[t.id,t.unread_event])));
 const tree=(await api('/v1/tasks/'+first.id)).worktree;
 assert.ok(tree && fs.existsSync(tree));
 const archive='/v1/topics/'+topic.id+'/archive';
 await api(archive,{});
 for(let i=0;i<180 && fs.existsSync(tree);i++)await new Promise(r=>setTimeout(r,100));
 assert.ok(!fs.existsSync(tree),'shared checkout should retire before navigating history');
 await api(archive,{},'DELETE');
 const db=new (require('node:sqlite').DatabaseSync)(path.join(dir,'core/cala.sqlite'),{readOnly:true});
 try{
   const activity=db.prepare('SELECT worktree_activity_at FROM topics WHERE id=?');
   const ready=db.prepare("SELECT count(*) AS n FROM events e JOIN tasks t ON e.task_id=t.id WHERE t.topic_id=? AND e.kind='session.ready'");
   const before=[activity.get(topic.id),ready.get(topic.id)];
   const row=phone.locator('[id^="topic-"][id*="'+topic.id+'"]');
   const title=row.locator('.execution-title');
   await title.waitFor();
   if(!await row.locator('.execution-task-link').first().isVisible())await title.click();
   for(let pass=0;pass<3;pass++){
     for(const id of ids){
       await row.locator('.execution-task-link[data-board-task*="'+id+'"]').click();
       const session=phone.locator('.session-page');
       await session.getByText('Fixture completed',{exact:false}).first().waitFor();
       await session.locator('.mobile-session-heading > .session-back').first().click();
       await session.waitFor({state:'hidden'});
     }
     assert.ok(!fs.existsSync(tree));
     assert.deepEqual([activity.get(topic.id),ready.get(topic.id)],before);
     console.log('PASS iOS 20 cold histories, pass '+(pass+1));
   }
 }finally{db.close()}
}
(async()=>{let browser;try{
 for(let i=0;i<100;i++){try{const r=await fetch(base+'/health',{headers:{Authorization:'Bearer '+token}});if(r.ok)break}catch{}await new Promise(r=>setTimeout(r,100))}
 const invitation=await api('/v1/pairing/invites',{local_url:base});
 await api('/v1/pairing/claim',{code:invitation.qr_payload.code,device_name:'First phone'});
 browser=await chromium.launch({channel:'chrome'});
 const errors=[];
 const phone=await browser.newPage(devices['iPhone 13']);
 const previousDevices=new Set((await api('/v1/devices')).devices.map(d=>d.id));
 const phoneInvite=await api('/v1/pairing/invites',{local_url:base});
 phone.on('pageerror',e=>errors.push(e.message));
 await require('./fixtures/ios.cjs').openIOS(phone, base);
 await phone.locator('.intro-connect').tap();
 const pairInput=phone.locator('form input');
 await phone.locator('.pair-sheet').evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
 // The bottom sheet grows upward when an error appears. Check the input within it.
 const inputBox=()=>pairInput.evaluate(el=>[el.offsetLeft,el.offsetTop,el.offsetWidth,el.offsetHeight]);
 const pairBox=await inputBox();
 await pairInput.fill(JSON.stringify(invitation.qr_payload)); // Already claimed by another device.
 await phone.locator('form [role=alert]').waitFor();
 assert.equal(await pairInput.inputValue(),'');
 await phone.locator('.pair-invitation').waitFor();
 assert.deepEqual(await inputBox(),pairBox);
 await pairInput.fill(JSON.stringify(phoneInvite.qr_payload));
 assert.equal(await phone.locator('form [role=alert]').count(),0);
 await phone.locator('.mobile-intro').waitFor({state:'detached'});
 await phone.locator('.space-workspace').waitFor();
 assert.equal(await phone.locator('.setup-page').count(),0);
 assert.equal(await phone.evaluate(()=>localStorage.getItem('cala.setup.complete')),null);
 await phone.evaluate(()=>localStorage.setItem('cala.workspace.locale','zh-CN'));
 await phone.evaluate(() => { location.hash = 'setup'; });
 await phone.reload();
 await phone.locator('.space-workspace').waitFor();
 assert.equal(await phone.locator('.setup-page').count(),0);
 await phone.setViewportSize({width:1180,height:860});
 await phone.locator('.space-workspace.ios-app .cala-mobile-dock').waitFor();
 assert.deepEqual(await phone.locator('head style[data-ui]').evaluateAll(rows=>rows.map(row=>row.dataset.ui)),['ios']);
 assert.equal(await phone.locator('#project-nav').count(),0);
 await phone.setViewportSize(devices['iPhone 13'].viewport);
 if(process.argv.includes('--journeys')){
   const space=await api('/v1/spaces',{name:'工作区验收'});
   const workdir=path.join(dir,'project');
   fs.mkdirSync(workdir);
   const project=await api('/v1/projects',{space_id:space.id,name:'Cala Test',workdir});
   await api('/v1/topics',{project_id:project.id,title:'首个话题'});
   await api('/v1/projects',{space_id:space.id,name:'Cala Test 2',icon:'🍎'});
   await require('./workspace_journeys.cjs')({phone,space,project,api,dir});
 }
 if(process.argv.includes('--reclamation')){
   const space=await api('/v1/spaces',{name:'真实链路验收'});
   const workdir=path.join(dir,'project');
   fs.mkdirSync(workdir);
   const project=await api('/v1/projects',{space_id:space.id,name:'Cala Test',workdir});
   const topic=await api('/v1/topics',{project_id:project.id,title:'历史会话'});
   const idleTask=await api('/v1/tasks',{topic_id:topic.id,title:'空闲会话',prompt:'hello',agent:'codex'});
   const idleRoute='/v1/tasks/'+idleTask.id;
   await api(idleRoute+'/run',{});
   for(let i=0;i<120 && (await api(idleRoute)).status!=='completed';i++)await new Promise(r=>setTimeout(r,50));
   assert.equal((await api(idleRoute)).status,'completed');
   for(let i=0;i<120 && (await api(idleRoute+'/session/processes')).processes.length;i++)await new Promise(r=>setTimeout(r,50));
   assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
   const thread=(await api(idleRoute)).session.native_session_id;
   await phone.locator('.cala-mobile-header .agent-picker-trigger').tap();
   await phone.locator('.choice-menu').getByRole('menuitemradio',{name:space.name}).tap();
   await phone.locator('.cala-mobile-dock').getByRole('button',{name:'看板',exact:true}).tap();
   phone.setDefaultTimeout(10000);
   await phone.locator('.mobile-stages button').last().tap();
   const row=phone.locator('[id^="topic-"][id*="'+topic.id+'"]');
   await row.locator('.execution-title').waitFor();
   const link=row.locator('.execution-task-link').first();
   if(!await link.isVisible())await row.locator('.execution-title').click();
   await link.click();
   const session=phone.locator('.session-page');
   await session.getByText('Fixture completed',{exact:false}).first().waitFor();
   assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
   const composer=session.locator('textarea').first();
   await composer.fill('resume from iOS');
   await session.locator('.chat-send').click();
   await session.getByText('resume from iOS',{exact:true}).first().waitFor();
   // The optimistic user bubble precedes the actual process launch.
   const starts=async()=>(await api('/v1/events?task_id='+idleTask.id)).events.filter(e=>e.kind==='started').length;
   const expected=2;
   for(let i=0;i<160 && (await starts()<expected || (await api(idleRoute)).status!=='completed' ||
       (await api(idleRoute+'/session/processes')).processes.length);i++)await new Promise(r=>setTimeout(r,50));
   assert.equal(await starts(),expected);
   assert.equal((await api(idleRoute)).status,'completed');
   assert.equal((await api(idleRoute)).session.native_session_id,thread);
   assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
   await session.locator('.mobile-session-heading > .session-back').first().click();
   console.log('PASS iOS history, send, native resume and retirement');
   await checkColdHistory(phone,space,topic,idleTask);
 }
 const phoneGrant=(await api('/v1/devices')).devices.find(d=>!previousDevices.has(d.id));
 assert.ok(phoneGrant);
 await api('/v1/devices/'+phoneGrant.id,undefined,'DELETE');
 await phone.reload();
 await phone.locator('.intro-connect').waitFor();
 assert.equal(await phone.evaluate(()=>sessionStorage.getItem('ios.test.pair')),null);
 await phone.close();
 assert.deepEqual(errors,[]);
 console.log('PASS iOS pairing, tablet layout and revoked credentials');
}finally{await browser?.close();core.kill('SIGKILL');}})().catch(e=>{console.error(e);process.exitCode=1});
