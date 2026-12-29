// Check session side questions and message actions with an isolated Core, Electron and the paired iOS bundle.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const root = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-side-ui-'));
const token = randomUUID();
const core = spawn(path.join(root, 'target/debug/cala-core'), [], {
  cwd: root,
  env: {
    ...process.env,
    CALA_LISTEN: '127.0.0.1:0',
    CALA_DATA_DIR: path.join(dir, 'core'),
    CALA_TOKEN: token,
    CODEX_HOME: path.join(dir,'codex'),
    CALA_TEST_VISUAL_DIR: path.join(dir,'codex','visualizations','2026','12','18'),
    CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, electron, browser, desktop, phone;
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const shot = async (target, name) => target.screenshot({path: path.join(dir, name+'.png'), scale: 'css', timeout: 3000});

async function api(route, body, method = body ? 'POST' : 'GET') {
  const response = await fetch(base+'/v1/'+route, {
    method,
    headers: {Authorization:'Bearer '+token, 'Content-Type':'application/json'},
    body: JSON.stringify(body),
  });
  if (!response.ok) throw Error(await response.text());
  return response.json();
}

async function openWorkspace(page, theme) {
  page.setDefaultTimeout(10000);
  await page.evaluate(theme => {
    localStorage.setItem('cala.workspace.locale','zh-CN');
    localStorage.setItem('cala.workspace.theme',theme);
  }, theme);
  await page.reload();
  await page.locator('.space-workspace').waitFor();
  if (page === desktop) {
    await page.getByText('灵感', {exact:true}).first().click();
  } else {
    // iOS restores the last open session when reloading to change theme.
    const back = page.locator('.mobile-session-heading .session-back').first();
    if (await back.isVisible()) {
      await back.tap();
      await back.waitFor({state:'hidden'});
    }
    if (!await page.locator('.cala-mobile-create').count()) {
      await page.getByText('项目', {exact:true}).last().click();
      await page.locator('.mobile-project').first().click();
    }
    await page.locator('.mobile-stages button[data-stage="EXECUTING"]').click();
  }
}

async function connect() {
  const lines = require('node:readline').createInterface({input: core.stderr});
  for await (const line of lines) {
    const address = line.match(/listening on (\S+)/);
    if (address) {base = 'http://'+address[1]; break;}
  }
  assert.ok(base, 'Core failed to start');
  const profile = path.join(dir,'desktop');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
  electron = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args:[path.join(root,'desktop'),'--user-data-dir='+profile],
    env:{...process.env, CALA_URL:base, CALA_TOKEN:token},
  });
  desktop = await electron.firstWindow();
  await desktop.waitForLoadState('domcontentloaded');
  await openWorkspace(desktop, 'light');
  browser = await chromium.launch({channel:'chrome'});
  phone = await browser.newPage({...devices['iPhone 13'], deviceScaleFactor:1});
  const invite = await api('pairing/invites', {local_url:base});
  await require('./fixtures/ios.cjs').openIOS(phone,base);
  await phone.locator('.intro-connect').tap();
  await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
  await phone.locator('.space-workspace').waitFor();
  await openWorkspace(phone, 'dark');
}

async function checkVisual(page,theme){
  await openWorkspace(page,theme);
  const prompt=page===phone?'切换网络，看看任务怎么发送':'fixture-visual-reference';
  const {task}=await api('topics/start',{project_id:'inspiration',title:'网络路径',prompt,agent:'codex'});
  for(let i=0;i<100&&(await api('tasks/'+task.id)).status!=='completed';i++)await pause(50);
  await api('tasks/'+task.id+'/reply',{prompt:'hold'});
  await page.locator('[data-board-task="'+task.id+'"]').first().click();
  if(page===desktop)await page.locator('.session-expand').click();
  const frame=page.frameLocator('.session-visual iframe');
  const result=frame.locator('output');
  const toggle=id=>page===phone?frame.locator(id).tap():frame.locator(id).click();
  assert.match(await result.textContent(),/草稿/);
  await toggle('#relay');
  assert.match(await result.textContent(),/转发/);
  await toggle('#direct');
  assert.match(await result.textContent(),/直发/);
  await toggle('#direct');
  assert.match(await result.textContent(),/转发/);
  assert.equal(await result.evaluate(()=>{
    try {void parent.document;return false} catch {return document.documentElement.scrollWidth<=innerWidth}
  }),true);
  await shot(page,'visual-'+theme);
}

async function resizeChanges(page,mobile){
  const divider=page.locator('.changes-divider');
  await divider.waitFor();
  await page.waitForFunction(()=>!document.querySelector('[data-session-motion]'));
  const box=await divider.boundingBox(),x=box.x+box.width/2,y=box.y+box.height/2;
  const height=async()=>(await page.locator('.session-explorer .session-changes').boundingBox()).height;
  const initial=await height();
  if(mobile){
    const client=await page.context().newCDPSession(page);
    const touch=(type,y)=>client.send('Input.dispatchTouchEvent',{type,touchPoints:y?[{x,y}]:[]});
    await touch('touchStart',y);
    await touch('touchMove',y-80);
    await touch('touchEnd');
    await client.detach();
  }else{
    await page.mouse.move(x,y);
    await page.mouse.down();
    await page.mouse.move(x,y-80,{steps:5});
    await page.mouse.up();
  }
  await pause(100);
  const dragged=await height();
  assert.ok(Math.abs(dragged-initial-80)<2,`dragged from ${initial} to ${dragged}`);
  await divider.press('ArrowDown');
  assert.ok(await height()<initial+79);
  await divider.dblclick();
  assert.ok(Math.abs(await height()-initial)<2);
}

async function check(page,task,prompt,theme){
  const mobile=page===phone;
  const main=page.locator('.session-chat-pane');
  const input=main.locator('.session-compose textarea');
  const side=page.locator('.side-chat'),field=side.locator('textarea');
  const sendSide=()=>mobile?side.locator('.chat-send').tap():field.press('Enter');
  const sendMain=()=>mobile?main.locator('.chat-send').tap():input.press('Enter');
  const button=page.locator('[data-board-task="'+task+'"]').first();
  await button.click();
  const marks=main.locator('.turn-navigator button');
  const user=main.locator('.chat-user').first();
  const actions=user.locator('.message-actions');
  const time=actions.locator('time');
  await time.waitFor({state:'attached'});
  const events=(await api('events?task_id='+task)).events;
  assert.equal(await time.getAttribute('datetime'),events.find(e=>e.kind==='started').created_at);
  const reply=main.locator('.chat-assistant').first();
  const footer=reply.locator('.message-actions');
  await footer.locator('time').waitFor();
  const duration=reply.locator('.chat-duration');
  await duration.waitFor();
  assert.equal(await footer.locator('time').getAttribute('datetime'),events.findLast(e=>e.payload.params?.item?.type==='agentMessage').created_at);
  for(const row of [actions,footer])assert.equal(await row.evaluate(el=>getComputedStyle(el).opacity),'1');
  await page.waitForFunction(()=>!document.querySelector('[data-session-motion]'));
  await user.scrollIntoViewIfNeeded();
  await shot(page,(mobile?'phone-time-':'desktop-time-')+theme);
  const toggle=()=>mobile?duration.tap():duration.press('Enter');
  const processPanel=reply.locator('.turn-process');
  assert.equal(await duration.getAttribute('aria-expanded'),'false');
  assert.equal(await main.locator('.activity-group').count(),0);
  const before=(await duration.boundingBox()).y;
  await toggle();
  await processPanel.waitFor();
  assert.equal(await duration.getAttribute('aria-expanded'),'true');
  assert.deepEqual(await processPanel.locator('time').evaluateAll(nodes=>nodes.map(n=>n.dateTime)),
    events.filter(e=>['started','completed'].includes(e.kind)).slice(0,2).map(e=>e.created_at));
  const commands=processPanel.locator('summary');
  if(!prompt.includes('**')){
    assert.deepEqual(await commands.allTextContents(),['运行 rg reconnect src','运行 npm test -- reconnect']);
    if(mobile)await commands.last().tap();else await commands.last().click();
    await processPanel.getByText('PASS reconnect').waitFor();
    await pause(1700); // A background refresh must not pull the open disclosure offscreen.
    assert.ok(Math.abs((await duration.boundingBox()).y-before)<2);
  }else assert.equal(await commands.count(),0);
  await shot(page,(mobile?'phone-process-':'desktop-process-')+theme);
  await toggle();
  await processPanel.waitFor({state:'hidden'});
  assert.equal(await duration.getAttribute('aria-expanded'),'false');
  if(mobile){
    assert.equal(await actions.locator('button').count(),0);
    assert.equal(await reply.locator('.chat-markdown').evaluate(el=>getComputedStyle(el).userSelect),'text');
    assert.equal(await user.evaluate(el=>el.parentElement.nextElementSibling.firstElementChild.getBoundingClientRect().top-el.getBoundingClientRect().bottom),16);
    await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:base});
    const client=await page.context().newCDPSession(page);
    const box=await user.boundingBox();
    await client.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:box.x+box.width/2,y:box.y+box.height/2}]});
    const copy=page.locator('.message-menu [role=menuitem]');
    await copy.waitFor();
    await client.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await client.detach();
    await pause(180);
    await shot(page,'phone-copy-'+theme);
    await copy.tap();
    await actions.getByRole('status').waitFor();
    assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),prompt);
    await footer.locator('button').tap();
    await footer.locator('.lucide-check').waitFor();
    assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),'Fixture completed');
    await input.fill('保留草稿');
    await input.press('Enter');
    assert.equal(await input.inputValue(),'保留草稿\n');
    await page.getByRole('button',{name:'会话操作'}).tap();
    await page.getByRole('menuitem',{name:'侧边聊天'}).tap();
    await field.fill('为什么会重复发送？');
    await field.press('Enter');
    assert.equal(await field.inputValue(),'为什么会重复发送？\n');
    await sendSide();
  }else{
    await user.hover();
    await actions.locator('button').click();
    await actions.locator('.lucide-check').waitFor();
    await input.fill('/si');
    await page.locator('.compose-suggestions [aria-selected=true]').filter({hasText:'/side'}).waitFor();
    await sendMain();
    await field.waitFor();
    await field.fill('为什么会重复发送？');
    await sendSide();
  }
  await side.locator('.chat-assistant').filter({hasText:'为什么会重复发送？'}).waitFor();
  const tabs=page.locator('.side-switch [role=tab]');
  if(mobile)assert.deepEqual(await tabs.allTextContents(),['主聊天','侧边聊天']);
  else assert.equal(await page.locator('.session-tool-tabs [aria-selected=true]').textContent(),'侧边聊天');
  await field.fill('怎么验证？');
  if(mobile){
    await tabs.first().tap();
    await side.waitFor({state:'hidden'});
  }else{
    const left=await main.boundingBox(),right=await side.boundingBox();
    assert.ok(left.x+left.width<=right.x);
  }
  assert.equal(await input.inputValue(),mobile?'保留草稿\n':'');
  await input.fill('再测一下弱网环境');
  if(mobile)await tabs.last().tap();
  assert.equal(await field.inputValue(),'怎么验证？');
  await pause(300);
  await shot(page,(mobile?'phone-side-':'desktop-side-')+theme);
  if(!mobile){
    await page.locator('.session-new-tool').click();
    await page.getByRole('menuitem',{name:'收起工具区'}).click();
    await side.waitFor({state:'hidden'});
    await page.locator('.session-new-tool').click();
    await page.getByRole('menuitem',{name:'显示工具区'}).click();
    await side.waitFor();
    assert.equal(await field.inputValue(),'怎么验证？');
  }
  await sendSide();
  await side.locator('.chat-assistant').nth(1).waitFor();
  await field.fill('hold');
  await sendSide();
  await field.fill('下一句');
  await side.locator('.chat-stop').click();
  assert.equal(await field.inputValue(),'hold\n\n下一句');
  await field.fill('fail');
  await sendSide();
  await side.locator('[role=alert]').waitFor();
  assert.equal(await field.inputValue(),'fail');
  if(!mobile){
    await page.getByRole('button',{name:'新建工具标签'}).click();
    await page.getByRole('menuitem',{name:'侧边聊天'}).click();
    assert.equal(await page.locator('.session-tool-tabs .tool-tab').count(),1);
    await page.locator('.session-tool-tabs .tool-tab-close').click();
  }else await page.locator('.side-switch>.session-back').click();
  await side.waitFor({state:'detached'});
  assert.equal(await input.inputValue(),'再测一下弱网环境');
  assert.equal((await api('tasks/'+task)).status,'running');
  assert.ok(!JSON.stringify((await api('events?task_id='+task)).events).includes('为什么会重复发送'));
  await sendMain();
  await main.locator('.chat-assistant').filter({hasText:'Steered: 再测一下弱网环境'}).waitFor();
  await marks.nth(2).waitFor();
  assert.equal(await marks.count(),3);
  if(mobile)await marks.first().tap();
  else{
    await marks.first().hover();
    await page.locator('.turn-preview').filter({hasText:prompt}).waitFor();
    await marks.first().click();
  }
  await marks.first().and(main.locator('[aria-current]')).waitFor();
  await marks.first().press('End');
  await page.locator('.turn-preview').filter({hasText:'Steered: 再测一下弱网环境'}).waitFor();
  await page.keyboard.press('Escape');
  await page.locator('.turn-preview').waitFor({state:'hidden'});
  assert.ok(await main.isVisible());
  await page.keyboard.press('Enter');
  await marks.last().and(main.locator('[aria-current]')).waitFor();
  if(mobile){
    await page.getByRole('button',{name:'会话操作'}).tap();
    await page.getByRole('menuitem',{name:'打开工具'}).tap();
    await resizeChanges(page,true);
    await page.getByRole('button',{name:'会话操作'}).tap();
    await page.getByRole('menuitem',{name:'返回对话'}).tap();
  }else{
    await page.getByRole('button',{name:'显示工具区'}).click();
    await resizeChanges(page,false);
    await page.locator('.session-toolbar > .session-back').first().click();
    await button.click();
    await input.waitFor();
  }
  await page.emulateMedia({reducedMotion:'reduce'});
  await input.fill('/side');
  await sendMain();
  await field.waitFor();
  assert.equal(await side.locator('.chat-user').count(),2);
  assert.equal(await field.inputValue(),'fail');
  await field.fill('检查这段非常长的多行问题\n'.repeat(22));
  await sendSide();
  await side.locator('.chat-assistant').nth(2).waitFor();
  assert.equal(await side.evaluate(el=>el.scrollWidth<=el.clientWidth),true);
}
(async()=>{
  console.log(dir);
  try{
    await connect();
    for(const page of [desktop,phone]){
      page.on('pageerror',e=>{console.error(e);process.exitCode=1});
      const themes=page===desktop?['light','dark']:['dark','light'];
      for(const theme of themes){
        if(theme!==themes[0])await openWorkspace(page,theme);
        const prompt=theme===themes[0]?'检查断线重连后消息是否重复发送。':'请检查 **断线重连** 后消息是否重复发送。';
        const {task}=await api('topics/start',{project_id:'inspiration',title:'修复重复发送',prompt,agent:'codex'});
        for(let i=0;i<100&&(await api('tasks/'+task.id)).status!=='completed';i++)await pause(50);
        await api('tasks/'+task.id+'/reply',{prompt:'hold'});
        await check(page,task.id,prompt,theme);
      }
      await checkVisual(page,themes[0]);
    }
    console.log('PASS: timestamp, copy, side chat, draft retention, failure, stop and main steering');
  }catch(e){
    for(const [p,n] of [[desktop,'desktop'],[phone,'phone']])if(p)await shot(p,n+'-error').catch(()=>{});
    console.error(e);process.exitCode=1;
  }finally{
    await browser?.close();
    await electron?.close();
    core.kill();
  }
})();
