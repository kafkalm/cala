// Check session side questions and message actions with an isolated Core, Electron and paired mobile Chrome.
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
  await phone.goto(base+'/app');
  await phone.locator('.intro-connect').tap();
  await phone.locator('form input').fill(invite.qr_payload.code);
  await phone.locator('.space-workspace').waitFor();
  await openWorkspace(phone, 'dark');
}

async function check(page,task,prompt,theme){
  const mobile=page===phone;
  const main=page.locator('.session-chat-pane');
  const input=main.locator('.session-compose textarea');
  const side=page.locator('.side-chat'),field=side.locator('textarea');
  const button=page.locator('[data-board-task="'+task+'"]').first();
  await button.click();
  const user=main.locator('.chat-user').first();
  const actions=user.locator('.message-actions');
  const time=actions.locator('time');
  await time.waitFor({state:'attached'});
  const events=(await api('events?task_id='+task)).events;
  assert.equal(await time.getAttribute('datetime'),events.find(e=>e.kind==='started').created_at);
  assert.equal(await actions.evaluate(el=>getComputedStyle(el).opacity),'0');
  const y=(await user.boundingBox()).y;
  if(mobile)await user.tap();else await user.hover();
  await page.waitForFunction(()=>getComputedStyle(document.querySelector('.message-actions')).opacity==='1');
  assert.equal((await user.boundingBox()).y,y);
  await shot(page,(mobile?'phone-time-':'desktop-time-')+theme);
  if(mobile){
    await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:base});
    await actions.locator('button').tap();
    await actions.locator('.lucide-check').waitFor();
    assert.equal(await page.evaluate(()=>navigator.clipboard.readText()),prompt);
    await input.fill('/side 为什么会重复发送？');
    await main.locator('.chat-send').tap();
  }else{
    await actions.locator('button').hover();
    assert.equal(await actions.evaluate(el=>getComputedStyle(el).opacity),'1');
    await input.fill('/si');
    await page.locator('.compose-suggestions [aria-selected=true]').filter({hasText:'/side'}).waitFor();
    await input.press('Enter');
    await field.waitFor();
    await field.fill('为什么会重复发送？');
    await field.press('Enter');
  }
  await side.locator('.chat-assistant').filter({hasText:'为什么会重复发送？'}).waitFor();
  const tabs=page.locator('.side-switch [role=tab]');
  const headings=mobile?tabs:page.locator('.side-heading strong');
  assert.deepEqual(await headings.allTextContents(),['主聊天','侧边聊天']);
  await field.fill('怎么验证？');
  if(mobile){
    await tabs.first().tap();
    await side.waitFor({state:'hidden'});
  }else{
    const left=await main.boundingBox(),right=await side.boundingBox();
    assert.ok(left.x+left.width<=right.x);
  }
  assert.equal(await input.inputValue(),'');
  await input.fill('再测一下弱网环境');
  if(mobile)await tabs.last().tap();
  assert.equal(await field.inputValue(),'怎么验证？');
  await pause(300);
  await shot(page,(mobile?'phone-side-':'desktop-side-')+theme);
  if(!mobile){
    await page.locator('.session-view-actions .lucide-panel-right').click();
    await page.locator('.session-tools').waitFor();
    await side.waitFor({state:'hidden'});
    await page.locator('.session-view-actions .lucide-git-branch').click();
    await side.waitFor();
    assert.equal(await field.inputValue(),'怎么验证？');
  }
  await field.press('Enter');
  await side.locator('.chat-assistant').nth(1).waitFor();
  await field.fill('hold');
  await field.press('Enter');
  await field.fill('下一句');
  await side.locator('.chat-stop').click();
  assert.equal(await field.inputValue(),'hold\n\n下一句');
  await field.fill('fail');
  await field.press('Enter');
  await side.locator('[role=alert]').waitFor();
  assert.equal(await field.inputValue(),'fail');
  if(!mobile){
    await side.locator('.side-heading button').first().click();
    await side.waitFor({state:'hidden'});
    await page.locator('.session-view-actions .lucide-git-branch').click();
    await side.waitFor();
    assert.equal(await field.inputValue(),'fail');
  }
  await page.locator(mobile?'.side-switch>.session-back':'.side-heading button:last-child').click();
  await side.waitFor({state:'detached'});
  assert.equal(await input.inputValue(),'再测一下弱网环境');
  assert.equal((await api('tasks/'+task)).status,'running');
  assert.ok(!JSON.stringify((await api('events?task_id='+task)).events).includes('为什么会重复发送'));
  await input.press('Enter');
  await main.locator('.chat-assistant').filter({hasText:'Steered: 再测一下弱网环境'}).waitFor();
  await page.emulateMedia({reducedMotion:'reduce'});
  await input.fill('/side');
  await input.press('Enter');
  await field.waitFor();
  assert.equal(await side.locator('.chat-user').count(),0);
  await field.fill('检查这段非常长的多行问题\n'.repeat(22));
  await field.press('Enter');
  await side.locator('.chat-assistant').waitFor();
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
