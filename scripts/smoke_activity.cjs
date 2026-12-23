// Isolated Core with the protocol fixture. Electron and the iOS resource share completion receipts.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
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
    CALA_APP_HTML: path.join(root, 'docs/design/workspace/preview.html'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, electron, browser, web, desktop;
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
  const profile = path.join(dir, 'electron');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
  electron = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args: [path.join(root, 'desktop'), '--user-data-dir=' + profile],
    env: { ...process.env, CALA_URL: base, CALA_TOKEN: token },
  });
  desktop = await electron.firstWindow();
  await desktop.waitForLoadState('domcontentloaded');
  await desktop.evaluate(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
  await desktop.reload();
  await desktop.locator('.space-workspace').waitFor();

  desktop.setDefaultTimeout(9000);
  await desktop.locator('.notification-trigger strong').filter({ hasText: /^2$/ }).waitFor();
  const dot = desktop.locator('.project-attention.activity-dot').first();
  await dot.waitFor();
  await desktop.mouse.move(500, 100);
  const before = await dot.boundingBox();
  await dot.hover();
  assert.deepEqual(await dot.boundingBox(), before);
  await desktop.mouse.move(500, 100);
  assert.deepEqual(await dot.boundingBox(), before);
  await desktop.locator('.notification-trigger').click();
  await desktop.locator('.unread-result').nth(1).waitFor();
  await pause(400);
  await desktop.screenshot({ path: path.join(dir, 'desktop.png'), scale: 'css' });
  await desktop.locator('.unread-result').filter({ hasText: '网络切换调研' }).click();
  await desktop.locator('.session-scroll').waitFor();
  await until(async () => !(await api('snapshot')).tasks.find((t) => t.id === a.id).unread_event);
  console.log('Desktop read passed');
  browser = await chromium.launch({ channel: 'chrome' });
  web = await browser.newPage({ ...devices['iPhone 13'], locale: 'zh-CN' });
  web.setDefaultTimeout(9000);
  const invite = await api('pairing/invites', { local_url: base });
  await require('./fixtures/ios.cjs').openIOS(web, base);
  await web.locator('.intro-connect').tap();
  await web.locator('form input').fill(JSON.stringify(invite.qr_payload));
  await web.locator('[data-tab=attention] .mobile-count').filter({ hasText: /^1$/ }).waitFor();
  await web.locator('[data-tab=attention]').tap();
  await web.locator('.unread-result').first().waitFor();
  await pause(500);
  await web.screenshot({ path: path.join(dir, 'ios.png') });
  assert.equal(await web.locator('.unread-result').count(), 1);
  await web.locator('.activity-heading button').tap();
  await until(async () => !(await api('snapshot')).tasks.some((t) => t.unread_event));
  await web.locator('[data-tab=attention] .mobile-count').waitFor({ state: 'detached' });
  await desktop.locator('.notification-trigger strong').waitFor({ state: 'detached' });
  console.log('iOS batch passed', dir);
}

test()
  .catch(async (error) => {
    console.error(dir, error);
    for (const [name, page] of [
      ['desktop', desktop],
      ['web', web],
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
    await electron?.close().catch(() => {});
    core.kill();
  });
