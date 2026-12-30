// Exercise Bot and CLI with a paired iOS client and a local protocol fixture.
const { chromium, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const fs = require('node:fs'),
  os = require('node:os'),
  path = require('node:path'),
  assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..'),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-bot-'));
const token = crypto.randomUUID(),
  listen = '127.0.0.1:' + (44000 + Math.floor(Math.random() * 9000)),
  base = 'http://' + listen;
const env = {
  ...process.env,
  CALA_LISTEN: listen,
  CALA_EXTENSION_SOURCE_DIR: path.join(dir, 'extensions'),
  CALA_DATA_DIR: path.join(dir, 'core'),
  CALA_TOKEN: token,
  CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
  CALA_TEST_BOT_THREAD: path.join(dir, 'thread'),
};
const pause = (n) => new Promise((r) => setTimeout(r, n));
let core, web, phone;
delete env.CALA_FEISHU_WORKER;
async function start() {
  core = spawn(path.join(root, 'target/debug/cala-core'), [], {
    cwd: root,
    env,
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(base + '/health', { headers: { Authorization: 'Bearer ' + token } })).ok) return;
    } catch {}
    await pause(100);
  }
  throw Error('Core unavailable');
}
async function api(route, body, status = 200) {
  const r = await fetch(base + '/v1/' + route, {
    method: body ? 'POST' : 'GET',
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
    body: body ? JSON.stringify(body) : undefined,
  });
  const result = await r.json();
  assert.equal(r.status, status, JSON.stringify(result));
  return result;
}
async function shot(p, name) {
  await pause(280);
  await p.screenshot({ scale: 'css', path: path.join(dir, name + '.png') });
}
async function panel(p) {
  await p.locator('.bot-trigger').click();
  await p.locator('.bot-sheet').waitFor();
}

