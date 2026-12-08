// Real Core + Chromium + Electron integration; no mocked API responses.
const {chromium,_electron}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-real-ui-')),base='http://127.0.0.1:43921',token='cala-real-ui-test-token-0000000000';
const core=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:43921',CALA_DATA_DIR:path.join(dir,'core'),CALA_TOKEN:token},stdio:['ignore','ignore','inherit']});
async function api(route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body?JSON.stringify(body):undefined});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
(async()=>{let browser,electron;try{
 for(let i=0;i<100;i++){try{const r=await fetch(base+'/app');if(r.ok)break}catch{}await new Promise(r=>setTimeout(r,100))}
 const invitation=await api('/v1/pairing/invites',{local_url:base});
 browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true});const page=await browser.newPage({viewport:{width:1180,height:860}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{if(!localStorage.getItem('cala.workspace.locale'))localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.preview.workspace.v4',JSON.stringify({spaces:[{id:'fake',name:'SHOULD NOT APPEAR'}]}))});
 await page.goto(base+'/app');await page.getByRole('heading',{name:'配对设备'}).waitFor();assert.equal(await page.getByText('SHOULD NOT APPEAR').count(),0);
 await page.getByLabel('邀请码',{exact:true}).fill(invitation.qr_payload.code);await page.getByRole('button',{name:'配对',exact:true}).click();
 await page.getByRole('heading',{name:'工具与 Agent'}).waitFor();await page.waitForFunction(()=>document.querySelectorAll('.setup-agent').length===6);assert.equal(await page.locator('.setup-error').count(),0);
 await page.emulateMedia({colorScheme:'light'});await page.waitForFunction(()=>document.querySelector('.setup-page')?.dataset.theme==='light');
 await page.emulateMedia({colorScheme:'dark'});await page.waitForFunction(()=>document.querySelector('.setup-page')?.dataset.theme==='dark');
 const theme=page.locator('.setup-aside-footer .theme-switch');await theme.click();assert.equal(await theme.getAttribute('aria-checked'),'false');assert.equal(await page.evaluate(()=>localStorage.getItem('cala.workspace.theme')),'light');
 await theme.press('Space');assert.equal(await theme.getAttribute('aria-checked'),'true');await page.reload();await page.getByRole('heading',{name:'工具与 Agent'}).waitFor();assert.equal(await page.locator('.setup-page').getAttribute('data-theme'),'dark');await page.screenshot({path:path.join(dir,'setup-theme.png')});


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
  for(const [label,locale,title] of [['한국어','ko','도구 및 Agent'],['日本語','ja','ツールと Agent'],['Español','es','Herramientas y Agent'],['Français','fr','Outils et Agent'],['English','en','Tools & agents'],['繁體中文','zh-TW','工具與 Agent'],['简体中文','zh-CN','工具与 Agent']]){
   await trigger.click();await p.getByRole('menuitemradio',{name:label,exact:true}).click();await p.getByRole('heading',{name:title,exact:true}).waitFor();assert.equal(await p.evaluate(()=>localStorage.getItem('cala.workspace.locale')),locale);
  }
  await p.locator('.theme-switch').click();await trigger.click();await p.getByRole('menuitemradio').first().waitFor();await p.waitForFunction(()=>getComputedStyle(document.querySelector('.language-map-popup')).opacity==='1');await p.screenshot({path:path.join(dir,prefix+'-map-light.png')});const outside=await p.getByRole('heading').first().boundingBox();await p.mouse.click(outside.x+5,outside.y+5);await p.waitForFunction(()=>document.querySelector('.language-map-trigger')?.getAttribute('aria-expanded')==='false');
 }
 await mapCheck(page,'browser');
 await page.locator('.language-map-trigger').click();await page.getByRole('menuitemradio',{name:'日本語',exact:true}).click();await page.reload();await page.getByRole('heading',{name:'ツールと Agent'}).waitFor();await page.locator('.language-map-trigger').click();await page.getByRole('menuitemradio',{name:'简体中文',exact:true}).click();

 await page.getByRole('button',{name:'继续',exact:true}).click();await page.getByRole('heading',{name:'模型来源',exact:true}).waitFor();await page.getByRole('button',{name:'添加 API'}).click();await page.getByRole('button',{name:/连接/}).click();await page.getByRole('menuitemradio',{name:'自定义 API'}).click();await page.getByLabel('接口地址').fill('https://example.invalid/v1');await page.getByRole('button',{name:'取消',exact:true}).click();await page.getByRole('button',{name:'进入工作区'}).click();
 const space=await page.evaluate(()=>window.calaSpaces('createSpace',{name:'真实链路验收',icon:'🌊'}));
 fs.mkdirSync(path.join(dir,'project'));
 const project=await page.evaluate(({space,dir})=>window.calaSpaces('project',{space_id:space.id,name:'真实项目',workdir:dir}),{space,dir:path.join(dir,'project')});
 const topic=await page.evaluate(p=>window.calaSpaces('topic',{project_id:p.id,title:'来自浏览器的真实 Topic'}),project);
 await page.evaluate(id=>localStorage.setItem('cala.mobile.'+sessionStorage.getItem('cala.mobile.browserScope')+'.cala.activeSpace',id),space.id);
 await page.reload();await page.getByText('真实链路验收',{exact:true}).first().waitFor();assert.ok((await api('/v1/workspace/spaces/'+space.id+'/snapshot')).topics.some(t=>t.id===topic.id));
 await page.screenshot({path:path.join(dir,'browser.png')});assert.deepEqual(errors,[]);
 electron=await _electron.launch({executablePath:path.join(root,'desktop/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron'),args:[path.join(root,'desktop'),'--user-data-dir='+path.join(dir,'electron')],env:{...process.env,CALA_URL:base,CALA_TOKEN:token}});
 const win=await electron.firstWindow();await win.waitForLoadState('domcontentloaded');await win.evaluate(id=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.activeSpace',id)},space.id);await win.reload();await win.getByRole('heading',{name:'工具与 Agent'}).waitFor();await win.locator('.setup-aside-footer .theme-switch').click();const savedTheme=await win.evaluate(()=>localStorage.getItem('cala.workspace.theme'));assert.equal(await win.locator('.setup-page').getAttribute('data-theme'),savedTheme);await mapCheck(win,'desktop');await win.getByRole('button',{name:'继续',exact:true}).click();await win.getByRole('heading',{name:'模型来源',exact:true}).waitFor();await win.getByRole('button',{name:'继续',exact:true}).click();await win.getByRole('button',{name:'进入工作区'}).click();await win.getByText('真实链路验收',{exact:true}).first().waitFor();
 const desktopSnapshot=await win.evaluate(id=>window.calaSpaces('snapshot',{id}),space.id);assert.ok(desktopSnapshot.topics.some(t=>t.id===topic.id));await win.screenshot({path:path.join(dir,'desktop.png')});
 // Invalid credentials must return to connection, never fall back to demo data.
 await page.evaluate(()=>sessionStorage.setItem('cala.mobile.deviceToken','invalid'));await page.reload();await page.getByRole('heading',{name:'配对设备'}).waitFor();assert.equal(await page.getByText('SHOULD NOT APPEAR').count(),0);
 console.log('PASS real pairing, Setup, shared menu, Core writes, reload, Electron shared data, invalid-token reconnect. Screenshots: '+dir);
}finally{await electron?.close();await browser?.close();core.kill('SIGKILL');}})().catch(e=>{console.error(e);process.exitCode=1});
