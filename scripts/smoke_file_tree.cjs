// Check file browsing and previews with the iOS bundle and an isolated Core.
const {chromium,devices}=require('../crates/cala-core/browser/node_modules/playwright-core');
const {spawn}=require('node:child_process');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {randomUUID}=require('node:crypto');
const root=path.resolve(__dirname,'..');
const dir=fs.mkdtempSync(path.join(require('node:os').tmpdir(),'cala-files-'));
const token=randomUUID();
const core=spawn(path.join(root,'target/debug/cala-core'),[],{
  env:{PATH:process.env.PATH,HOME:process.env.HOME,CALA_LISTEN:'127.0.0.1:0',CALA_DATA_DIR:dir,CALA_TOKEN:token,
    CODEX_HOME:path.join(dir,'codex'),CALA_CODEX_BIN:path.join(root,'scripts/fixtures/codex.py')},
  stdio:['ignore','ignore','pipe'],
});
let base,page,browser;
const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function api(route,body,method=body?'POST':'GET'){
  const r=await fetch(base+'/v1/'+route,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:JSON.stringify(body)});
  if(!r.ok)throw Error(await r.text());
  return r.json();
}
async function test(){
  for await(const line of require('node:readline').createInterface({input:core.stderr})){
    const m=line.match(/listening on (\S+)/);
    if(m){base='http://'+m[1];break}
  }
  const project=path.join(dir,'project');
  fs.mkdirSync(path.join(project,'docs'),{recursive:true});
  fs.writeFileSync(path.join(project,'docs','notes.md'),'# Review');
  fs.writeFileSync(path.join(project,'index.ts'),'let x=42;');
  fs.writeFileSync(path.join(project,'index test.ts'),'let y=10;');
  const {id}=await api('projects',{name:'File Review',workdir:project});
  const {task}=await api('topics/start',{project_id:id,title:'Review',prompt:'Review files',agent:'codex'});
  for(let i=0;i<100&&(await api('tasks/'+task.id)).status!=='completed';i++)await pause(50);
  const route='tasks/'+task.id+'/files';
  const checkout=(await api(route)).root.path;
  assert(checkout.startsWith(fs.realpathSync(dir)));
  browser=await chromium.launch({channel:'chrome'});
  page=await browser.newPage({...devices['iPhone 13'],deviceScaleFactor:1,locale:'zh-CN',colorScheme:'dark'});
  page.setDefaultTimeout(6000);
  const invite=await api('pairing/invites',{local_url:base});
  await require('./fixtures/ios.cjs').openIOS(page,base);
  await page.locator('.intro-connect').tap();
  await page.locator('form input').fill(JSON.stringify(invite.qr_payload));
  await page.locator('.space-workspace').waitFor();
  // Pairing and the workspace briefly coexist while the confirmation exits.
  await page.locator('.mobile-intro').waitFor({state:'detached'});
  if(!await page.locator('.cala-mobile-create').count()){
    await page.getByText('项目',{exact:true}).last().click();
    await page.locator('.mobile-project').filter({hasText:'File Review'}).first().click();
  }
  await page.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await page.locator('[data-board-task*="'+task.id+'"]').first().click();
  await page.locator('.chat-assistant').first().waitFor();
  await page.waitForFunction(()=>!document.querySelector('[data-session-motion]'));
  page.on('pageerror',e=>console.error(e.message.slice(0,200)));
  await page.getByRole('button',{name:'会话操作'}).tap();
  await page.getByRole('menuitem',{name:'打开工具'}).tap();
  const row=page.locator('.files-row').filter({hasText:'index.ts'});
  await row.waitFor();
  assert.equal(await row.getAttribute('draggable'),'false');
  assert.equal(await page.locator('.files-heading button').count(),2);
  await row.tap();
  await page.locator('.session-source').waitFor();
  assert.equal(await page.locator('.session-tools button[aria-label="编辑"]').count(),0);
  console.log('paired iOS bundle: file browsing and read-only preview passed');
}
test().catch(async error=>{
  console.error(error);
  if(page){
    console.error((await page.locator('body').innerText()).slice(-800));
    await page.screenshot({path:path.join(dir,'error.png'),scale:'css'}).catch(()=>{});
  }
  process.exitCode=1;
}).finally(async()=>{
  try{await browser?.close()}finally{
    core.kill();
    if(core.exitCode===null&&core.signalCode===null)await new Promise(done=>core.once('exit',done));
    fs.rmSync(dir,{recursive:true,force:true});
  }
});