async function checkRestart() {
  await api('bot/send', {
    id: crypto.randomUUID(),
    text: '新建 Cala Test，开个登录页 Topic，先让我选登录方式',
    agent: 'codex',
    provider_id: 'native-codex',
    space: 'personal',
  });
  for (let i = 0; i < 100; i++) {
    if ((await api('workspace/activity?tab=pending')).items.length) break;
    await pause(100);
  }
  const before = await api('workspace/activity?tab=pending');
  assert.equal(before.items.length, 1);
  const choice = { question_id: 'q1', option_ids: ['unknown'] };
  const action = { id: before.items[0].id, reply: { kind: 'question', answers: [choice] } };
  await api('bot/actions', action, 400);
  await new Promise((resolve) => {
    core.once('exit', resolve);
    core.kill('SIGKILL');
  });
  await start();
  assert.equal((await api('workspace/activity?tab=pending')).items[0].id, action.id);
  return { action, choice };
}
(async () => {
  console.log(dir);
  try {
    await start();
    const errors = [];
    const scenario = ['parallel', 'unread', 'schedules'].find(name => process.argv.includes('--' + name));
    const restart = scenario ? undefined : await checkRestart();
    web = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    phone = await web.newPage({ ...devices['iPhone 13'], deviceScaleFactor: 1, reducedMotion: 'reduce' });
    phone.setDefaultTimeout(8000);
    phone.on('pageerror', (e) => errors.push(e.message));
    phone.on('response', response => {
      if (response.url().includes('/bot/client-actions') && !response.ok()) {
        errors.push('Bot client action returned HTTP ' + response.status());
      }
    });
    const invite = await api('pairing/invites', { local_url: base });
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      localStorage.setItem('cala.workspace.theme', 'dark');
    });
    await require('./fixtures/ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await phone.locator('.bot-trigger').waitFor();
    if (scenario) {
      await require('./fixtures/bot_' + scenario + '.cjs')({ phone, api, shot, panel, pause });
      assert.deepEqual(errors, []);
      return;
    }
    const { action, choice } = restart;
    await shot(phone, 'phone');
    await panel(phone);
    await phone.locator('.bot-request label').first().tap();
    await shot(phone, 'selection');
    await phone.locator('.bot-request [type=submit]').tap();
    await phone.locator('.bot-linked-task').filter({ hasText: '登录页' }).waitFor();
    choice.option_ids = ['手机验证码'];
    const duplicate = await api('bot/actions', action);
    assert.deepEqual(duplicate.answer.answers[0].option_ids, ['邮箱验证码']);
    const snapshot = await api('snapshot');
    assert.equal(snapshot.topics.filter((t) => t.title === '登录页').length, 1);
    assert.equal(
      (await api('workspace/activity?tab=decisions')).items[0].topic,
      snapshot.topics.find((t) => t.title === '登录页').id,
    );
    await shot(phone, 'result');
    await phone.getByText('已创建登录页', { exact: true }).first().waitFor();
    assert.equal(await phone.locator('.bot-link, .bot-linked-task').filter({ hasText: '登录页' }).count(), 1);
    const input = phone.locator('.bot-compose textarea');
    await input.fill('多项');
    await phone.locator('.bot-compose .chat-send').tap();
    await phone.locator('.bot-request').waitFor();
    assert.equal(await phone.locator('.bot-request fieldset').count(), 4);
    await phone.locator('.bot-request .choice-picker button').first().click();
    await phone.getByRole('menuitemradio', { name: /Cala Test/ }).click();
    await phone.locator('.bot-request .choice-picker button').last().click();
    await phone.getByRole('menuitemradio', { name: /codex/i }).first().click();
    await phone.locator('.bot-request input[type=checkbox]').first().check();
    await phone.locator('.bot-request input[type=text]').fill('登录页');
    assert.ok(await phone.locator('.bot-request button[type=submit]').isEnabled());
    await shot(phone, 'multiple');
    await phone.locator('.bot-cancel').click();
    await phone.locator('.bot-request').waitFor({ state: 'detached' });
    assert.equal((await api('bot/watches')).pending, 0);
    await input.fill('去登录页');
    await phone.locator('.bot-compose .chat-send').tap();
    await phone.locator('.bot-sheet').waitFor({ state: 'hidden' });
    await phone.locator('[id^="topic-"][id*="' + snapshot.topics.find(t => t.title === '登录页').id + '"]').waitFor();
    await panel(phone);
    await phone.locator('[data-pane=search]').tap();
    const phoneSearch = phone.getByPlaceholder('搜索聊天记录');
    await phoneSearch.fill('登录');
    const phoneHits = phone.locator('.bot-record');
    await phoneHits.filter({ hasText: '去登录页' }).waitFor();
    assert.equal(await phoneHits.getByText('登录页', { exact: true }).count(), 0);
    await phoneSearch.fill('已创建登录页');
    await phoneHits.filter({ hasText: '去登录页' }).waitFor({ state: 'detached' });
    await phoneHits.filter({ hasText: '已创建登录页' }).waitFor();
    assert.equal(await phoneHits.filter({ hasText: '已创建登录页' }).locator('mark').innerText(), '已创建登录页');
    assert.equal(await phone.locator('.bot-tabs').count(), 0);
    await shot(phone, 'phone-chat-search');
    await phone.keyboard.press('Escape');
    await phone.locator('.ios-bot-panel').waitFor({ state: 'detached' });
    await phone.keyboard.press('Escape');
    await phone.locator('.bot-sheet').waitFor({ state: 'hidden' });
    await panel(phone);
    await phone.locator('.bot-compose textarea').fill('设置浅色');
    await phone.locator('.bot-compose .chat-send').tap();
    await phone.locator('.workspace-app[data-theme=light]').waitFor({timeout:20000});
    assert.deepEqual(errors, []);
    console.log('PASS iOS Bot, restart, late answer, compound form, search and theme');
  } catch (err) {
    if (phone && !phone.isClosed()) await shot(phone, 'ios-error');
    console.error(err);
    process.exitCode = 1;
  } finally {
    core?.kill('SIGKILL');
    await web?.close();
  }
})();
