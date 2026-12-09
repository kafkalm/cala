// Real browser and Electron sessions against two running Cores and Cala Pair.
const {chromium,_electron}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-remote-ui-')),token='cala-remote-ui-token-0000000000000',children=[];
const out=path.join(root,'docs/design/proposals/remote-flow');
async function start(name,port){const base='http://127.0.0.1:'+port;const child=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:'+port,CALA_DATA_DIR:path.join(dir,name),CALA_TOKEN:token,CALA_PAIR_URL:process.env.CALA_PAIR_URL||'https://cala.now',CALA_DEVICE_NAME:name,CALA_MOBILE_HTML:path.join(root,'docs/design/workspace/preview.html')},stdio:['ignore','ignore','inherit']});children.push(child);for(let i=0;i<100;i++){try{if((await fetch(base+'/app')).ok)return base}catch{}await new Promise(r=>setTimeout(r,100))}throw Error('Core unavailable')}
async function api(base,route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body===undefined?undefined:JSON.stringify(body)});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
(async()=>{let browser,electron;try{
 const target=await start('Studio Mac',43941),controller=await start('Controller',43942);
 await api(target,'/v1/pairing/endpoints',{local_url:target},'PUT');
 const workdir=path.join(dir,'cala-project');fs.mkdirSync(workdir);
 await api(target,'/v1/projects',{name:'Cala Remote',workdir,space_id:'personal'});
 browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true});
 const page=await browser.newPage({viewport:{width:1180,height:860}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(token=>{sessionStorage.setItem('cala.mobile.deviceToken',token);localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme','light');localStorage.setItem('cala.setup.complete','1')},token);
 await page.goto(controller+'/app');await page.getByRole('button',{name:'用户设置',exact:true}).click();await page.getByRole('button',{name:'设备',exact:true}).click();
 const add=page.getByRole('button',{name:'添加电脑',exact:true});await add.click();await page.getByRole('dialog',{name:'添加电脑'}).waitFor();
 assert.equal(await page.getByLabel('配对码',{exact:true}).evaluate(el=>el===document.activeElement),true);
 await page.screenshot({path:path.join(out,'implemented-web-code.png')});
 await page.getByRole('button',{name:'通过 SSH 连接',exact:true}).click();await page.getByLabel('SSH 主机',{exact:true}).fill('user@server');await page.screenshot({path:path.join(out,'implemented-web-ssh.png')});await page.getByRole('button',{name:'使用配对码'}).click();
 await page.keyboard.press('Escape');await page.getByRole('dialog').waitFor({state:'hidden'});await add.click();
 const code=await api(target,'/v1/pairing/code',{});await page.getByLabel('配对码',{exact:true}).fill(code.code.slice(0,4)+'-'+code.code.slice(4));await page.getByRole('button',{name:'连接',exact:true}).click();
 await page.getByRole('heading',{name:'打开项目',exact:true}).waitFor({timeout:45000});await page.getByRole('button',{name:/Cala Remote/}).waitFor();await page.screenshot({path:path.join(out,'implemented-web-projects.png')});
 await page.setViewportSize({width:390,height:780});await page.screenshot({path:path.join(out,'implemented-web-narrow.png')});const box=await page.getByRole('dialog').boundingBox();assert.ok(box.x>=0&&box.x+box.width<=390);
 await page.getByRole('button',{name:/Cala Remote/}).click();await page.getByRole('dialog').waitFor({state:'hidden'});await page.setViewportSize({width:1180,height:860});
 const snapshot=await api(controller,'/v1/workspace/spaces/personal/snapshot');assert.ok(snapshot.projects.some(p=>p.name==='Cala Remote'));
 // New unauthenticated browser pairs with the code displayed by the host.
 const browserCode=await api(target,'/v1/pairing/code',{});const client=await browser.newPage();await client.goto(target+'/mobile');await client.getByLabel(/^(Pairing code|配对码)$/).fill(browserCode.code);await client.getByRole('button',{name:/^(Pair|配对)$/}).click();await client.getByRole('heading',{name:/^(Pair device|配对设备)$/}).waitFor({state:'hidden',timeout:45000});await client.close();
 const userData=path.join(dir,'electron');fs.mkdirSync(userData);fs.writeFileSync(path.join(userData,'setup-complete-v1'),'');
 electron=await _electron.launch({executablePath:path.join(root,'desktop/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron'),args:[path.join(root,'desktop'),'--user-data-dir='+userData],env:{...process.env,CALA_URL:target,CALA_TOKEN:token}});
 const win=await electron.firstWindow();win.on('pageerror',e=>errors.push(e.message));await win.waitForLoadState('domcontentloaded');await win.evaluate(()=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme','dark')});await win.reload();await win.getByRole('button',{name:'用户设置',exact:true}).click();await win.getByRole('button',{name:'设备',exact:true}).click();await win.getByRole('button',{name:'允许其他设备连接',exact:true}).click();await win.getByRole('button',{name:'复制配对码',exact:true}).waitFor({timeout:45000});await win.screenshot({path:path.join(out,'implemented-desktop-allow.png')});await win.getByRole('button',{name:'取消配对',exact:true}).click();await win.getByRole('dialog').waitFor({state:'hidden',timeout:45000});assert.equal((await api(target,'/v1/pairing/code')).state,'inactive');
 await win.getByRole('button',{name:'添加电脑',exact:true}).click();await win.screenshot({path:path.join(out,'implemented-desktop-code.png')});await win.getByLabel('配对码',{exact:true}).fill('00000000');await win.getByRole('button',{name:'连接',exact:true}).click();await win.getByRole('alert').waitFor({timeout:45000});assert.ok(await win.getByRole('alert').innerText());await win.keyboard.press('Escape');
 // First-run Remote uses the same real dialog and can skip local tool setup.
 const fresh=await browser.newPage({viewport:{width:1180,height:860}});
 await fresh.addInitScript(token=>{sessionStorage.setItem('cala.mobile.deviceToken',token);localStorage.setItem('cala.workspace.locale','zh-CN')},token);
 await fresh.goto(controller+'/app#setup');await fresh.getByRole('button',{name:'连接远程电脑',exact:true}).click();await fresh.getByRole('dialog',{name:'添加电脑'}).waitFor();await fresh.screenshot({path:path.join(out,'implemented-first-run.png')});
 const firstCode=await api(target,'/v1/pairing/code',{});await fresh.getByLabel('配对码',{exact:true}).fill(firstCode.code);await fresh.getByRole('button',{name:'连接',exact:true}).click();await fresh.getByRole('button',{name:/Cala Remote/}).waitFor({timeout:45000});await fresh.getByRole('button',{name:/Cala Remote/}).click();await fresh.getByRole('dialog').waitFor({state:'hidden'});await fresh.getByRole('button',{name:'用户设置',exact:true}).waitFor();assert.equal(await fresh.evaluate(()=>localStorage.getItem('cala.setup.complete')),'1');await fresh.close();
 assert.deepEqual(errors,[]);console.log('PASS real Web + Electron: short-code connect, project navigation, browser claim, target generation/cancellation, expired code, keyboard focus, narrow layout. Screenshots: '+out);
}finally{await electron?.close();await browser?.close();for(const child of children)child.kill('SIGTERM')}})().catch(e=>{console.error(e);process.exitCode=1});
