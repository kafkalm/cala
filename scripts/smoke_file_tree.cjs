// Real Electron window and Core with an isolated checkout. Never touch the user's sessions.
const {_electron,chromium,devices}=require('../crates/cala-core/browser/node_modules/playwright-core');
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
let base,app,page,browser;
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
  if(process.argv.includes('--ios')){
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
    await page.locator('[data-board-task="'+task.id+'"]').first().click();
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
    return;
  }
  const profile=path.join(dir,'desktop');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
  app=await _electron.launch({executablePath:require('../desktop/node_modules/electron'),args:[path.join(root,'desktop'),'--user-data-dir='+profile],
    env:{HOME:process.env.HOME,PATH:process.env.PATH,TMPDIR:process.env.TMPDIR,CALA_DATA_DIR:dir,CALA_URL:base,CALA_TOKEN:token}});
  page=await app.firstWindow();
  page.setDefaultTimeout(5000);
  page.on('pageerror',e=>console.error('renderer',e.message.slice(0,200)));
  await page.waitForLoadState('domcontentloaded');
  if(process.argv.includes('--dark'))await page.emulateMedia({colorScheme:'dark',reducedMotion:'reduce'});
  await page.evaluate(()=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme',matchMedia('(prefers-color-scheme:dark)').matches?'dark':'light')});
  await page.reload();
  await page.locator('.space-workspace').waitFor();
  await page.getByText('File Review',{exact:true}).first().click();
  await page.locator('[data-board-task="'+task.id+'"]').first().click();
  const transcript=await page.locator('.session-chat-pane .session-transcript').elementHandle();
  const transitions=await page.locator('.session-layer').evaluateHandle(layer=>{
    let count=0;
    const observer=new MutationObserver(()=>count++);
    observer.observe(layer,{attributeFilter:['data-session-motion']});
    return ()=>{observer.disconnect();return count};
  });
  await page.locator('.session-expand').click();
  await page.locator('.session-page[data-tools-open=true][data-tools-mode=explorer]').waitFor();
  await page.locator('.files-row').first().waitFor();
  await page.locator('.files-heading .files-icon').last().click();
  await page.locator('.session-page[data-tools-open=false]').waitFor();
  await page.locator('.session-new-tool').click();
  await page.getByRole('menuitem',{name:'显示目录'}).click();
  await page.locator('.session-page[data-tools-open=true][data-tools-mode=explorer]').waitFor();
  const row=name=>page.locator('.files-row').filter({has:page.getByText(name,{exact:true})});
  const menu=name=>page.locator('[role=menuitem]').filter({has:page.getByText(name,{exact:true})});
  const action=async (file,label)=>{
    await row(file).click({button:'right'});
    if(process.env.CALA_TEST_SHOTS)await page.screenshot({path:'/tmp/lagoon2-menu.png',scale:'css'});
    await menu(label).click();
  };
  const enter=async name=>{
    const input=page.locator('.files-row input');
    await input.fill(name);await input.press('Enter');
    await row(name).waitFor();
  };
  const draft=page.locator('.compose-field textarea').first();
  await draft.fill('检查');
  await row('index.ts').waitFor();
  await page.waitForFunction(()=>!document.querySelector('[data-session-motion]'));
  const railDevice=page.locator('.topic-rail-foot-device');
  const fileDevice=page.locator('.files-checkout-device');
  const toggleRail=page.locator('.session-rail-toggle');
  if(!await railDevice.isVisible())await toggleRail.click();
  await railDevice.waitFor();
  await fileDevice.waitFor({state:'attached'});
  assert.equal(await fileDevice.isVisible(),false);
  await toggleRail.click();
  await fileDevice.waitFor();
  await toggleRail.click();
  await railDevice.waitFor();
  assert.equal(await fileDevice.isVisible(),false);
  await row('index.ts').click();
  await page.locator('.session-tool-tabs [aria-selected=true]').filter({hasText:'index.ts'}).waitFor();
  assert.equal(await transitions.evaluate(stop=>stop()),0,'resizing, toggling tools and opening files must leave the session live');
  await transitions.dispose();
  assert(await transcript.evaluate(node=>node.isConnected),'chat must remain mounted');
  await transcript.dispose();
  await row('index test.ts').click({modifiers:['ControlOrMeta']});
  await row('index.ts').dragTo(draft,{steps:12});
  await page.waitForFunction(()=>document.querySelector('.compose-field textarea').value.includes('@index.ts'));
  assert.equal(await draft.inputValue(),'检查 @index.ts @"index test.ts" ');
  console.log('multi-file drop passed');
  await row('docs').click();
  await action('docs','新建文件');
  await enter('draft.md');
  assert(fs.existsSync(path.join(checkout,'docs/draft.md')));
  await action('draft.md','重命名');
  await enter('renamed.md');
  await page.locator('.session-tool-tabs').getByText('renamed.md',{exact:true}).waitFor();
  console.log('create and rename passed');
  await action('renamed.md','移到废纸篓');
  await row('renamed.md').waitFor({state:'hidden'});
  assert(!fs.existsSync(path.join(checkout,'docs/renamed.md')));
  await page.locator('.files-notice button').first().click();
  await row('renamed.md').waitFor();
  assert(fs.existsSync(path.join(checkout,'docs/renamed.md')));
  console.log('trash and restore passed');
  await action('notes.md','创建副本');
  await row('notes copy.md').waitFor();
  assert.equal(fs.readFileSync(path.join(checkout,'docs/notes copy.md'),'utf8'),'# Review');
  await row('index.ts').dragTo(row("docs"),{steps:12});
  await row('index.ts').waitFor({state:'visible'});
  await pause(500);
  assert(fs.existsSync(path.join(checkout,'docs/index.ts')));
  console.log('copy and drag move passed');
  await action('docs','新建文件夹');
  await enter('nested');
  await action('notes copy.md','剪切');
  await action('nested','粘贴');
  await page.locator('.files-row[title$="/docs/nested/notes copy.md"]').waitFor();
  await action('nested','在终端中打开');
  await page.locator('.terminal-path bdi[title$="/docs/nested"]').waitFor();
  await action('nested','在文件夹中查找');
  const search=page.locator('.files-field input');
  await search.fill('Review');
  await page.locator('.files-row mark').waitFor();
  assert.equal(await page.locator('.files-row mark').count(),1);
  await search.press('Escape');
  await search.press('Escape');
  await row('notes.md').click();
  await page.keyboard.press('ArrowDown');
  assert.equal(await page.locator('.files-row:focus').count(),1);
  await row('notes.md').click();
  await page.keyboard.press('ControlOrMeta+d');
  await page.locator('.files-row[title$="/docs/notes copy.md"]').waitFor();
  console.log('folders, cut, paste, terminal, scoped search and keyboard passed');
  const inputFile=path.join(dir,'example image.png');
  const bytes=Buffer.from([0,1,2,255]);
  fs.writeFileSync(inputFile,bytes);
  const box=await row('docs').boundingBox();
  const cdp=await page.context().newCDPSession(page);
  for(const type of ['dragEnter','dragOver','drop'])await cdp.send('Input.dispatchDragEvent',{
    type,x:box.x+20,y:box.y+10,data:{items:[],files:[inputFile],dragOperationsMask:1},
  });
  await row('example image.png').waitFor();
  assert.deepEqual(fs.readFileSync(path.join(checkout,'docs/example image.png')),bytes);
  await row('notes.md').click();
  await row('example image.png').click({modifiers:['ControlOrMeta']});
  await action('notes.md','移到废纸篓');
  await row('notes.md').waitFor({state:'hidden'});
  await row('example image.png').waitFor({state:'hidden'});
  await page.locator('.files-notice button').first().click();
  await row('example image.png').waitFor();
  await row('notes.md').waitFor();
  console.log('external file drop, bulk trash and restore passed');
  fs.mkdirSync(path.join(checkout,'large'));
  for(let i=0;i<2000;i++)fs.writeFileSync(path.join(checkout,'large','file-'+String(i).padStart(4,'0')+'.ts'),'');
  await page.locator('.files-toolbar .files-icon').last().click();
  await row('large').click();
  await row('file-0000.ts').waitFor();
  await row('file-0000.ts').press('End');
  await page.locator('.files-row:focus').waitFor();
  assert(await page.locator('.files-row').count()<60);
  await page.locator('.files-heading .files-icon').first().click();
  await row('large').waitFor();
  assert.equal(await row('large').getAttribute('aria-expanded'),'false');
  console.log('virtualized 2000-file folder and collapse passed');
}
test().catch(async error=>{
  console.error(error);
  if(page){
    console.error((await page.locator('body').innerText()).slice(-800));
    await page.screenshot({path:'/tmp/lagoon2-error.png',scale:'css'}).catch(()=>{});
  }
  process.exitCode=1;
}).finally(async()=>{
  try{await browser?.close();await app?.close()}finally{
    core.kill();
    if(core.exitCode===null&&core.signalCode===null)await new Promise(done=>core.once('exit',done));
    fs.rmSync(dir,{recursive:true,force:true});
  }
});
