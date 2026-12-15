// Exercise live Race cards with an isolated Core, Electron and paired mobile Chrome.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const root = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-race-ui-'));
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

async function api(route, body) {
  const response = await fetch(base+'/v1/'+route, {
    method: body ? 'POST' : 'GET',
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
    await page.locator('.mobile-stages button[data-stage="HITL"]').click();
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
  await phone.locator('form input').fill(invite.qr_payload.code);
  await phone.locator('form button').click();
  await phone.locator('.space-workspace').waitFor();
  await openWorkspace(phone, 'dark');
}

async function start(count, prompt, title, kind='individual') {
  const choices = ['ask_for_approval','approve_for_me'].flatMap(permission_mode =>
    ['fixture-lead','fixture-worker',null].map(model => ({agent:'codex',model,permission_mode})));
  const contestants = Array.from({length:count}, (_,i) => ({
    agent:choices[i%choices.length],
    worker:kind==='team'?choices[Math.floor(i/choices.length)]:undefined,
  }));
  const {topic} = await api('topics/start', {
    project_id:'inspiration', title, prompt, race:{kind, contestants},
  });
  return page => page.locator('[id="topic-'+topic.id+'"] .execution-card');
}

async function openAndBack(page, trigger) {
  await trigger.click();
  await page.locator('.session-page').waitFor();
  await page.locator('.session-page .session-back').first().click();
  await page.locator('.session-page').waitFor({state:'hidden'});
  if (page === desktop) await page.waitForFunction(el=>document.activeElement===el,await trigger.elementHandle());
}

async function check() {
  console.log('Screenshots',dir);
  await connect();
  const card = await start(4,'PDF','修复 PDF 导出中文字体丢失');
  const round = card(desktop);
  const bar = round.locator('.race-bar');
  await bar.filter({hasText:'4/4'}).waitFor();
  const cells = round.locator('.race-cell');
  assert.equal(await cells.count(),4);
  assert.equal(await round.locator('.execution-task').count(),0);
  await bar.focus();
  await desktop.keyboard.press('Tab');
  assert.equal(await cells.first().evaluate(el=>el.matches(':focus-visible')), true);
  await cells.nth(1).hover();
  await round.locator('.race-model').filter({hasText:'fixture-worker'}).waitFor();
  const hover = await cells.nth(2).boundingBox();
  await cells.nth(2).hover();
  await pause(340);
  assert.deepEqual(await cells.nth(2).boundingBox(), hover);
  await shot(round, 'hover');
  // A quick click can land where the transient model preview just disappeared.
  await bar.click({delay:95});
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  await bar.click();
  await round.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  await openAndBack(desktop,cells.nth(2));
  await bar.focus();
  await desktop.keyboard.press('Enter');
  await round.locator('.race-panel[data-moving]').waitFor({state:'attached'});
  await desktop.keyboard.press('Space');
  await desktop.keyboard.press('Enter');
  await round.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  assert.equal(await round.locator('.execution-task').count(),4);
  assert.equal(await round.locator('.execution-task-name').first().innerText(),'PDF');
  await shot(round,'expanded');
  await openAndBack(desktop,round.locator('.execution-task-link').nth(2));
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  await bar.click();
  await phone.emulateMedia({reducedMotion:'reduce'});
  const mobileBar = card(phone).locator('.race-bar');
  await mobileBar.tap();
  assert.equal(await card(phone).locator('.race-panel').evaluate(el=>el.getAnimations({subtree:true}).length),0);
  await mobileBar.tap();
  await card(phone).locator('.race-cell').nth(1).tap();
  await phone.locator('.session-page h1 .race-entry-label').filter({hasText:'B'}).waitFor();
  assert.match(await phone.locator('.session-page h1').innerText(),/PDF/);
  await phone.locator('.session-page .race-choose').filter({hasText:'采用 B'}).tap();
  await round.locator('.race-history').waitFor();
  await phone.locator('.session-page .session-back').first().tap();
  await phone.emulateMedia({reducedMotion:'no-preference'});
  await round.locator('.race-history > summary').click();
  assert.equal(await round.locator('.race-history .execution-task-link').count(),0);
  await round.locator('.race-history details summary').click();
  await round.locator('.race-history .execution-task-link').first().click();
  await desktop.locator('.session-page').waitFor();
  assert.equal(await desktop.locator('.session-page :is(.race-choose,.session-compose-wrap)').count(),0);
  await desktop.locator('.session-page .session-back').first().click();
  console.log('PASS direct session, keyboard, reverse transition, motion preference, mobile adoption and read-only history');
  const many = await start(27,'Docs','整理发布说明','team');
  await many(desktop).locator('.race-count').filter({hasText:'27/27'}).waitFor({timeout:30000});
  await phone.locator('.mobile-stages button[data-stage="HITL"]').tap();
  await phone.setViewportSize({width:320,height:620});
  for (const page of [desktop,phone]) {
    const target=many(page);
    const more=target.locator('.race-more');
    await more.waitFor();
    await pause(350);
    assert.equal(await more.textContent(),'+8');
    assert.equal(await target.locator('.race-grid').evaluate(el=>el.clientWidth>=el.scrollWidth),true);
    assert.equal(await target.locator('.race-cell').evaluateAll(cells=>cells.every(c=>c.clientWidth>=44&&c.clientHeight>=44)),true);
    await shot(target,page===desktop?'large':'narrow');
    await more.click();
    assert.equal(await target.locator('.execution-task-link').count(),27);
    await target.locator('.race-bar').click();
  }
  console.log('PASS 27 team configurations and 320px mobile touch targets');
  const race=(await api('snapshot')).topics.find(t=>t.title==='整理发布说明').races[0];
  await api('tasks/'+race.roots[26]+'/reply',{prompt:'fixture-managed-approval',expected_idle:true});
  await many(desktop).locator('.race-alert').filter({hasText:'AA'}).click();
  await desktop.locator('.session-request button[data-decision=accept]').first().waitFor();
  console.log('PASS direct Worker approval for an entry beyond the visible grid');
}
check().catch(async e=>{
  console.error(e);
  process.exitCode=1;
  if(desktop)await shot(desktop,'error-desktop').catch(()=>{});
  if(phone)await shot(phone,'error-phone').catch(()=>{});
}).finally(async()=>{
  await browser?.close();
  await electron?.close();
  core.kill();
});
