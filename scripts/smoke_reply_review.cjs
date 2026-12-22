// Isolated Core with the protocol fixture. Electron and Chrome share the same review.
const { chromium, _electron } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { setTimeout: pause } = require('node:timers/promises');
const root = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'cala-review-'));
const log = path.join(dir, 'reviews');
const token = randomUUID();
const core = spawn(path.join(root, 'target/debug/cala-core'), [], {
  cwd: dir,
  env: {
    ...process.env, CALA_LISTEN: '127.0.0.1:0', CALA_TOKEN: token,
    CALA_DATA_DIR: path.join(dir, 'core'), CALA_TEST_REVIEW_LOG: log,
    CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
    CALA_APP_HTML: path.join(root, 'docs/design/workspace/preview.html'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, electron, browser, web, desktop;
const calls = () => fs.existsSync(log) ? fs.readFileSync(log, 'utf8').trim().split('\n').map(s => JSON.parse(s)) : [];
async function api(route, body, method = body ? 'POST' : 'GET') {
  const r = await fetch(base + '/v1/' + route, {
    method, body: JSON.stringify(body),
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
  });
  if (!r.ok) throw Error(route + ': ' + await r.text());
  return r.json();
}
async function until(check) {
  for (let i = 0; i < 120; i++) {
    if (await check()) return;
    await pause(100);
  }
  throw Error(String(check));
}
const start = async (title, prompt) => (await api('topics/start', { project_id: 'inspiration', title, prompt })).task;
async function state(task) {
  const snap = await api('snapshot');
  const row = snap.tasks.find(t => t.id === task.id);
  return [snap.topics.find(t => t.id === row.topic_id).status, row.status, row.attention?.kind];
}

async function test() {
  for await (const line of require('node:readline').createInterface({input: core.stderr})) {
    const address = line.match(/listening on (\S+)/);
    if (address) { base = 'http://' + address[1]; break; }
  }
  assert.ok(base);
  const saved = {agent:'codex',model:'fixture-lead',reasoning_effort:'low'};
  await api('bot/agent', {selection:saved}, 'PUT');
  const slow = await start('慢判断', 'slow-review');
  await until(() => calls().length === 1);
  assert.deepEqual(await state(slow), ['working','completed','checking']);
  await api('tasks/' + slow.id + '/reply', {prompt:'hold', expected_idle:true});
  await pause(2200);
  assert.deepEqual(await state(slow), ['working','running',undefined]);
  await api('tasks/' + slow.id + '/interrupt', {});
  await api('topics/' + slow.topic_id + '/archive', {archived:true});
  const task = await start('设置页改版', '先出设计稿，确认后再开发');
  await until(async () => (await state(task))[2] === 'reply');
  assert.deepEqual(await state(task), ['needs_you','completed','reply']);
  const attention = await api('bot/attention?space=personal');
  assert.deepEqual(attention.items.map(item => [item.kind,item.reason]), [['reply','确认设计稿']]);
  assert.equal(calls().length, 2);
  assert.deepEqual(calls()[1].slice(0,2), ['fixture-lead','low']);

  const profile = path.join(dir, 'electron');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
  electron = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args: [path.join(root,'desktop'), '--user-data-dir=' + profile],
    env: {...process.env, CALA_URL:base, CALA_TOKEN:token},
  });
  desktop = await electron.firstWindow();
  await desktop.waitForLoadState('domcontentloaded');
  await desktop.evaluate(() => localStorage.setItem('cala.workspace.locale','zh-CN'));
  await desktop.reload();
  await desktop.locator('.space-workspace').waitFor();
  await desktop.getByText('灵感',{exact:true}).first().click();
  browser = await chromium.launch({channel:'chrome'});
  web = await browser.newPage({locale:'zh-CN', viewport:{width:1280,height:820}});
  web.setDefaultTimeout(12000);
  await web.addInitScript(() => {
    localStorage.setItem('cala.setup.complete','1');
    localStorage.setItem('cala.workspace.theme','dark');
  });
  const invite = await api('pairing/invites', {local_url:base});
  await web.goto(base + '/app');
  await web.getByLabel('配对码', {exact:true}).fill(invite.qr_payload.code);
  await web.getByRole('button', {name:'配对',exact:true}).click();
  await web.locator('.space-workspace').waitFor();
  await web.getByText('灵感',{exact:true}).first().click();
  await web.locator('.notification-trigger[data-panel=attention]').click();
  await web.locator('.wm-pending-item').filter({hasText:'确认设计稿'}).click();
  await desktop.locator('.execution-attention').filter({hasText:'确认设计稿'}).first().click();
  await desktop.locator('.session-reply-review button').hover();
  await desktop.mouse.move(30,40);
  for (const [name,page] of [['desktop',desktop],['web',web]]) {
    await page.locator('.session-reply-review').filter({hasText:'确认设计稿'}).waitFor();
    await page.getByText('按仓库的前端设计 SOP，等你确认设计稿后再实现。',{exact:true}).first().waitFor();
    await page.screenshot({path:path.join(dir,name+'.png'),scale:'css'});
  }
  await desktop.locator('.session-reply-review button').click();
  await web.locator('.session-reply-review button').filter({hasText:'撤销'}).click();
  await desktop.locator('.session-reply-review button').filter({hasText:'无需回复'}).waitFor();
  assert.equal(calls().length, 2);
  const input = web.locator('.session-compose textarea').first();
  await input.fill('确认，继续');
  await input.press('Enter');
  await until(async () => (await state(task))[0] === 'done');
  await desktop.locator('.session-reply-review').waitFor({state:'hidden'});
  assert.equal(calls().length, 3);
  const invalid = await start('待核实', 'invalid-review');
  await until(async () => (await state(invalid))[2] === 'unknown');
  assert.equal(calls().length, 4);
  // Run independent sessions in the same checkout. This exercises the review
  // queue without racing twenty git worktree creations in the same repository.
  const batch = await Promise.all(Array.from({length:20}, (_, i) => api('tasks', {
    topic_id: task.topic_id, title: '并行 ' + i, prompt: 'review-' + i,
  })));
  await Promise.all(batch.map(row => api('tasks/' + row.id + '/run', {})));
  await until(async () => {
    const {topics, tasks} = await api('snapshot');
    const failed = tasks.find(t => t.topic_id === task.topic_id && t.status === 'failed');
    assert.ok(!failed, 'Session failed before review: ' + failed?.title);
    return topics.some(t => t.id === task.topic_id && t.status === 'done');
  });
  assert.equal(calls().length, 24);
  assert.deepEqual(new Set(calls().slice(4).map(([, , input]) => input.goal)), new Set(batch.map((_,i) => 'review-' + i)));
  console.log('Reply review passed',dir);
}

test().catch(async error => {
  console.error(dir, error);
  for (const [name,page] of [['desktop',desktop],['web',web]]) {
    if (page) await page.screenshot({path:path.join(dir,name+'-error.png'),scale:'css',timeout:3000}).catch(()=>{});
  }
  process.exitCode=1;
}).finally(async () => {
  await browser?.close().catch(()=>{});
  await electron?.close().catch(()=>{});
  core.kill();
});
