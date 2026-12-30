// Pair two isolated Cores via a short code issued in the iOS bundle.
const {chromium}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..'),dir=fs.mkdtempSync(path.join(os.tmpdir(),'cala-remote-ui-')),token='cala-remote-ui-token-0000000000000',children=[];
const out=dir;console.log(out);
const pair=process.env.CALA_PAIR_URL??'http://127.0.0.1:8799';
async function start(name,port){const base='http://127.0.0.1:'+port;const child=spawn(path.join(root,'target/debug/cala-core'),[],{cwd:root,env:{...process.env,CALA_LISTEN:'127.0.0.1:'+port,CALA_DATA_DIR:path.join(dir,name),CALA_TOKEN:token,CALA_PAIR_URL:pair,CALA_DEVICE_NAME:name},stdio:['ignore','ignore','inherit']});children.push(child);for(let i=0;i<100;i++){try{if((await fetch(base+'/health',{headers:{Authorization:'Bearer '+token}})).ok)return base}catch{}await new Promise(r=>setTimeout(r,100))}throw Error('Core unavailable')}
async function api(base,route,body,method=body?'POST':'GET'){const r=await fetch(base+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body===undefined?undefined:JSON.stringify(body)});const data=await r.json();assert.ok(r.ok,JSON.stringify(data));return data}
async function checkControlFlow(page, reduced=false){
 const help=page.locator('.mesh-help');
 await help.locator('.pair-flow').last().waitFor();
 assert.deepEqual(await help.locator('.pair-flow').evaluateAll(scenes=>scenes.map(scene=>scene.querySelectorAll('.pair-link').length)),[4,1]);
 assert.ok(await help.evaluate(el=>el.scrollWidth<=el.clientWidth));
 const signal=help.locator('.pair-signal').first();
 if(reduced){
   assert.equal(await signal.evaluate(el=>getComputedStyle(el).animationName),'none');
   return;
 }
 await page.waitForFunction(()=>[...document.querySelectorAll('.mesh-help .pair-flow')].every(scene=>{
   const pulse=scene.querySelector('.pair-signal');
   const link=scene.querySelector('.pair-link').getBoundingClientRect();
   const dot=pulse.querySelector('circle:last-child').getBoundingClientRect();
   const progress=(dot.x+dot.width/2-link.x)/link.width;
   return progress>.3&&progress<.7&&Number(getComputedStyle(pulse).opacity)>.9;
 }));
}
(async()=>{let browser;try{
 const target=await start('Studio Mac',43941),controller=await start('Controller',43942);
 await api(target,'/v1/pairing/endpoints',{local_url:target},'PUT');await api(controller,'/v1/pairing/endpoints',{local_url:controller},'PUT');
 const workdir=path.join(dir,'cala-project');fs.mkdirSync(workdir);
 await api(target,'/v1/projects',{name:'Cala Test',workdir,space_id:'personal'});
 browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',headless:true});
 const phone=await browser.newPage({viewport:{width:390,height:844},locale:'zh-CN',hasTouch:true});
 phone.setDefaultTimeout(12000);
 const errors=[];
 phone.on('pageerror',e=>errors.push(e.message));
 await require('./fixtures/ios.cjs').openIOS(phone, target, pair);
 await phone.emulateMedia({colorScheme:'light'});
 await phone.evaluate(()=>localStorage.setItem('cala.workspace.locale','zh-CN'));
 await phone.reload();
 const initial=await api(target,'/v1/pairing/code?mesh=true',{});
 const connect=phone.getByRole('button',{name:'连接电脑',exact:true});
 const digits=phone.getByLabel('配对码',{exact:true});
 await connect.tap();
 await phone.waitForFunction(()=>document.activeElement?.getAttribute('aria-label')==='配对码');
 assert.equal(await phone.locator('.pair-heading .mesh-info').count(),0);
 await phone.getByRole('button',{name:'粘贴链接',exact:true}).waitFor();
 await phone.locator('.pair-sheet').evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
 for(let length=1;length<8;length++){
  const partial='0123456'.slice(0,length);
  for(let index=0;index<length;index++){
   await digits.fill(partial);
   const box=await phone.locator('.pairing-code-cell').nth(index).boundingBox();
   await phone.mouse.click(box.x+box.width/2,box.y+box.height/2);
   await phone.keyboard.type('9');
   const prefix=partial.slice(0,index),suffix=partial.slice(index+1);
   assert.equal(await digits.inputValue(),prefix+'9'+suffix);
   await phone.keyboard.press('Backspace');
   assert.equal(await digits.inputValue(),prefix+suffix);
  }
 }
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
 assert.equal(await phone.getByRole('button',{name:'复制链接'}).count(),0);
 const cells=phone.locator('.remote-code-display .pairing-code-cell');
 assert.equal(await cells.count(),8);
 assert.equal(await phone.locator('.remote-code-display input').count(),0);
 const progress=phone.getByRole('progressbar',{name:'剩余时间'});
 assert.equal(await progress.getAttribute('aria-valuemax'),'300');
 assert.ok(Number(await progress.getAttribute('aria-valuenow'))>0);
 assert.equal(await phone.locator('.pair-mode button[aria-pressed=true]').innerText(),'Cala Mesh');
 assert.equal((await api(target,'/v1/pairing/code')).mesh,true);
 assert.ok(await phone.locator('.remote-actions .settings-button').evaluateAll(nodes=>nodes.every(node=>node.clientHeight===44)));
 await phone.screenshot({path:path.join(out,'phone.png')});
 await phone.locator('.remote-connect .mesh-info').tap();
 await phone.locator('.mesh-help').getByText('Cala Mesh').waitFor();
 await checkControlFlow(phone);
 await phone.screenshot({path:path.join(out,'phone-info.png'),animations:'disabled'});
 await phone.locator('.remote-connect .mesh-info').tap();
 await phone.getByRole('button',{name:'单向操控',exact:true}).tap();
 await cells.first().waitFor();
 assert.equal((await api(target,'/v1/pairing/code')).mesh,false);
 await phone.screenshot({path:path.join(out,'phone-single.png'),animations:'disabled'});
 await phone.emulateMedia({colorScheme:'dark',reducedMotion:'reduce'});
 await phone.locator('.workspace-app[data-theme=dark]').waitFor();
 await phone.setViewportSize({width:320,height:667});
 await phone.locator('.remote-connect').screenshot({path:path.join(out,'phone-compact.png'),animations:'disabled'});
 await phone.locator('.remote-connect .mesh-info').tap();
 await checkControlFlow(phone,true);
 await phone.screenshot({path:path.join(out,'phone-help-dark.png')});
 await phone.locator('.remote-connect .mesh-info').tap();
 await phone.locator('.mesh-help').waitFor({state:'hidden'});
 assert.ok(await phone.locator('.remote-connect').evaluate(node=>node.scrollWidth<=node.clientWidth));
 await phone.setViewportSize({width:390,height:844});
 await phone.emulateMedia({colorScheme:'light',reducedMotion:'no-preference'});
 const code=(await phone.locator('.remote-code-display').innerText()).replace(/\D/g,'');
 assert.match(code,/^\d{8}$/);
 const invitation=await api(target,'/v1/pairing/code');
 assert.equal(invitation.code,code);
 assert.equal(invitation.link,null);
 assert.equal((await api(target,'/v1/pairing/code')).state,'active');
 const paired=await api(controller,'/v1/peers/code',{code});
 assert.equal((await api(target,'/v1/pairing/code')).state,'paired');
 const hardware=await api(controller,'/v1/hosts/'+paired.host_id+'/device/info');
 assert.equal(hardware.kind,(await api(target,'/v1/device/info')).kind);
 await phone.getByText('Controller 已连接').waitFor();
 await phone.screenshot({path:path.join(out,'paired.png')});
 await phone.close();
 assert.deepEqual(errors,[]);
 console.log('PASS iOS short-code pairing, editing, retry and device invitation',out);
}finally{await browser?.close();for(const child of children)child.kill('SIGTERM')}})().catch(e=>{console.error(e);process.exitCode=1});
