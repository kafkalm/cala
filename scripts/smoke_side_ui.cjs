// Pair two separate browser contexts to an isolated Core, both running the Xcode iOS bundle.
const { chromium, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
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
    HOME: dir,
    CALA_LISTEN: '127.0.0.1:0',
    CALA_DATA_DIR: path.join(dir, 'core'),
    CALA_TOKEN: token,
    CODEX_HOME: path.join(dir,'codex'),
    CALA_TEST_VISUAL_DIR: path.join(dir,'codex','visualizations','2026','12','18'),
    CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, browser, phone, otherPhone;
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

async function connect() {
  const lines = require('node:readline').createInterface({input: core.stderr});
  for await (const line of lines) {
    const address = line.match(/listening on (\S+)/);
    if (address) {base = 'http://'+address[1]; break;}
  }
  assert.ok(base, 'Core failed to start');
  browser = await chromium.launch(process.env.CALA_CHROMIUM_BIN
    ? {executablePath:process.env.CALA_CHROMIUM_BIN} : {channel:'chrome'});
  phone = await pairPhone('dark');
  otherPhone = await pairPhone('light');
}

async function pairPhone(theme) {
  const page = await browser.newPage({...devices['iPhone 13'], locale:'zh-CN', deviceScaleFactor:1});
  page.on('pageerror',e=>{console.error(e);process.exitCode=1});
  const invite = await api('pairing/invites', {local_url:base});
  await require('./fixtures/ios.cjs').openIOS(page,base);
  await page.locator('.intro-connect').tap();
  await page.locator('form input').fill(JSON.stringify(invite.qr_payload));
  await page.locator('.space-workspace').waitFor();
  await openWorkspace(page,theme);
  return page;
}

async function startSession(title,prompt) {
  const {task}=await api('topics/start',{project_id:'inspiration',title,prompt,agent:'codex'});
  for(let i=0;i<100;i++){
    if((await api('tasks/'+task.id)).status==='completed'){
      await api('tasks/'+task.id+'/reply',{prompt:'hold'});
      return task.id;
    }
    await pause(50);
  }
  throw Error('Fixture session did not complete its first turn');
}

async function history(task) {
  return (await api('tasks/'+task+'/session/side/history')).turns;
}

// The phone's mesh snapshot qualifies the task UUID with its execution host.
function taskButton(page,task) {
  return page.locator('[data-board-task*="'+task+'"]').first();
}

async function checkSharedHistory() {
  const task=await startSession('会话历史迁移','hello');
  const open=async page=>{
    await taskButton(page,task).click();
    const main=page.locator('.session-chat-pane');
    await main.locator('.session-compose textarea').fill('/side');
    await main.locator('.chat-send').tap();
    await page.locator('.side-chat textarea').waitFor();
  };
  await open(phone);
  const draft='只留在这台手机上';
  const field=phone.locator('.side-chat textarea');
  await field.fill(draft);
  // Discover the real pairing/host-qualified key via the draft written by this device.
  const key=await phone.evaluate(draft=>Object.keys(localStorage)
    .find(k=>k.includes('.session.side.')&&k.endsWith('.draft')&&localStorage.getItem(k)===draft)
    ?.slice(0,-'.draft'.length),draft);
  assert.ok(key);
  const legacy=[{question:'旧问题',answer:'原来的回答',agent:'codex',
    sentAt:'2026-12-18T08:00:00Z',answeredAt:'2026-12-18T08:01:00Z'}];
  // Simulate a crash between a successful import and deleting the original local value.
  for(const imported of [1,0]){
    await phone.evaluate(({key,legacy})=>localStorage.setItem(key,JSON.stringify(legacy)),{key,legacy});
    await openWorkspace(phone,'dark');
    const [migrated]=await Promise.all([
      phone.waitForResponse(r=>r.url().endsWith('/session/side/history')&&r.request().method()==='POST'),
      open(phone),
    ]);
    assert.equal((await migrated.json()).imported,imported);
    await phone.waitForFunction(key=>localStorage.getItem(key)===null,key);
    assert.equal(await field.inputValue(),draft);
    const turns=await history(task);
    assert.equal(turns.length,1);
    assert.equal(turns[0].sent_at,legacy[0].sentAt);
    assert.equal(turns[0].answered_at,legacy[0].answeredAt);
  }

  await open(otherPhone);
  const side=otherPhone.locator('.side-chat');
  await side.locator('.chat-assistant').filter({hasText:legacy[0].answer}).waitFor();
  assert.equal(await side.locator('textarea').inputValue(),'');
  // The fixture echoes the last answer from Core's side context.
  await side.locator('textarea').fill('recall');
  const [asked]=await Promise.all([
    otherPhone.waitForRequest(r=>r.method()==='POST'&&r.url().includes('/session/side/')),
    side.locator('.chat-send').tap(),
  ]);
  assert.deepEqual(asked.postDataJSON(),{prompt:'recall'});
  await side.locator('.chat-assistant').nth(1).waitFor();
  assert.deepEqual((await history(task)).map(t=>[t.question,t.answer]),
    [['旧问题','原来的回答'],['recall','原来的回答']]);
  await phone.locator('.side-switch [role=tab]').first().tap();
  await phone.locator('.side-switch [role=tab]').last().tap();
  await phone.locator('.side-chat .chat-assistant').nth(1).filter({hasText:legacy[0].answer}).waitFor();
  assert.equal(await field.inputValue(),draft);
  console.log('PASS shared side history, local draft, idempotent legacy import and Core-provided context');
}

async function checkVisual(page,theme,prompt){
  await openWorkspace(page,theme);
  const task=await startSession('网络路径',prompt);
  await taskButton(page,task).click();
  const frame=page.frameLocator('.session-visual iframe');
  const result=frame.locator('output');
  const toggle=id=>frame.locator(id).tap();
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

async function resizeChanges(page){
  const divider=page.locator('.changes-divider');
  await divider.waitFor();
  await page.waitForFunction(()=>!document.querySelector('[data-session-motion]'));
  const box=await divider.boundingBox(),x=box.x+box.width/2,y=box.y+box.height/2;
  const height=async()=>(await page.locator('.session-explorer .session-changes').boundingBox()).height;
  const initial=await height();
  const client=await page.context().newCDPSession(page);
  const touch=(type,y)=>client.send('Input.dispatchTouchEvent',{type,touchPoints:y?[{x,y}]:[]});
  await touch('touchStart',y);
  await touch('touchMove',y-80);
  await touch('touchEnd');
  await client.detach();
  await pause(100);
  const dragged=await height();
  assert.ok(Math.abs(dragged-initial-80)<2,`dragged from ${initial} to ${dragged}`);
  await divider.press('ArrowDown');
  assert.ok(await height()<initial+79);
  await divider.dblclick();
  assert.ok(Math.abs(await height()-initial)<2);
}

async function check(page,task,prompt,theme){
  const main=page.locator('.session-chat-pane');
  const input=main.locator('.session-compose textarea');
  const side=page.locator('.side-chat'),field=side.locator('textarea');
  const sendSide=()=>side.locator('.chat-send').tap();
  const sendMain=()=>main.locator('.chat-send').tap();
  const button=taskButton(page,task);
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
  await shot(page,'phone-time-'+theme);
  const toggle=()=>duration.tap();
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
    await commands.last().tap();
    await processPanel.getByText('PASS reconnect').waitFor();
    await pause(1700); // A background refresh must not pull the open disclosure offscreen.
    assert.ok(Math.abs((await duration.boundingBox()).y-before)<2);
  }else assert.equal(await commands.count(),0);
  await shot(page,'phone-process-'+theme);
  await toggle();
  await processPanel.waitFor({state:'hidden'});
  assert.equal(await duration.getAttribute('aria-expanded'),'false');
  assert.equal(await actions.locator('button').count(),0);
  assert.equal(await reply.locator('.chat-markdown').evaluate(el=>getComputedStyle(el).userSelect),'text');
  assert.equal(await user.evaluate(el=>el.parentElement.nextElementSibling.firstElementChild.getBoundingClientRect().top-el.getBoundingClientRect().bottom),16);
  await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:base});
  const client=await page.context().newCDPSession(page);
  const box=await user.boundingBox();
  await client.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:box.x+box.width/2,y:box.y+box.height/2}]});
  const copy=page.locator('.message-menu').getByRole('menuitem',{name:'复制'});
  await copy.waitFor();
  await client.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
  await client.detach();
  await pause(180);
  await shot(page,'phone-copy-'+theme);
  await copy.tap();
  await actions.getByRole('status').waitFor();
  assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),prompt);
  await footer.getByRole('button',{name:'复制'}).tap();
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
  await side.locator('.chat-assistant').filter({hasText:'为什么会重复发送？'}).waitFor();
  const tabs=page.locator('.side-switch [role=tab]');
  assert.deepEqual(await tabs.allTextContents(),['主聊天','侧边聊天']);
  await field.fill('怎么验证？');
  await tabs.first().tap();
  await side.waitFor({state:'hidden'});
  assert.equal(await input.inputValue(),'保留草稿\n');
  await input.fill('再测一下弱网环境');
  await tabs.last().tap();
  assert.equal(await field.inputValue(),'怎么验证？');
  await pause(300);
  await shot(page,'phone-side-'+theme);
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
  assert.deepEqual((await history(task)).map(t=>t.question),['为什么会重复发送？\n','怎么验证？']);
  await page.locator('.side-switch>.session-back').tap();
  await side.waitFor({state:'detached'});
  assert.equal(await input.inputValue(),'再测一下弱网环境');
  assert.equal((await api('tasks/'+task)).status,'running');
  assert.ok(!JSON.stringify((await api('events?task_id='+task)).events).includes('为什么会重复发送'));
  await sendMain();
  await main.locator('.chat-assistant').filter({hasText:'Steered: 再测一下弱网环境'}).waitFor();
  await marks.nth(2).waitFor();
  assert.equal(await marks.count(),3);
  await marks.first().tap();
  await marks.first().and(main.locator('[aria-current]')).waitFor();
  await marks.first().press('End');
  await page.locator('.turn-preview').filter({hasText:'Steered: 再测一下弱网环境'}).waitFor();
  await page.keyboard.press('Escape');
  await page.locator('.turn-preview').waitFor({state:'hidden'});
  assert.ok(await main.isVisible());
  await page.keyboard.press('Enter');
  await marks.last().and(main.locator('[aria-current]')).waitFor();
  await page.getByRole('button',{name:'会话操作'}).tap();
  await page.getByRole('menuitem',{name:'打开工具'}).tap();
  await resizeChanges(page);
  await page.getByRole('button',{name:'会话操作'}).tap();
  await page.getByRole('menuitem',{name:'返回对话'}).tap();
  await page.emulateMedia({reducedMotion:'reduce'});
  await input.fill('/side');
  await sendMain();
  await field.waitFor();
  await side.locator('.chat-assistant').nth(1).waitFor();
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
    await checkSharedHistory();
    for(const theme of ['dark','light']){
      await openWorkspace(phone,theme);
      const prompt=theme==='dark'?'检查断线重连后消息是否重复发送。':'请检查 **断线重连** 后消息是否重复发送。';
      const task=await startSession('修复重复发送',prompt);
      await check(phone,task,prompt,theme);
    }
    await checkVisual(phone,'dark','切换网络，看看任务怎么发送');
    await checkVisual(otherPhone,'light','fixture-visual-reference');
    console.log('PASS: timestamp, copy, side chat, draft retention, failure, stop and main steering');
  }catch(e){
    for(const [p,n] of [[otherPhone,'other-phone'],[phone,'phone']])if(p)await shot(p,n+'-error').catch(()=>{});
    console.error(e);process.exitCode=1;
  }finally{
    await browser?.close();
    core.kill();
  }
})();
