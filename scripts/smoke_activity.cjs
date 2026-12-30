// Two paired iOS clients share completion receipts from one isolated Core.
const { chromium, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { setTimeout: pause } = require('node:timers/promises');
const root = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'cala-activity-'));

const token = randomUUID();
const core = spawn(path.join(root, 'target/debug/cala-core'), [], {
  cwd: dir,
  env: {
    ...process.env,
    CALA_LISTEN: '127.0.0.1:0',
    CALA_TOKEN: token,
    CALA_DATA_DIR: path.join(dir, 'core'),
    CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, browser, phone, otherPhone;
async function api(route, body, method = body ? 'POST' : 'GET') {
  const r = await fetch(base + '/v1/' + route, {
    method,
    body: JSON.stringify(body),
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
  });
  if (!r.ok) throw Error(route + ': ' + (await r.text()));
  return r.json();
}
async function until(check) {
  for (let i = 0; i < 120; i++) {
    if (await check()) return;
    await pause(100);
  }
  throw Error(String(check));
}
const start = async (title, prompt) =>
  (await api('topics/start', { project_id: 'inspiration', title, prompt })).task;
async function test() {
  for await (const line of require('node:readline').createInterface({ input: core.stderr })) {
    const address = line.match(/listening on (\S+)/);
    if (address) {
      base = 'http://' + address[1];
      break;
    }
  }
  assert.ok(base);
  const saved = { agent: 'codex', model: 'fixture-lead', reasoning_effort: 'low' };
  await api('bot/agent', { selection: saved }, 'PUT');
  const prompt = '切换网络，看看任务怎么发送';
  const a = await start('网络切换调研', prompt);
  await start('手机连接方案', prompt);
  await until(async () => (await api('snapshot')).topics.filter((t) => t.status === 'done').length === 2);
  const old = (await api('snapshot')).tasks.find((t) => t.id === a.id).unread_event;
  assert.ok(old);
  await api('tasks/read', { [a.id]: old - 1 });
  browser = await chromium.launch({ channel: 'chrome' });
  async function pair() {
    const page = await browser.newPage({ ...devices['iPhone 13'], locale: 'zh-CN' });
    page.setDefaultTimeout(9000);
    const invite = await api('pairing/invites', { local_url: base });
    await require('./fixtures/ios.cjs').openIOS(page, base);
    await page.locator('.intro-connect').tap();
    await page.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await page.locator('[data-tab=attention] .mobile-count').filter({ hasText: /^2$/ }).waitFor();
    await page.locator('[data-tab=attention]').tap();
    await page.locator('.unread-result').nth(1).waitFor();
    return page;
  }
  phone = await pair();
  otherPhone = await pair();
  await phone.locator('.unread-result').filter({ hasText: '网络切换调研' }).tap();
  await phone.locator('.session-scroll').waitFor();
  await until(async () => !(await api('snapshot')).tasks.find((t) => t.id === a.id).unread_event);
  await phone.locator('.mobile-session-heading .session-back').first().tap();
  await phone.locator('[data-tab=attention] .mobile-count').filter({ hasText: /^1$/ }).waitFor();
  await otherPhone.locator('[data-tab=attention] .mobile-count').filter({ hasText: /^1$/ }).waitFor();
  await pause(500);
  await otherPhone.screenshot({ path: path.join(dir, 'ios.png') });
  assert.equal(await otherPhone.locator('.unread-result').count(), 1);
  await otherPhone.locator('.activity-heading button').tap();
  await until(async () => !(await api('snapshot')).tasks.some((t) => t.unread_event));
  await otherPhone.locator('[data-tab=attention] .mobile-count').waitFor({ state: 'detached' });
  await phone.locator('[data-tab=attention] .mobile-count').waitFor({ state: 'detached' });
  console.log('iOS batch passed', dir);
}

test()
  .catch(async (error) => {
    console.error(dir, error);
    for (const [name, page] of [
      ['phone', phone],
      ['other-phone', otherPhone],
    ]) {
      if (page)
        await page
          .screenshot({ path: path.join(dir, name + '-error.png'), scale: 'css', timeout: 3000 })
          .catch(() => {});
    }
    process.exitCode = 1;
  })
  .finally(async () => {
    await browser?.close().catch(() => {});
    core.kill();
  });
