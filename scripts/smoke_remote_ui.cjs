// Real browser and Electron sessions against two running Cores and Cala Pair.
const {chromium,_electron}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-remote-ui-')),token='cala-remote-ui-token-0000000000000',children=[];
const out=dir;
const apps=[];
async function desktop(base,name,setup=true){
 const profile=path.join(dir,name);fs.mkdirSync(profile);
 if(setup)fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
 const app=await _electron.launch({executablePath:require('../desktop/node_modules/electron'),args:[path.join(root,'desktop'),'--user-data-dir='+profile],env:{...process.env,CALA_URL:base,CALA_TOKEN:token}});apps.push(app);
 await app.evaluate(({BrowserWindow})=>BrowserWindow.getAllWindows()[0].setSize(1440,960));
 const p=await app.firstWindow();await p.waitForLoadState('domcontentloaded');await p.evaluate(()=>localStorage.setItem('cala.workspace.locale','zh-CN'));await p.reload();p.setDefaultTimeout(10000);return p;
}
async function start(name,port){const base='http://127.0.0.1:'+port;const child=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:'+port,CALA_DATA_DIR:path.join(dir,name),CALA_TOKEN:token,CALA_PAIR_URL:process.env.CALA_PAIR_URL||'https://cala.now',CALA_DEVICE_NAME:name,CALA_APP_HTML:path.join(root,'docs/design/workspace/preview.html')},stdio:['ignore','ignore','inherit']});children.push(child);for(let i=0;i<100;i++){try{if((await fetch(base+'/app')).ok)return base}catch{}await new Promise(r=>setTimeout(r,100))}throw Error('Core unavailable')}
async function api(base,route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body===undefined?undefined:JSON.stringify(body)});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
async function checkDestinations(page,target){
 const space=await api(target,'/v1/spaces',{name:'Other space'});
 await api(target,'/v1/projects',{name:'Outside this space',space_id:space.id});
 await page.locator('.project-entry:has([aria-current=page]) .project-new-topic:visible').click();
 const dialog=page.locator('.topic-create-dialog');
 const pickers=dialog.locator('.topic-destination .agent-picker-trigger');
 await dialog.locator('textarea').fill('Keep this prompt');
 for(const name of ['本机','Studio Mac']){
   await pickers.first().click();
   await page.getByRole('menuitemradio',{name,exact:true}).click();
 }
 assert.ok((await pickers.last().innerText()).includes('Cala Remote'));
 await pickers.last().click();
 await page.getByRole('menuitemradio',{name:'Cala Remote',exact:true}).waitFor();
 assert.equal(await page.getByRole('menuitemradio',{name:'Outside this space'}).count(),0);
 await page.keyboard.press('Escape');
 assert.equal(await dialog.locator('textarea').inputValue(),'Keep this prompt');
 await dialog.getByRole('button',{name:'关闭',exact:true}).click();
}
(async()=>{let browser,electron;try{
 const target=await start('Studio Mac',43941),controller=await start('Controller',43942);
 await api(target,'/v1/pairing/endpoints',{local_url:target},'PUT');await api(controller,'/v1/pairing/endpoints',{local_url:controller},'PUT');
 const workdir=path.join(dir,'cala-project');fs.mkdirSync(workdir);
 await api(target,'/v1/projects',{name:'Cala Remote',workdir,space_id:'personal'});
 browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true});
 const page=await desktop(controller,'controller-ui'),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.getByRole('button',{name:'用户设置',exact:true}).click();await page.getByRole('button',{name:'设备',exact:true}).click();
 const map=page.locator('.ocean-scene'),localNode=map.locator(':scope > .island-node');
 const center=async locator=>{const box=await locator.boundingBox();return [box.x+box.width/2,box.y+box.height/2]};
 await localNode.waitFor();
 const [x,y]=await center(map),[nx,ny]=await center(localNode);
 assert.ok(Math.abs(x-nx)<1&&Math.abs(y-ny)<1,'The only device is centered');
 const header=page.locator('.device-page-heading');
 await header.getByRole('button',{name:'配对码',exact:true}).waitFor();
 assert.ok(await page.locator('.device-settings .settings-button').evaluateAll(nodes=>nodes.every(node=>getComputedStyle(node).fontWeight==='550')));
 const hostInfo=await api(controller,'/v1/device/info');assert.equal(hostInfo.platform,process.platform==='darwin'?'macos':process.platform);assert.ok(hostInfo.kind);await page.emulateMedia({reducedMotion:'reduce'});assert.equal(await page.locator('.ocean-wave-0').evaluate(el=>getComputedStyle(el).animationName),'none');await page.emulateMedia({reducedMotion:'no-preference'});
 const add=page.getByRole('button',{name:'添加设备',exact:true});await add.click();await page.getByRole('dialog',{name:'添加设备'}).waitFor();
 await page.waitForFunction(()=>document.activeElement?.classList.contains('remote-code-input'));
 assert.equal(await page.getByRole('switch',{name:'允许对方操控本机'}).isChecked(),false);assert.equal(await page.locator('.pairing-code-cell').count(),8);const codeInput=page.getByLabel('配对码',{exact:true});
 for(let length=1;length<8;length++){
  const digits='0123456'.slice(0,length);
  for(let index=0;index<length;index++){
   await codeInput.fill(digits);
   await page.locator('.pairing-code-cell').nth(index).click();
   await page.keyboard.type('9');
   const prefix=digits.slice(0,index),suffix=digits.slice(index+1);
   assert.equal(await codeInput.inputValue(),prefix+'9'+suffix);
   await page.keyboard.press('Backspace');
   assert.equal(await codeInput.inputValue(),prefix+suffix);
  }
 }
 await page.keyboard.press('Meta+A');await page.keyboard.press('Backspace');assert.equal(await codeInput.inputValue(),'');
 assert.equal(await page.getByRole('button',{name:'粘贴配对码'}).count(),0);
 await page.screenshot({path:path.join(out,'implemented-web-code.png')});
 await codeInput.fill('0123');
 const permission=page.getByRole('switch',{name:'允许对方操控本机'});
 await permission.focus();await page.keyboard.press('Space');assert.equal(await permission.isChecked(),true);
 await page.getByRole('button',{name:'通过 SSH 连接',exact:true}).click();await page.getByLabel('SSH 主机',{exact:true}).fill('user@server');await page.screenshot({path:path.join(out,'implemented-web-ssh.png')});await page.getByRole('button',{name:'使用配对码'}).click();
 await page.waitForFunction(()=>document.activeElement?.classList.contains('remote-code-input'));
 assert.equal(await codeInput.inputValue(),'0123');assert.equal(await permission.isChecked(),true);
 await page.keyboard.press('Escape');await page.getByRole('dialog').waitFor({state:'hidden'});await page.waitForFunction(()=>document.activeElement?.textContent?.trim()==='添加设备');await add.click();
 const phone=await browser.newPage({viewport:{width:390,height:844},locale:'zh-CN',hasTouch:true});
 phone.setDefaultTimeout(12000);
 await require('./fixtures/ios.cjs').openIOS(phone, target);
 await phone.evaluate(()=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme','light')});
 await phone.reload();
 const initial=await api(target,'/v1/pairing/code',{});
 const connect=phone.getByRole('button',{name:'连接电脑',exact:true});
 const digits=phone.getByLabel('配对码',{exact:true});
 await connect.tap();
 await phone.waitForFunction(()=>document.activeElement?.getAttribute('aria-label')==='配对码');
 await digits.fill('007');
 assert.equal(await phone.locator('.pair-scene .intro-island').evaluate(el=>getComputedStyle(el).opacity),'0');
 await phone.keyboard.press('Escape');
 await phone.getByRole('dialog').waitFor({state:'hidden'});
 await connect.tap();
 assert.equal(await digits.inputValue(),'007');
 await digits.fill('0000–0000');
 await phone.getByRole('alert').waitFor();
 assert.equal(await digits.inputValue(),'00000000');
 await phone.waitForFunction(()=>document.activeElement?.getAttribute('aria-label')==='配对码');
 await phone.getByRole('button',{name:'重新输入'}).tap();
 assert.equal(await digits.inputValue(),'');
 const link=await phone.context().newCDPSession(phone);
 await link.send('Network.enable');
 await link.send('Network.emulateNetworkConditions',{offline:false,latency:750,downloadThroughput:-1,uploadThroughput:-1});
 await digits.fill(initial.code.slice(0,4)+' '+initial.code.slice(4));
 await phone.getByRole('status').filter({hasText:'正在连接'}).waitFor();
 await phone.locator('.pair-sheet').waitFor({state:'detached'});
 await phone.waitForFunction(()=>{
  const island=document.querySelector('[data-phase=connecting] .intro-island');
  return island&&getComputedStyle(island).opacity==='1';
 });
 assert.equal(await digits.count(),0);
 assert.equal(await phone.locator('[data-keyboard-open]').count(),0);
 assert.equal(await phone.locator('.workspace-layout').count(),0);
 await phone.getByRole('status').filter({hasText:'已连接'}).waitFor();
 assert.equal(await digits.count(),0);
 await link.detach();
 await phone.locator('.mobile-intro').waitFor({state:'detached'});
 await phone.locator('.cala-mobile-dock button[title="项目"]').click();
 await phone.locator('.mobile-settings:visible').click();
 await phone.locator('.settings-advanced > summary').tap();
 const invite=phone.getByRole('button',{name:'邀请新设备'});
 await invite.click();
 await phone.getByRole('button',{name:'复制配对码'}).waitFor();
 const cells=phone.locator('.remote-code-display .pairing-code-cell');
 assert.equal(await cells.count(),8);
 assert.equal(await phone.locator('.remote-code-display input').count(),0);
 const progress=phone.getByRole('progressbar',{name:'剩余时间'});
 assert.equal(await progress.getAttribute('aria-valuemax'),'300');
 assert.ok(Number(await progress.getAttribute('aria-valuenow'))>0);
 await phone.screenshot({path:path.join(out,'phone.png')});
 const code=(await phone.locator('.remote-code-display').innerText()).replace(/\D/g,'');
 assert.match(code,/^\d{8}$/);
 await page.getByLabel('配对码',{exact:true}).fill(code);
 await phone.getByText('Controller 已连接').waitFor();
 await phone.screenshot({path:path.join(out,'paired.png')});
 await phone.close();
 await page.getByRole('dialog').waitFor({state:'hidden',timeout:45000});await page.locator('.device-node[aria-pressed=true]').filter({hasText:'Studio Mac'}).waitFor();const remoteInfo=await api(controller,'/v1/peers');const pairedId=remoteInfo.peers.find(p=>p.name==='Studio Mac').host_id;const hardware=await api(controller,'/v1/hosts/'+pairedId+'/device/info');assert.equal(hardware.kind,hostInfo.kind);await page.locator('.device-projects').getByRole('button',{name:/Cala Remote/}).waitFor();const projectRow=await page.locator('.device-projects .settings-project-item').first().boundingBox();assert.ok(projectRow.height>=56&&projectRow.height<=64);await page.screenshot({path:path.join(out,'implemented-web-projects.png')});
 await page.getByRole('button',{name:'邀请新设备'}).click();
 await page.getByRole('button',{name:'复制配对码'}).waitFor();
 await page.screenshot({path:path.join(out,'peer.png')});
 assert.equal((await api(target,'/v1/pairing/code')).state,'active');
 assert.equal((await api(controller,'/v1/pairing/code')).state,'inactive');
 await page.getByRole('button',{name:'取消配对'}).click();
 await page.getByRole('dialog').waitFor({state:'hidden'});
 assert.equal((await api(target,'/v1/pairing/code')).state,'inactive');
 // Deliver the previous host's failed Git check after the next host is already visible.
 await apps[0].evaluate(()=>{
   const original=globalThis.fetch;
   globalThis.fetch=function(url,init){
     if(String(url).endsWith('/git')){
       globalThis.fetch=original;
       return new Promise((_,reject)=>{globalThis.releaseGitCheck=()=>reject(new Error('Delayed fixture Git failure'))});
     }
     return original.call(this,url,init);
   };
 });
 await page.getByRole('button',{name:'重新检测'}).click();
 await page.locator('.device-git-row[aria-busy=true]').waitFor();
 await page.locator('.device-node').filter({hasText:'本机'}).click();
 await page.locator('.device-git-row[aria-busy=false]').waitFor();
 await apps[0].evaluate(()=>{globalThis.releaseGitCheck();delete globalThis.releaseGitCheck});
 await page.locator('.device-git-row').getByText(/已安装/).waitFor();
 assert.equal(await page.getByText('Delayed fixture Git failure',{exact:false}).count(),0);
 await page.locator('.device-map-branch button').filter({hasText:'Studio Mac'}).click();

 // On the target, an inbound grant is visible without reverse project access.
 const inbound=await desktop(target,'incoming-ui');await inbound.getByRole('button',{name:'用户设置',exact:true}).click();await inbound.getByRole('button',{name:'设备',exact:true}).click();
 await inbound.locator('.device-map-branch button').filter({hasText:'Controller'}).click();
 assert.ok(await inbound.getByRole('button',{name:'撤销对方访问'}).isVisible());
 assert.equal(await inbound.getByRole('button',{name:'打开远程文件夹'}).count(),0);
 assert.equal(await inbound.locator('.route-pulse[data-direction=incoming]').count(),2);
 const revokeRightInset=await inbound.getByRole('button',{name:'撤销对方访问'}).evaluate(button=>button.closest('header').getBoundingClientRect().right-button.getBoundingClientRect().right);
 assert.ok(Math.abs(revokeRightInset)<1,'Revoke access aligns with the detail header edge');
 await inbound.screenshot({path:path.join(out,'incoming-map.png')});
 const other=await start('家里的电脑 · 一个用于验证换行的长设备名称',43943);await api(other,'/v1/pairing/endpoints',{local_url:other},'PUT');const otherCode=await api(other,'/v1/pairing/code',{});assert.equal((await api(target,'/v1/peers')).peers.length,0);
 await add.click();await page.getByRole('switch',{name:'允许对方操控本机'}).click();await page.getByLabel('配对码',{exact:true}).fill(otherCode.code);await page.getByRole('dialog').waitFor({state:'hidden',timeout:45000});
 const reverse=(await api(other,'/v1/peers')).peers.find(p=>p.name==='Controller');assert.ok(reverse);
 assert.equal((await api(other,'/v1/hosts/'+reverse.host_id+'/device/info')).kind,hostInfo.kind);
 const grant=(await api(controller,'/v1/devices')).devices.find(d=>d.name==='家里的电脑 · 一个用于验证换行的长设备名称');assert.ok(grant);
 const mutualRoute=page.locator('.ocean-routes g[data-state=online]').filter({has:page.locator('[data-direction=incoming]')});
 await mutualRoute.locator('[data-direction=outgoing]').waitFor({state:'attached'});
 assert.equal(await mutualRoute.locator('.route-pulse circle').count(),10);
 await page.emulateMedia({reducedMotion:'reduce'});
 assert.equal(await mutualRoute.locator('.route-pulse').first().evaluate(el=>getComputedStyle(el).animationName),'none');
 await page.emulateMedia({reducedMotion:'no-preference'});
 assert.equal(await mutualRoute.locator('.route-pulse').first().evaluate(el=>getComputedStyle(el).animationName),'fiber-travel');
 await api(controller,'/v1/devices/'+grant.id,undefined,'DELETE');
 const forbidden=await fetch(other+'/v1/hosts/'+reverse.host_id+'/device/info',{headers:{Authorization:'Bearer '+token}});assert.ok(!forbidden.ok);
 await page.locator('.device-map-branch').filter({hasText:'Studio Mac'}).getByRole('button').click();children.at(-1).kill('SIGTERM');await page.getByRole('button',{name:'刷新设备',exact:true}).click();await page.locator('.device-map-branch[data-state=offline]').waitFor({timeout:45000});await page.screenshot({path:path.join(out,'implemented-web-map-offline.png')});
 const offlineNode=page.locator('.device-map-branch[data-state=offline] button');
 await offlineNode.click();
 await page.getByRole('button',{name:'解除对这台设备的配对',exact:true}).click();
 await page.getByRole('button',{name:/解除对这台设备的配对 ·/}).click();
 await offlineNode.waitFor({state:'detached'});
 assert.ok(!(await api(controller,'/v1/peers')).peers.some(peer=>peer.name.includes('家里的电脑')));
 await page.locator('.device-map-branch button').filter({hasText:'Studio Mac'}).click();
 await page.locator('.device-projects').getByRole('button',{name:/Cala Remote/}).click();await page.getByRole('dialog').waitFor({state:'hidden'});await page.setViewportSize({width:1180,height:860});
 const snapshot=await api(controller,'/v1/workspace/spaces/personal/snapshot');assert.ok(snapshot.projects.some(p=>p.name==='Cala Remote'));
 await checkDestinations(page,target);
 // New unauthenticated browser pairs with the code displayed by the host.
 const browserCode=await api(target,'/v1/pairing/code',{});
 const client=await browser.newPage();
 await client.goto(target+'/app');
 await client.getByLabel(/^(Pairing code|配对码)$/).fill(browserCode.code);
 await client.locator('.pairing-card button[type=submit]').click();
 await client.locator('.setup-page .setup-main').first().waitFor({timeout:45000});
 assert.equal(await client.locator('.ios-app').count(),0);
 await client.close();
 const win=await desktop(target,'target-ui');await win.getByRole('button',{name:'用户设置',exact:true}).click();await win.getByRole('button',{name:'设备',exact:true}).click();await win.locator('.device-page-heading').getByRole('button',{name:'配对码',exact:true}).click();await win.getByRole('button',{name:'复制配对码',exact:true}).waitFor({timeout:45000});await win.getByRole('button',{name:'复制配对码'}).click();await win.getByRole('button',{name:'已复制'}).waitFor();await win.getByRole('button',{name:'取消配对',exact:true}).click();await win.getByRole('dialog').waitFor({state:'hidden',timeout:45000});assert.equal((await api(target,'/v1/pairing/code')).state,'inactive');
 await win.getByRole('button',{name:'添加设备',exact:true}).click();await win.screenshot({path:path.join(out,'implemented-desktop-code.png')});await win.getByLabel('配对码',{exact:true}).fill('00000000');await win.getByRole('alert').waitFor({timeout:45000});assert.ok(await win.getByRole('alert').innerText());await win.screenshot({path:path.join(out,'implemented-desktop-error.png')});await win.keyboard.press('Escape');const desktopCode=await api(controller,'/v1/pairing/code',{});await win.getByRole('button',{name:'添加设备',exact:true}).click();await win.getByLabel('配对码',{exact:true}).fill(desktopCode.code);await win.getByRole('dialog').waitFor({state:'hidden',timeout:45000});await win.locator('.device-node[aria-pressed=true]').filter({hasText:'Controller'}).waitFor();await win.getByRole('button',{name:'打开远程文件夹',exact:true}).waitFor();await win.screenshot({path:path.join(out,'implemented-desktop-map.png')});
 const fresh=await desktop(controller,'setup-ui',false);
 await fresh.locator('.setup-main .setup-primary').waitFor();
 assert.equal(await fresh.getByRole('button',{name:'连接远程电脑'}).count(),0);
 await fresh.screenshot({path:path.join(out,'implemented-first-run.png')});
 assert.deepEqual(errors,[]);console.log('PASS real Web + Electron: short-code connect, project navigation, browser claim, target generation/cancellation, expired code, keyboard focus. Screenshots: '+out);
}finally{await Promise.all(apps.map(app=>app.close()));await browser?.close();for(const child of children)child.kill('SIGTERM')}})().catch(e=>{console.error(e);process.exitCode=1});
