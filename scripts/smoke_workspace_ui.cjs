// Real Core + Chromium + Electron integration; no mocked API responses.
const {chromium,_electron,devices}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-real-ui-')),base='http://127.0.0.1:43921',token='cala-real-ui-test-token-0000000000';
const catalogLog=path.join(dir,'catalog.log');
const core=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:43921',CALA_SESSION_IDLE_SECS:'2',CALA_DATA_DIR:path.join(dir,'core'),CALA_TOKEN:token,CALA_TEST_CATALOG_LOG:catalogLog,CALA_CODEX_BIN:path.join(root,'scripts/fixtures/codex.py')},stdio:['ignore','ignore','inherit']});
async function api(route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body?JSON.stringify(body):undefined});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
async function checkColdHistory(win, phone, space, topic, first) {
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
   for(const [surface,device] of [[win,'Electron'],[phone,'iOS']]){
     const row=surface.locator('[id="topic-'+topic.id+'"]');
     const title=row.locator('.execution-title');
     await title.waitFor();
     if(!await row.locator('.execution-task-link').first().isVisible())await title.click();
     for(let pass=0;pass<3;pass++){
       for(const id of ids){
         await row.locator('.execution-task-link[data-board-task="'+id+'"]').click();
         const session=surface.locator('.session-page');
         await session.getByText('Fixture completed',{exact:false}).first().waitFor();
         await session.locator(surface===phone?'.mobile-session-heading > .session-back':'.session-toolbar > .session-back').first().click();
         await session.waitFor({state:'hidden'});
       }
       assert.ok(!fs.existsSync(tree));
       assert.deepEqual([activity.get(topic.id),ready.get(topic.id)],before);
       console.log('PASS '+device+' 20 cold histories, pass '+(pass+1));
     }
   }
 }finally{db.close()}
}
async function checkSessionShortcut(page, link) {
 const mac = await page.evaluate(() => /Mac/.test(navigator.platform));
 const primary = mac ? 'Meta' : 'Control';
 async function check(modifiers, expanded) {
   const navigation = page.locator('#project-nav .project-toggle');
   const initial = await navigation.getAttribute('aria-expanded');
   await link.click({ modifiers });
   await page.locator('.session-page[data-expanded="'+expanded+'"]').waitFor();
   assert.equal(await navigation.getAttribute('aria-expanded'), initial);
   await page.locator('.session-toolbar .session-back').first().click();
   await page.locator('.session-page').waitFor({state:'hidden'});
   assert.equal(await navigation.getAttribute('aria-expanded'), initial);
 }
 async function choose(label) {
   await page.locator('.sidebar-user-settings').click();
   await page.locator('.settings-navigation').getByText('快捷键',{exact:true}).click();
   await page.getByRole('button',{name:/全屏打开会话/}).click();
   await page.getByRole('menuitemradio',{name:label,exact:true}).click();
   await page.locator('.settings-back').click();
 }
 await check([], false);
 await check([primary], true);
 await page.keyboard.press(primary+'+Comma');
 const field=page.locator('#shortcut-search');
 await page.locator('.settings-preferences').waitFor();
 assert.equal(await field.count(),0);
 await page.locator('.settings-navigation').getByText('快捷键',{exact:true}).click();
 const rows=page.locator('.shortcut-settings .choice-picker');
 await field.evaluate(el=>el.scrollIntoView({block:'start',behavior:'instant'}));
 await field.click();
 const y=(await field.boundingBox()).y;
 assert.equal(await page.locator('.shortcut-group').count(),4);
 await field.fill('打开设置');
 assert.equal(await rows.count(),1);
 assert.match(await rows.innerText(),/打开设置/);
 const mode=page.locator('.shortcut-search button[aria-pressed]');
 await mode.click();
 assert.ok(await field.evaluate(el=>el.readOnly&&el===document.activeElement));
 await field.press('k');
 assert.equal(await rows.count(),2);
 await field.press(primary+'+k');
 assert.equal(await rows.count(),1);
 assert.match(await rows.innerText(),/前往或开始会话/);
 await field.press('Control+Backquote');
 assert.match(await rows.innerText(),/切换终端/);
 assert.equal(await page.locator('.global-tools:visible').count(),0);
 await field.press('x');
 assert.equal(await rows.count(),0);
 assert.ok(Math.abs((await field.boundingBox()).y-y)<2);
 await field.press('Escape');
 await field.click({modifiers:[primary]});
 assert.equal(await rows.count(),2);
 await page.locator('.shortcut-search button:not([aria-pressed])').click();
 await mode.click();
 assert.ok(await field.isEditable());
 await page.locator('.settings-back').click();
 await choose('Shift + 左键点击');
 await check([primary], false);
 await check(['Shift'], true);
 await choose((mac ? '⌘' : 'Ctrl')+' + 左键点击');
}
async function checkLongPrompt(page,win,project){
 const prompt='检查一下改动 🔧\n'+'兼容性和并发写入🧩。'.repeat(100)+'结束标记七七';
 const {topic,task}=await api('/v1/topics/start',{project_id:project.id,title:'长提示词',prompt,agent:'codex'});
 const route='/v1/tasks/'+task.id;
 for(let i=0;i<100&&(await api(route)).status!=='completed';i++)await new Promise(r=>setTimeout(r,50));
 const card=p=>p.locator('[id="topic-'+topic.id+'"]');
 async function open(p){
   await card(p).locator('.execution-add').click();
   await p.locator('.topic-create-dialog .topic-switch').click();
   await p.locator('.topic-create-dialog textarea').first().waitFor();
 }
 async function close(p){
   await p.keyboard.press('Escape');
   await p.locator('.topic-create-dialog').waitFor({state:'hidden'});
 }
 // Opening a race follows the task reference. Neither the heading nor the
 // session transcript may be substituted for the complete source prompt.
 await open(win);
 await win.waitForFunction(text=>document.querySelector('.topic-create-dialog textarea')?.value===text,prompt);
 await close(win);
 // Hold the real Core request until the user has deliberately emptied the draft.
 let release;
 const hold=new Promise(done=>{release=done});
 const pattern='**'+route;
 await page.route(pattern,async request=>{await hold;await request.continue()});
 const response=page.waitForResponse(r=>r.url().endsWith(route));
 await open(page);
 const input=page.locator('.topic-create-dialog textarea').first();
 await input.fill('新内容');
 await input.fill('');
 release();
 assert.equal((await (await response).json()).prompt,prompt);
 await page.unroute(pattern);
 await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
 assert.equal(await input.inputValue(),'');
 await close(page);
 const original=page.waitForResponse(r=>r.url().endsWith(route));
 await card(page).locator('[data-board-task="'+task.id+'"]').first().click();
 assert.equal((await (await original).json()).prompt,prompt);
 await page.locator('.chat-user .chat-markdown').filter({hasText:'结束标记七七'}).first().waitFor();
 const refreshed=page.waitForResponse(r=>r.url().endsWith(route+'?metrics=true'));
 await page.evaluate(()=>window.dispatchEvent(new Event('online')));
 const metrics=await (await refreshed).json();
 assert.deepEqual(Object.keys(metrics),['session']);
 assert.ok('context_usage' in metrics.session);
 await page.locator('.session-toolbar .session-back').first().click();
 await page.locator('.session-page').waitFor({state:'hidden'});
}
(async()=>{let browser,electron;try{
 for(let i=0;i<100;i++){try{const r=await fetch(base+'/health');if(r.ok)break}catch{}await new Promise(r=>setTimeout(r,100))}
 if(!process.env.CALA_APP_HTML){
   const app=await fetch(base+'/app',{headers:{'Accept-Encoding':'gzip'}});
   assert.equal(app.headers.get('content-encoding'),'gzip');
   assert.ok(Buffer.from(await app.arrayBuffer()).equals(fs.readFileSync(path.join(root,'desktop/dist/index.html'))),
     'Rebuild cala-core after changing desktop/dist/index.html');
   const version=app.headers.get('etag');
   assert.ok(version);
   const cached=await fetch(base+'/app',{headers:{'If-None-Match':version}});
   assert.equal(cached.status,304);
 }
 const invitation=await api('/v1/pairing/invites',{local_url:base});
 browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true});const page=await browser.newPage({locale:'zh-CN',viewport:{width:1180,height:860}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{localStorage.setItem('cala.preview.workspace.v4',JSON.stringify({spaces:[{id:'fake',name:'SHOULD NOT APPEAR'}]}))});
 await page.goto(base+'/app');await page.getByRole('heading',{name:'配对设备'}).waitFor();assert.equal(await page.getByText('SHOULD NOT APPEAR').count(),0);
 await page.getByLabel('配对码',{exact:true}).fill(invitation.qr_payload.code);await page.getByRole('button',{name:'配对',exact:true}).click();
 await page.getByRole('tab',{name:'Agent',exact:true,selected:true}).waitFor();await page.waitForFunction(()=>document.querySelectorAll('.setup-agent').length===21);assert.equal(await page.locator('.setup-error').count(),0);
 await page.waitForFunction(()=>[...document.querySelectorAll('.setup-agent .setup-tool-icon img')].every(icon=>icon.complete));
 assert.equal(await page.locator('.setup-agent .setup-tool-icon').evaluateAll(icons=>icons.filter(icon=>{
   const img=icon.querySelector('img');
   return img?img.src.startsWith('data:')&&img.naturalWidth>0:!!icon.querySelector('svg path')&&!icon.querySelector('svg text');
 }).length),21);
 const language=page.locator('.language-map-trigger');
 await language.locator('svg:first-child').waitFor();
 const initialWidth=(await language.boundingBox()).width;
 await language.click();
 await page.getByRole('menuitemradio',{name:'简体中文',exact:true}).click();
 await language.locator('img').waitFor();
 assert.equal((await language.boundingBox()).width,initialWidth);
 const glass=[];
 for(const colorScheme of ['light','dark']){
  await page.emulateMedia({colorScheme});
  await page.waitForFunction(theme=>document.querySelector('.setup-page')?.dataset.theme===theme,colorScheme);
  glass.push(await page.locator('.setup-main').evaluate(el=>{
   const style=getComputedStyle(el);
   return [style.backdropFilter, ...style.backgroundImage.matchAll(/rgba\([^)]*, ([.\d]+)\)/g)].map(v=>typeof v==='string'?v:v[1]);
  }));
 }
 assert.equal(glass[0].length,5);
 assert.notEqual(glass[0][0],'none');
 assert.deepEqual(glass[1],glass[0]);
 const theme=page.locator('.setup-aside-footer .theme-switch');await theme.click();assert.equal(await theme.getAttribute('aria-checked'),'false');assert.equal(await page.evaluate(()=>localStorage.getItem('cala.workspace.theme')),'light');
 await theme.press('Space');assert.equal(await theme.getAttribute('aria-checked'),'true');await page.reload();await page.getByRole('tab',{name:'Agent',exact:true,selected:true}).waitFor();assert.equal(await page.locator('.setup-page').getAttribute('data-theme'),'dark');await page.screenshot({path:path.join(dir,'setup-theme.png')});


 // The map uses real persisted preferences and accessible single-choice menu semantics.
 async function mapCheck(p,prefix){
  const trigger=p.locator('.language-map-trigger');
  await trigger.click();await p.getByRole('menuitemradio',{name:'简体中文',exact:true}).waitFor();
  assert.equal(await p.getByRole('menuitemradio').count(),7);
  const rects=await p.locator('.language-map-option').evaluateAll(nodes=>nodes.map(n=>{const r=n.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}}));
  for(let i=0;i<rects.length;i++)for(let j=i+1;j<rects.length;j++){const a=rects[i],b=rects[j];assert.ok(a.x+a.w<=b.x||b.x+b.w<=a.x||a.y+a.h<=b.y||b.y+b.h<=a.y,'Language markers overlap')}
  const bounds=await p.locator('.language-map-popup').boundingBox(),viewport=await p.evaluate(()=>({width:innerWidth,height:innerHeight}));assert.ok(bounds.x>=0&&bounds.y>=0&&bounds.x+bounds.width<=viewport.width&&bounds.y+bounds.height<=viewport.height);
  await p.waitForFunction(()=>getComputedStyle(document.querySelector('.language-map-popup')).opacity==='1');await p.screenshot({path:path.join(dir,prefix+'-map-dark.png')});
  await p.keyboard.press('Escape');await p.waitForFunction(()=>document.activeElement?.classList.contains('language-map-trigger'));
  await trigger.press('ArrowDown');await p.getByRole('menuitemradio').first().waitFor();await p.waitForFunction(()=>document.activeElement?.getAttribute('role')==='menuitemradio');await p.keyboard.press('End');await p.keyboard.press('Enter');
  await p.waitForFunction(()=>document.documentElement.lang==='zh-TW');
  for(const [label,locale,title] of [['한국어','ko','환경 설정'],['日本語','ja','環境設定'],['Español','es','Entorno'],['Français','fr','Environnement'],['English','en','Environment'],['繁體中文','zh-TW','環境設定'],['简体中文','zh-CN','环境配置']]){
   await trigger.click();
   const option=p.getByRole('menuitemradio',{name:label,exact:true});
   const flag=await option.evaluate(el=>el.querySelector('img')?.src);
   await option.click();await p.getByRole('heading',{name:title,exact:true}).waitFor();
   assert.equal(await p.evaluate(()=>localStorage.getItem('cala.workspace.locale')),locale);
   assert.equal(await trigger.evaluate(el=>el.querySelector('img')?.src),flag);
  }
  await p.locator('.theme-switch').click();await trigger.click();await p.getByRole('menuitemradio').first().waitFor();await p.waitForFunction(()=>getComputedStyle(document.querySelector('.language-map-popup')).opacity==='1');await p.screenshot({path:path.join(dir,prefix+'-map-light.png')});const outside=await p.getByRole('tablist').boundingBox();await p.mouse.click(outside.x+5,outside.y+5);await p.waitForFunction(()=>document.querySelector('.language-map-trigger')?.getAttribute('aria-expanded')==='false');
 }
 await mapCheck(page,'browser');
 await page.locator('.language-map-trigger').click();await page.getByRole('menuitemradio',{name:'日本語',exact:true}).click();await page.reload();await page.getByRole('heading',{name:'環境設定'}).waitFor();await page.locator('.language-map-trigger').click();await page.getByRole('menuitemradio',{name:'简体中文',exact:true}).click();

 const advance=page.locator('.setup-primary');
 assert.deepEqual(await page.locator('.setup-tabs button').allTextContents(),['Agent','工具','连接器可选']);
 await advance.click();await page.getByRole('tab',{name:'工具',exact:true,selected:true}).waitFor();
 await advance.click();await page.getByRole('tab',{name:/连接器/,selected:true}).waitFor();
 await page.locator('.connector-install .install-info-trigger').first().hover();
 await page.locator('.connector-info-popup').waitFor();await page.keyboard.press('Escape');
 await advance.click();await page.getByRole('heading',{name:'账号与 API',exact:true}).waitFor();
 await page.locator('.setup-main>footer .setup-back').click();
 await page.getByRole('tab',{name:/连接器/,selected:true}).waitFor();
 assert.deepEqual(await api('/v1/connectors/installations'),{feishu:false,slack:false});
 await advance.click();await page.getByRole('heading',{name:'账号与 API',exact:true}).waitFor();
 assert.equal(await page.locator('.setup-providers .combined-agent-trigger').count(),0);
 const setupPlan=page.locator('.setup-providers .am-subscription').filter({hasText:'ChatGPT'}).first();
 const providerDialog=page.locator('.provider-dialog');
 await setupPlan.locator('.am-add-button').click();
 await providerDialog.locator('input[name=name]').fill('Unsaved');
 assert.ok(await providerDialog.locator('button[type=submit]').isDisabled());
 await providerDialog.getByRole('button',{name:'登录'}).click();
 await providerDialog.locator('button[type=submit]:enabled').waitFor();
 await providerDialog.getByRole('button',{name:'取消',exact:true}).click();
 assert.ok((await api('/v1/subscriptions/chatgpt/accounts')).accounts.every(a=>a.name!=='Unsaved'));
 await page.getByRole('button',{name:'添加 API'}).click();
 await providerDialog.locator('.settings-form > :first-child input[name=name]').waitFor();
 await providerDialog.getByRole('button',{name:/连接/}).click();
 await page.getByRole('menuitemradio',{name:/OpenRouter/}).click();
 await providerDialog.locator('input[name=name]').fill('Test connection');
 await providerDialog.getByRole('button',{name:'取消',exact:true}).click();
 await page.getByRole('button',{name:'进入工作区'}).click();
 // A paired browser can visit device settings without losing its session.
 await page.locator('.sidebar-user-settings').click();
 await page.locator('.settings-navigation').waitFor();
 await page.locator('.bot-trigger').click();
 await page.locator('.bot-sheet[data-mode=full]').waitFor();
 await page.locator('.sidebar-user-settings').click();
 await page.locator('.bot-sheet').waitFor({state:'hidden'});
 if(!await page.locator('.settings-navigation').isVisible()) await page.locator('.sidebar-user-settings').click();
 await page.locator('.settings-navigation').getByRole('button',{name:'设备',exact:true}).click();
 await page.getByRole('button',{name:'邀请新设备',exact:true}).waitFor();
 await page.locator('.device-git-row[aria-busy=false]').getByText('Git',{exact:true}).waitFor();
 assert.equal(await page.getByText('cua-driver',{exact:true}).count(),0);
 assert.equal(await page.getByRole('button',{name:'添加设备',exact:true}).count(),0);
 await page.locator('.settings-back').click();
 // /app owns the desktop workspace even below the old layout breakpoints.
 await page.setViewportSize({width:640,height:800});
 await page.locator('.space-workspace.desktop-app #project-nav').waitFor();
 assert.deepEqual(await page.locator('head style[data-ui]').evaluateAll(rows=>rows.map(row=>row.dataset.ui)),['desktop']);
 assert.equal(await page.locator('.stage-column:visible').count(),3);
 assert.equal(await page.locator('.cala-mobile-dock').count(),0);
 await page.setViewportSize({width:1180,height:860});
 const phone=await browser.newPage(devices['iPhone 13']);
 const previousDevices=new Set((await api('/v1/devices')).devices.map(d=>d.id));
 const phoneInvite=await api('/v1/pairing/invites',{local_url:base});
 // The entry point also wins over the user agent and touch capabilities.
 await phone.goto(base+'/app');
 await phone.locator('.pairing-screen.desktop-app').waitFor();
 assert.equal((await page.request.get(base + '/mobile')).status(), 404);
 await require('./fixtures/ios.cjs').openIOS(phone, base);
 await phone.locator('.intro-connect').tap();
 const pairInput=phone.locator('form input');
 await phone.locator('.pair-sheet').evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
 const pairBox=await pairInput.boundingBox();
 await pairInput.fill(JSON.stringify(invitation.qr_payload)); // Already consumed by the desktop browser.
 await phone.locator('form [role=alert]').waitFor();
 assert.equal(await pairInput.inputValue(),'');
 await phone.locator('.pair-invitation').waitFor();
 assert.deepEqual(await pairInput.boundingBox(),pairBox);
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

 // The POST returns a complete Space. Losing a second read must not strand the user in Personal.
 await page.bringToFront();
 const switcher=page.locator('.space-switcher .agent-picker-trigger');
 await switcher.click();
 await page.locator('.choice-menu .choice-action').click();
 const spaceEditor=page.locator('.space-editor');
 await spaceEditor.locator('input').fill('真实链路验收');
 const blockList=route=>route.request().method()==='GET'?route.abort('failed'):route.continue();
 await page.route('**/v1/spaces',blockList);
 await spaceEditor.locator('button[type=submit]').click();
 await switcher.and(page.locator(':focus')).filter({hasText:'真实链路验收'}).waitFor();
 await page.unroute('**/v1/spaces',blockList);
 const space=(await api('/v1/spaces')).find(item=>item.name==='真实链路验收');
 assert.ok(space);
 fs.mkdirSync(path.join(dir,'project'));
 const project=await page.evaluate(({space,dir})=>window.calaSpaces('project',{space_id:space.id,name:'Cala Test',workdir:dir}),{space,dir:path.join(dir,'project')});
 const topic=await page.evaluate(p=>window.calaSpaces('topic',{project_id:p.id,title:'来自浏览器的真实 Topic'}),project);
 await page.reload();await page.getByText('真实链路验收',{exact:true}).first().waitFor();assert.ok((await api('/v1/workspace/spaces/'+space.id+'/snapshot')).topics.some(t=>t.id===topic.id));
 await page.screenshot({path:path.join(dir,'browser.png')});assert.deepEqual(errors,[]);
 electron=await _electron.launch({executablePath:require('../desktop/node_modules/electron'),args:[path.join(root,'desktop'),'--user-data-dir='+path.join(dir,'electron')],env:{...process.env,CALA_URL:base,CALA_TOKEN:token}});
 const win=await electron.firstWindow();await win.waitForLoadState('domcontentloaded');await win.evaluate(id=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.activeSpace',id)},space.id);await win.reload();await win.getByRole('tab',{name:'Agent',exact:true,selected:true}).waitFor();await win.locator('.setup-aside-footer .theme-switch').click();const savedTheme=await win.evaluate(()=>localStorage.getItem('cala.workspace.theme'));assert.equal(await win.locator('.setup-page').getAttribute('data-theme'),savedTheme);await mapCheck(win,'desktop');
 for(const name of ['工具','连接器']){
   await win.locator('.setup-primary').click();
   await win.getByRole('tab',{name,selected:true}).waitFor();
 }
 await win.locator('.setup-primary').click();await win.getByRole('heading',{name:'账号与 API',exact:true}).waitFor();await win.getByRole('button',{name:'继续',exact:true}).click();
 if(process.platform==='darwin'){
   await win.getByRole('heading',{name:'桌面权限'}).waitFor();
   const permissions=await win.evaluate(()=>window.calaSetup('permission-status'));
   const rows=win.locator('.setup-permission');
   await rows.filter({hasText:'麦克风'}).waitFor();
   await win.waitForFunction(()=>!document.querySelector('.setup-permission .setup-spin'));
   assert.equal(await rows.count(),permissions.driver?2:1);
   const microphone=rows.filter({hasText:'麦克风'});
   const labels={'not-determined':'请求授权',granted:'已授权',denied:'打开设置',restricted:'受系统限制',unknown:'打开设置'};
   await microphone.getByText(labels[permissions.microphone],{exact:true}).waitFor();
   await win.getByRole('button',{name:'重新检测',exact:true}).click();
   await win.waitForFunction(()=>!document.querySelector('.setup-icon-button:disabled'));
   await win.screenshot({path:path.join(dir,'setup-permissions.png')});
 }
 await win.getByRole('button',{name:'进入工作区'}).click();await win.getByText('真实链路验收',{exact:true}).first().waitFor();
 const desktopSnapshot=await win.evaluate(id=>window.calaSpaces('snapshot',{id}),space.id);assert.ok(desktopSnapshot.topics.some(t=>t.id===topic.id));await win.screenshot({path:path.join(dir,'desktop.png')});
 await win.locator('.resource-trigger').click();
 const sortButtons=win.locator('.resource-columns button');
 for(const button of [sortButtons.first(),sortButtons.last()]){
   await button.click();
   assert.equal(await button.getAttribute('aria-pressed'),'true');
   const aligned=await win.locator('.resource-group').first().evaluate(row=>{
     const headers=[...document.querySelectorAll('.resource-columns button')];
     return headers.every((header,i)=>{
       const range=document.createRange();
       range.selectNodeContents(header);
       const content=range.getBoundingClientRect(),box=header.getBoundingClientRect();
       return content.left-box.left>=7.5&&box.right-content.right>=7.5&&
         Math.abs(content.right-row.children[i+1].getBoundingClientRect().right)<1;
     });
   });
   assert.ok(aligned,'Sort labels and arrows keep both insets and line up with their values');
 }
 await win.keyboard.press('Escape');
 const card=win.locator('[id="topic-'+topic.id+'"]');
 for(const surface of [page,win]){
  const boardCard=surface.locator('[id="topic-'+topic.id+'"]');
  const title=boardCard.locator('.execution-title strong');
  await title.waitFor();
  assert.equal(await title.evaluate(el=>getComputedStyle(el).userSelect),'text');
  assert.equal(await boardCard.locator('.topic-more').evaluate(el=>getComputedStyle(el).userSelect),'none');
  const menu=surface.locator('.board-context-menu:visible').first();
  const menuBox=await menu.boundingBox();
  assert.equal(menuBox.width,menuBox.height,'board menu should be square');
  const add=await boardCard.locator('.execution-add').boundingBox();
  const more=await boardCard.locator('.topic-more').boundingBox();
  assert.equal(add.y,more.y);
  assert.ok(add.x+add.width<=more.x);
  assert.equal(await boardCard.locator('.execution-progress').count(),0,'no empty 0/0 progress');
  const isOpen=()=>boardCard.locator('details').first().evaluate(el=>el.open);
  const arrow=boardCard.locator('.execution-title > svg');
  for(const open of [true,false]){
   const box=await title.boundingBox();
   await surface.mouse.move(box.x+2,box.y+box.height/2);
   await surface.mouse.down();
   await surface.mouse.move(box.x+box.width-2,box.y+box.height/2,{steps:8});
   await surface.mouse.up();
   assert.ok(await surface.evaluate(()=>getSelection().toString().length>0));
   assert.equal(await isOpen(),open,'dragging the title should only select text');
   await arrow.click();
   assert.equal(await isOpen(),!open,'a previous selection must not block the arrow');
   await arrow.click();
   assert.equal(await isOpen(),open);
   if(surface===win){
    await title.dblclick();
    await win.locator('.topic-rail-back').click();
    await win.locator('.topic-rail-back').waitFor({state:'hidden'});
    assert.equal(await isOpen(),open,'fullscreen should preserve topic expansion');
   }
   await title.click();
   await boardCard.locator(open?'details:not([open])':'details[open]').first().waitFor({state:'attached'});
   assert.equal(await isOpen(),!open,'clicking selected text should toggle the card');
  }
 }
 await card.locator('.topic-more').click();
 await win.getByRole('menuitem',{name:'归档',exact:true}).click();
 await win.getByRole('button',{name:'撤销',exact:true}).click();
 await card.waitFor();
 assert.notEqual((await api('/v1/workspace/spaces/'+space.id+'/snapshot')).topics.find(t=>t.id===topic.id).status,'archived');
 const second=await api('/v1/topics',{project_id:project.id,title:'第二个归档位置'+'Cala'.repeat(23)});
 const secondCard=win.locator('[id="topic-'+second.id+'"]');
 await secondCard.locator('.topic-more').click();
 await win.getByRole('menuitem',{name:'归档',exact:true}).click();
 const secondReceipt=win.locator('.archive-topic-row').filter({hasText:second.title});
 await secondReceipt.waitFor();
 assert.ok(await secondReceipt.evaluate(row=>row.scrollWidth<=row.clientWidth+1),'a long title pushed Undo out of its lane');
 const previousTopic=()=>secondReceipt.evaluate(row=>row.closest('[data-reading-id]').previousElementSibling?.id);
 assert.equal(await previousTopic(),'topic-'+topic.id);
 await card.locator('.topic-more').click();
 await win.getByRole('menuitem',{name:'归档',exact:true}).click();
 const firstReceipt=win.locator('.archive-topic-row').filter({hasText:topic.title});
 await firstReceipt.getByRole('button',{name:'撤销'}).click();
 await card.waitFor();
 assert.equal(await previousTopic(),'topic-'+topic.id);
 await secondReceipt.getByRole('button',{name:'撤销'}).click();
 await secondCard.waitFor();
 // The Topic above is a draft. Give the shortcut test a real retired session.
 const idleTask=await api('/v1/tasks',{topic_id:topic.id,title:'空闲会话',prompt:'hello',agent:'codex'});
 const idleRoute='/v1/tasks/'+idleTask.id;
 await api(idleRoute+'/run',{});
 for(let i=0;i<120 && (await api(idleRoute)).status!=='completed';i++)await new Promise(r=>setTimeout(r,50));
 assert.equal((await api(idleRoute)).status,'completed');
 for(let i=0;i<120 && (await api(idleRoute+'/session/processes')).processes.length;i++)await new Promise(r=>setTimeout(r,50));
 assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
 if(!await card.locator('details').first().evaluate(el=>el.open))await card.locator('.execution-title > svg').click();
 if(process.argv.includes('--reclamation')){
   const thread=(await api(idleRoute)).session.native_session_id;
   await phone.locator('.cala-mobile-header .agent-picker-trigger').tap();
   await phone.locator('.choice-menu').getByRole('menuitemradio',{name:space.name}).tap();
   await phone.locator('.cala-mobile-dock').getByRole('button',{name:'看板',exact:true}).tap();
   for(const [surface,device] of [[win,'Electron'],[phone,'iOS']]){
     surface.setDefaultTimeout(10000);
     const mobile=surface===phone;
     if(mobile)await phone.locator('.mobile-stages button').last().tap();
     const row=surface.locator('[id="topic-'+topic.id+'"]');
     await row.locator('.execution-title').waitFor();
     const link=row.locator('.execution-task-link').first();
     if(!await link.isVisible())await row.locator('.execution-title').click();
     await link.click();
     const session=surface.locator('.session-page');
     await session.getByText('Fixture completed',{exact:false}).first().waitFor();
     assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
     const composer=session.locator('textarea').first();
     await composer.fill('resume from '+device);
     await session.locator('.chat-send').click();
     await session.getByText('resume from '+device,{exact:true}).first().waitFor();
     // The optimistic user bubble precedes the actual process launch.
     const starts=async()=>(await api('/v1/events?task_id='+idleTask.id)).events.filter(e=>e.kind==='started').length;
     const expected=mobile?3:2;
     for(let i=0;i<160 && (await starts()<expected || (await api(idleRoute)).status!=='completed' ||
         (await api(idleRoute+'/session/processes')).processes.length);i++)await new Promise(r=>setTimeout(r,50));
     assert.equal(await starts(),expected);
     assert.equal((await api(idleRoute)).status,'completed');
     assert.equal((await api(idleRoute)).session.native_session_id,thread);
     assert.equal((await api(idleRoute+'/session/processes')).processes.length,0);
     await session.locator(mobile?'.mobile-session-heading > .session-back':'.session-toolbar > .session-back').first().click();
     console.log('PASS '+device+' history, send, native resume and retirement');
   }
   await checkColdHistory(win,phone,space,topic,idleTask);
   assert.deepEqual(errors,[]);
   return;
 }
 await checkSessionShortcut(win,card.locator('.execution-task-link').first());
 assert.equal((await api(idleRoute+'/session/processes')).processes.length,0,'history navigation restarted the Agent');
 await checkLongPrompt(page,win,project);
 // Text size is a local reading preference, independent of the agent and project.
 const sizePicker=win.locator('.settings-preferences .choice-picker').filter({hasText:'会话字号'}).locator('.agent-picker-trigger');
 await win.locator('.sidebar-user-settings').click();
 assert.equal(await sizePicker.innerText(),'15 px');
 await sizePicker.press('Enter');
 const sizes=win.locator('.choice-menu-label');
 await sizes.first().waitFor();
 assert.deepEqual(await sizes.evaluateAll(items=>items.map(el=>getComputedStyle(el).fontSize)),['13px','14px','15px','16px','17px','18px','20px']);
 await win.getByRole('menuitemradio',{name:'20 px',exact:true}).press('Enter');
 await win.locator('.choice-menu').waitFor({state:'hidden'});
 await win.reload();
 // Navigate a real delegated task and return to the commander before the board.
 const flow=await api('/v1/orchestrations',{topic_id:topic.id,title:'Checklist commander',prompt:'fixture-managed-approval',commander:{agent:'codex'},worker:{agent:'codex'}});
 await api('/v1/tasks/'+flow.id+'/run',{});
 await win.locator('[data-board-task="'+flow.id+'"]').click();
 const textSize=element=>element.evaluate(el=>getComputedStyle(el).fontSize);
 assert.equal(await textSize(win.locator('.session-compose textarea')),'20px');
 assert.equal(await textSize(win.locator('.chat-user .chat-markdown').first()),'20px');
 assert.equal(await win.locator('.process-toggle').count(),0);
 await win.locator('.session-delegations summary').click();
 const child=win.locator('.session-delegations button:enabled').first();
 const childTitle=await child.locator('span').innerText();
 await child.click();
 await win.getByRole('heading',{name:childTitle,exact:true}).waitFor();
 await win.locator('.session-request .chat-review-actions button').first().click();
 await win.locator('.session-toolbar .session-back').first().click();
 await win.getByRole('heading',{name:'Checklist commander',exact:true}).waitFor();
 await win.locator('.session-toolbar .session-back').first().click();
 await win.locator('.session-page').waitFor({state:'hidden'});
 await win.locator('.sidebar-user-settings').click();
 await sizePicker.click();
 await win.getByRole('menuitemradio',{name:'15 px',exact:true}).click();
 await win.locator('.settings-back').click();
 await require('./workspace_journeys.cjs')({win,phone,space,project,api,dir,electron});
 const phoneGrant=(await api('/v1/devices')).devices.find(d=>!previousDevices.has(d.id));
 assert.ok(phoneGrant);
 await api('/v1/devices/'+phoneGrant.id,undefined,'DELETE');
 await phone.reload();
 await phone.locator('.intro-connect').waitFor();
 assert.equal(await phone.evaluate(()=>sessionStorage.getItem('ios.test.pair')),null);
 await phone.close();
 // A delayed, interrupted creation keeps its draft and cannot steal navigation.
 await page.locator('[data-project-nav="'+project.id+'"]:visible').first().click();
 const newTopic=page.locator('.project-entry:has([aria-current=page]) .project-new-topic');
 const newProject=page.locator('.project-section-heading .new-project-pill');
 assert.equal(await newProject.getAttribute('aria-label'),'新建项目');
 assert.equal((await page.locator('.project-group-add').innerText()).trim(),'新建项目分组');
 await newProject.click();
 const setupProject=page.locator('.project-setup');
 const directoryField=setupProject.locator('.directory-row input');
 await directoryField.fill('Cala/设计规范/交互文档与录屏及批注文档/十二月复审');
 await directoryField.press('Enter');
 await setupProject.getByRole('alert').filter({hasText:'请输入绝对路径'}).waitFor();
 assert.ok(await directoryField.evaluate(el=>el===document.activeElement&&el.clientWidth>el.parentElement.clientWidth/2));
 await setupProject.locator('.directory-reset').click();
 assert.equal(await setupProject.getByRole('alert').count(),0);
 assert.equal(await directoryField.inputValue(),'');
 assert.ok(await directoryField.evaluate(el=>el===document.activeElement));
 await page.keyboard.press('Escape');
 await setupProject.waitFor({state:'hidden'});
 const boardCreate=page.locator('.board-new-topic');
 for(const [toggle,close] of [['.statistics-nav','.token-back'],['.sidebar-user-settings','.settings-back']]){
   await page.locator(toggle).click();
   await page.locator(close).waitFor();
   await page.locator(toggle).click();
   await boardCreate.waitFor();
 }
 const radarShortcut=page.locator('.board-radar:visible');
 await radarShortcut.getByText('84',{exact:true}).waitFor();
 assert.equal(await radarShortcut.getAttribute('aria-label'),'雷达 · 待处理 84');
 assert.equal(await radarShortcut.getAttribute('title'),'雷达 · 待处理 84');
 await page.locator('.board-overflow-trigger').press('Tab');
 assert.ok(await boardCreate.evaluate(button=>{
   const plus=button.getBoundingClientRect(),more=button.parentElement.querySelector('.board-overflow-trigger');
   return button.matches(':focus-visible')&&button.textContent==='新建话题'&&
     getComputedStyle(button).backgroundColor!==getComputedStyle(more).backgroundColor&&
     plus.left-more.getBoundingClientRect().right>=6;
 }));
 await boardCreate.press('Enter');
 await page.locator('.topic-create-dialog').waitFor();
 const intent=page.locator('.topic-create-dialog textarea');
 const height=()=>intent.evaluate(el=>el.clientHeight);
 const initial=await height();
 await intent.fill('检查改动\n'.repeat(7));
 const expanded=await height();
 await intent.fill('检查改动\n'.repeat(60));
 assert.ok(expanded>initial&&await intent.evaluate(el=>el.scrollHeight>el.clientHeight));
 await intent.fill('');
 assert.equal(await height(),initial);
 await page.keyboard.press('Escape');
 await page.locator('.topic-create-dialog').waitFor({state:'hidden'});
 await page.locator('.project-entry:has([aria-current=page]) button[aria-haspopup=menu]').press('Tab');
 assert.ok(await newTopic.evaluate(button=>{
   const css=getComputedStyle(button),edge=parseFloat(css.outlineWidth)+parseFloat(css.outlineOffset);
   return button.matches(':focus-visible')&&parseFloat(css.outlineWidth)>0&&
     button.getBoundingClientRect().top-edge>=button.closest('#project-scopes').getBoundingClientRect().top;
 }),'The new Topic focus ring is visible inside the scrolling sidebar');
 await newTopic.press('Enter');
 const create=page.locator('.topic-create-dialog');
 await page.waitForFunction(()=>document.activeElement?.classList.contains('topic-intent'));
 assert.ok(await create.locator('.topic-destination').evaluate(el=>el.firstElementChild.clientWidth===el.clientWidth));
 let modelReads=0;
 const countModels=request=>{if(request.url().includes('/agents/codex/models'))modelReads++};
 page.on('request',countModels);
 const modelTrigger=create.locator('.combined-agent-trigger');
 await modelTrigger.click();
 const picker=page.locator('.combined-agent-panel');
 await picker.locator('.agent-provider-picker').waitFor();
 const installed=await api('/v1/agents/installations?executables_only=true');
 const agentTitles={codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity',pi:'Pi',dsh:'DeepSeek Harness',copilot:'GitHub Copilot',kimi:'Kimi Code',qwen:'Qwen Code',cline:'Cline',kilo:'Kilo Code',kiro:'Kiro',traecli:'TRAE CLI',codebuddy:'WorkBuddy Code',qoder:'Qoder',grok:'Grok Build',
  muse:'Muse Code',mimo:'MiMo Code',minimax:'MiniMax Code',zcode:'ZCode',hermes:'Hermes Agent',};
 assert.deepEqual(await picker.locator('.agent-provider-tabs button').evaluateAll(rows=>rows.map(row=>row.title)),
   installed.agents.filter(row=>row.installed).map(row=>agentTitles[row.id]));
 for(const selector of ['.agent-provider-picker','.agent-model-search']){
  const field=picker.locator(selector);
  assert.equal(await field.count(),1);
  assert.ok(await field.evaluate(el=>el.clientWidth>0&&el.scrollWidth<=el.clientWidth+1));
 }
 const lead=picker.locator('.agent-model-option').filter({hasText:'fixture-lead'});
 await lead.waitFor();
 // Earlier task launches also check account availability via the CLI.
 const discoveries=fs.readFileSync(catalogLog,'utf8');
 await page.keyboard.press('Escape');
 await picker.waitFor({state:'hidden'});
 await modelTrigger.press('Enter');
 await lead.press('ArrowRight');
 await page.getByRole('menuitemradio',{name:'高',exact:true}).press('Enter');
 await page.locator('.agent-effort-menu').waitFor({state:'hidden'});
 assert.ok(await picker.isVisible(),'Choosing effort keeps permissions available');
 assert.equal(await lead.getAttribute('aria-pressed'),'true');
 const approval=picker.getByRole('button',{name:'代我审批',exact:true});
 await approval.click();
 assert.equal(await approval.getAttribute('aria-pressed'),'true');
 assert.match(await modelTrigger.innerText(),/fixture-lead.*高.*代我审批/s);
 await picker.locator('.agent-model-option').filter({hasText:'fixture-worker'}).click();
 assert.equal(await approval.getAttribute('aria-pressed'),'true');
 assert.equal(modelReads,2,'The picker uses the same Core route on each open');
 await api('/v1/agents/codex/models?provider_id=chatgpt-pool');
 assert.equal(fs.readFileSync(catalogLog,'utf8'),discoveries,'Reopening and another client reuse the first catalog');
 page.off('request',countModels);
 await page.keyboard.press('Escape');
 await picker.waitFor({state:'hidden'});
 const attachments=create.locator('input[type=file]');
 const notes=Array.from({length:8},(_,i)=>({name:'note-'+i+'.txt',mimeType:'text/plain',buffer:Buffer.from('note '+i)}));
 await attachments.setInputFiles(notes);
 const remove=create.locator('.topic-attachment-tray button');
 await page.waitForFunction(()=>{
   const tray=document.querySelector('.topic-attachment-tray');
   return tray.children.length===8&&tray.lastElementChild.getBoundingClientRect().right<=tray.getBoundingClientRect().right+1;
 });
 await attachments.setInputFiles(notes[0]);
 await create.locator('footer').getByRole('alert').waitFor();
 await remove.last().focus();
 for(let i=7;i>=0;i--){
   assert.ok(await remove.nth(i).evaluate(button=>button===document.activeElement));
   await page.keyboard.press('Enter');
 }
 assert.equal(await create.getByRole('alert').count(),0);
 assert.ok(await create.locator('.topic-attach-button').evaluate(button=>button===document.activeElement));
 await create.locator('textarea').fill('保留这段草稿');
 const started=page.waitForRequest(req=>req.url().endsWith('/v1/topics/start'));
 let release;
 const delayed=new Promise(resolve=>{release=resolve});
 await page.route('**/v1/topics/start',async route=>{await delayed;await route.abort('failed')});
 const submit=create.locator('button[type=submit]');
 const readyBox=await submit.boundingBox();
 assert.equal(readyBox.width,128);
 const mac=await page.evaluate(()=>/Mac/.test(navigator.platform));
 assert.ok(await submit.locator('kbd .lucide-corner-down-left').isVisible());
 if(mac)assert.ok(await submit.locator('kbd .lucide-command').isVisible());
 else assert.equal(await submit.locator('kbd').innerText(),'Ctrl');
 await intent.press(mac?'Meta+Enter':'Control+Enter');
 await started;
 try{
   assert.equal(await submit.getAttribute('aria-busy'),'true');
   assert.deepEqual(await submit.boundingBox(),readyBox,'Creation stays under the pointer while Core responds');
   assert.equal(await submit.evaluate(el=>getComputedStyle(el).opacity),'1');
   await page.keyboard.press('Escape');
   assert.ok(await create.isVisible());
   assert.ok(await create.locator('.sheet-dismiss').isDisabled());
 }finally{release()}
 await create.locator('footer').getByRole('alert').waitFor();
 assert.equal(await create.locator('textarea').inputValue(),'保留这段草稿');
 await create.locator('.sheet-dismiss').click();
 await page.waitForFunction(()=>document.activeElement?.classList.contains('project-new-topic'));
 await page.unroute('**/v1/topics/start');
 // Without a project commander, both roles can still be edited independently.
 {
   await newTopic.click();
   await create.locator('textarea').fill('协作草稿');
   await attachments.setInputFiles(notes[0]);
   await create.locator('.race-segments button').nth(1).click();
   const commander=modelTrigger.first(),worker=modelTrigger.nth(1);
   await worker.click();
   const full=picker.getByRole('button',{name:'完全访问',exact:true});
   const color=locator=>locator.evaluate(el=>getComputedStyle(el).color);
   const warning=await color(full.locator('span').first());
   assert.notEqual(warning,await color(approval.locator('span').first()));
   await full.click();
   assert.equal(await color(full.locator('span').first()),warning);
   await page.keyboard.press('Escape');
   await picker.waitFor({state:'hidden'});
   await commander.click();
   await lead.press('ArrowRight');
   await page.getByRole('menuitemradio',{name:'高',exact:true}).press('Enter');
   await approval.click();
   await page.keyboard.press('Escape');
   await picker.waitFor({state:'hidden'});
   assert.match(await commander.innerText(),/fixture-lead.*高.*代我审批/s);
   const palette=()=>submit.evaluate(el=>[getComputedStyle(el).backgroundColor,getComputedStyle(el).color]);
   const createPalette=await palette();
   await create.locator('.topic-switch').click();
   await create.locator('.race-teams').waitFor();
   await worker.click();
   await picker.waitFor();
   assert.equal(await picker.getAttribute('data-side'),'top');
   assert.deepEqual(await palette(),createPalette);
   await page.keyboard.press('Escape');
   await picker.waitFor({state:'hidden'});
   await create.locator('.topic-switch').click();
   assert.match(await commander.innerText(),/fixture-lead/);
   assert.ok(await submit.isEnabled());
   assert.equal(await create.locator('textarea').inputValue(),'协作草稿');
   assert.equal(await remove.count(),1);
   assert.equal(await color(worker.locator('[data-permission=full_access]')),warning);
   await create.locator('.sheet-dismiss').click();
   await create.waitFor({state:'hidden'});
 }
 // Interrupt one policy write. Retry must reach Core with the original value.
 await page.locator('.sidebar-user-settings').click();
 await page.locator('.settings-navigation').getByRole('button',{name:'项目',exact:true}).click();
 await page.locator('.settings-project-list button').filter({hasText:project.name}).click();
 const projectTabs=page.locator('.project-settings-tabs');
 await page.getByRole('tab',{name:'执行',exact:true}).click();
 const commanderSwitch=page.locator('.project-commander-section .topic-switch');
 await page.locator('.project-commander-section .topic-switch:not([data-disabled])').waitFor();
 assert.equal(await page.locator('.project-settings-footer').count(),0);
 const commanderPath='/v1/projects/'+project.id+'/orchestrator';
 const originalCommander=await api(commanderPath);
 for(const enabled of [!originalCommander,!!originalCommander]){
   await commanderSwitch.click();
   for(let i=0;i<50&&!!(await api(commanderPath))!==enabled;i++)await new Promise(resolve=>setTimeout(resolve,100));
   assert.equal(!!(await api(commanderPath)),enabled);
 }
 await projectTabs.evaluate(node=>node.closest('.settings-content').scrollTo({top:0,behavior:'instant'}));
 const tabBounds=await projectTabs.boundingBox();
 await page.getByRole('tab',{name:'雷达',exact:true}).click();
 assert.deepEqual(await projectTabs.boundingBox(),tabBounds,'Radar keeps the project heading and tabs in place');
 const radarPath='/v1/projects/'+project.id+'/radar';
 const before=await api(radarPath);
 let writes=0;
 await page.route('**'+radarPath,route=>{
   if(route.request().method()==='PATCH'&&++writes===1)return route.abort('failed');
   return route.continue();
 });
 const controlTrigger=page.locator('.radar-control-trigger');
 await controlTrigger.click();
 const autoStart=page.locator('.radar-policy [role=switch]');
 await page.locator('.radar-policy-help').hover();
 await page.locator('.radar-policy-hint').waitFor();
 assert.equal(await autoStart.getAttribute('aria-checked'),String(before.auto_start));
 await autoStart.click();
 await page.locator('.radar-error').getByRole('button',{name:'重试'}).click();
 await page.waitForFunction(()=>!document.querySelector('.radar-error'));
 if(!(await autoStart.isVisible()))await controlTrigger.click();
 await page.waitForFunction(checked=>document.querySelector('.radar-policy [role=switch]')?.getAttribute('aria-checked')===String(checked),!before.auto_start);
 await page.keyboard.press('Escape');
 assert.equal((await api(radarPath)).auto_start,!before.auto_start);
 assert.equal(writes,2);
 // Retrying source creation keeps the original target and commits a single row.
 await page.locator('.radar-add').click();
 const dialog=page.locator('.radar-sources-sheet');
 await dialog.getByRole('button',{name:'推送',exact:true}).click();
 await dialog.locator('input[name=target]').fill('Checklist feedback');
 let sourceWrites=0;
 await page.route('**'+radarPath+'/sources',route=>{
   if(route.request().method()==='POST'&&++sourceWrites===1)return route.abort('failed');
   return route.continue();
 });
 await dialog.getByRole('button',{name:'添加来源',exact:true}).click();
 await dialog.getByRole('alert').waitFor();
 assert.equal(await dialog.locator('input[name=target]').inputValue(),'Checklist feedback');
 await dialog.getByRole('button',{name:'重试添加来源'}).click();
 await page.locator('.radar-source-identity').getByText('Checklist feedback',{exact:true}).waitFor();
 assert.equal(sourceWrites,2);
 assert.equal((await api(radarPath)).sources.filter(row=>row.target==='Checklist feedback').length,1);
 await dialog.waitFor({state:'hidden'});
 await page.locator('.settings-navigation').getByRole('button',{name:'通用',exact:true}).click();
 const languages=page.locator('.settings-preferences .choice-picker').filter({hasText:'简体中文'}).locator('.agent-picker-trigger');
 await languages.press('Enter');
 await page.getByRole('menuitemradio',{name:'繁體中文'}).waitFor();
 const starts=await page.locator('.choice-menu-label').evaluateAll(nodes=>nodes.map(el=>el.getBoundingClientRect().x));
 assert.equal(starts.length,7);
 assert.ok(Math.max(...starts)-Math.min(...starts)<1,'all seven language labels should align');
 await page.keyboard.press('Escape');
 await page.locator('.choice-menu').waitFor({state:'hidden'});
 // A failed device enumeration retries the microphone while the independent model error remains visible.
 let downloadAttempted=false;
 await page.context().route('https://huggingface.co/**',route=>{downloadAttempted=true;return route.abort()});
 await page.evaluate(()=>{
   const original=navigator.mediaDevices.enumerateDevices.bind(navigator.mediaDevices);
   navigator.mediaDevices.enumerateDevices=async()=>{
     navigator.mediaDevices.enumerateDevices=original;
     throw new Error('Device list interrupted');
   };
 });
 await page.getByRole('button',{name:'语音输入',exact:true}).click();
 // Desktop and Web list local models, and only download after an explicit click.
 const model=page.locator('.speech-option').filter({hasText:'Whisper Tiny'});
 await model.getByRole('button',{name:'安装',exact:true}).click();
 await model.getByRole('alert').waitFor();
 assert.ok(downloadAttempted);
 const mic=page.locator('.voice-microphone');
 await mic.getByRole('alert').getByRole('button',{name:'重试'}).click();
 await mic.getByRole('alert').waitFor({state:'detached'});
 await model.getByText('安装失败，请重试。',{exact:true}).waitFor();
 await model.getByRole('button',{name:'重试',exact:true}).waitFor();
 // Invalid credentials must return to connection, never fall back to demo data.
 await page.evaluate(()=>sessionStorage.setItem('cala.mobile.deviceToken','invalid'));await page.reload();await page.getByRole('heading',{name:'配对设备'}).waitFor();assert.equal(await page.getByText('SHOULD NOT APPEAR').count(),0);
 console.log('PASS pairing, desktop Setup, mobile workspace, menus, archive undo, delegation navigation, draft recovery, Radar retries, microphone retry and revoked credentials. Screenshots: '+dir);
}finally{await electron?.close();await browser?.close();core.kill('SIGKILL');}})().catch(e=>{console.error(e);process.exitCode=1});
