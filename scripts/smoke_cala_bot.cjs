// Real CLI + Core + Electron + paired phone. Codex and the external Feishu worker are fixtures.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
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
  CALA_APP_HTML: path.join(root, 'desktop/dist/index.html'),
  CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
  CALA_TEST_BOT_THREAD: path.join(dir, 'thread'),
};
const pause = (n) => new Promise((r) => setTimeout(r, n));
let core, app, web, win, phone;
delete env.CALA_FEISHU_WORKER;
async function start() {
  core = spawn(path.join(root, 'target/debug/cala-core'), [], {
    cwd: root,
    env,
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(base + '/app')).ok) return;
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
(async () => {
  console.log(dir);
  try {
    await start();
    const errors = [];
    const profile = path.join(dir, 'electron');
    fs.mkdirSync(profile);
    fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
    app = await _electron.launch({
      executablePath: path.join(
        root,
        'desktop/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron',
      ),
      args: [path.join(root, 'desktop'), '--user-data-dir=' + profile],
      env: { ...env, CALA_URL: base },
    });
    win = await app.firstWindow();
    win.setDefaultTimeout(8000);
    win.on('pageerror', (e) => {
      errors.push(e.message);
      console.log(e.message.slice(0, 240));
    });
    await win.waitForLoadState('domcontentloaded');
    await win.evaluate(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      localStorage.setItem('cala.workspace.theme', 'light');
    });
    await win.reload();
    await win.locator('.bot-trigger').waitFor();
    const scenario = ['parallel', 'voice', 'workflow', 'unread', 'schedules'].find((name) => process.argv.includes('--' + name));
    if (scenario) {
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setContentSize(1440, 900));
      await require('./fixtures/bot_' + scenario + '.cjs')({
        win,
        dir,
        app,
        api,
        shot,
        panel,
        base,
        pause,
        errors,
        chromium,
        devices,
      });
      assert.deepEqual(errors, []);
      return;
    }
    await win.keyboard.press('Meta+k');
    await win.locator('.goto-command input:focus').waitFor();
    assert.ok(!(await win.locator('.bot-sheet').isVisible()));
    await win.keyboard.press('Escape');
    await win.keyboard.press('Meta+Shift+k');
    await win.locator('.bot-compose textarea:focus').waitFor();
    assert.equal(await win.locator('.bot-voice,.bot-unavailable,.bot-glow').count(), 0);
    const input = win.locator('.bot-compose textarea');
    await shot(win, 'first');
    await input.fill('新建 Cala Test，开个登录页 Topic，先让我选登录方式');
    await shot(win, 'quick');
    await input.press('Enter');
    await win.locator('.bot-request').waitFor();
    await shot(win, 'question');
    await win.keyboard.press('Escape');
    await win.locator('.bot-trigger:focus').waitFor();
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
    web = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    phone = await web.newPage({ ...devices['iPhone 13'], deviceScaleFactor: 1, reducedMotion: 'reduce' });
    phone.setDefaultTimeout(8000);
    phone.on('pageerror', (e) => errors.push(e.message));
    const invite = await api('pairing/invites', { local_url: base });
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      localStorage.setItem('cala.workspace.theme', 'dark');
    });
    await require('./fixtures/ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await phone.locator('.bot-trigger').waitFor();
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
    await panel(win);
    await win.locator('.bot-linked-task').filter({ hasText: '登录页' }).waitFor();
    await win.getByText('已创建登录页', { exact: true }).first().waitFor();
    assert.equal(await win.locator('.bot-link, .bot-linked-task').filter({ hasText: '登录页' }).count(), 1);
    await shot(win, 'panel');
    async function compoundQuestion() {
      await input.fill('多项');
      await input.press('Enter');
      await win.locator('.bot-request').waitFor();
      assert.equal(await win.locator('.bot-request fieldset').count(), 4);
      await win.locator('.bot-request .choice-picker button').first().click();
      await win.getByRole('menuitemradio', { name: /Cala Test/ }).click();
      await win.locator('.bot-request .choice-picker button').last().click();
      await win.getByRole('menuitemradio', { name: /codex/i }).first().click();
      await win.locator('.bot-request input[type=checkbox]').first().check();
      await win.locator('.bot-request input[type=text]').fill('登录页');
      assert.ok(await win.locator('.bot-request button[type=submit]').isEnabled());
      await shot(win, 'multiple');
      await win.locator('.bot-cancel').click();
      await win.locator('.bot-request').waitFor({ state: 'detached' });
      assert.equal((await api('bot/watches')).pending, 0);
    }
    if (process.argv.includes('--questions')) {
      await compoundQuestion();
      // A later home turn no longer owns the login task. Its original result still opens it.
      const previous = win.locator('.bot-link').filter({ hasText: '登录页' });
      await previous.waitFor();
      assert.equal(await win.locator('.bot-linked-task').filter({ hasText: '登录页' }).count(), 0);
      await previous.click();
      await win.locator('.bot-sheet[data-mode=side]').waitFor();
      await win.locator('[id="topic-' + snapshot.topics.find((t) => t.title === '登录页').id + '"]').waitFor();
      assert.deepEqual(errors, []);
      console.log('PASS: restart, phone answer, single session link, history navigation and compound question');
      return;
    }
    await win.locator('.bot-heading [data-pane=settings]').click();
    const dictation = win.locator('.bot-settings [role=switch]');
    assert.equal(await dictation.getAttribute('aria-checked'), 'false');
    await dictation.click();
    assert.equal(await win.evaluate(() => localStorage.getItem('bot.voice')), 'on');
    await dictation.click();
    assert.equal(await win.evaluate(() => localStorage.getItem('bot.voice')), 'off');
    await win.locator('[data-pane=search]').click();
    const search = win.getByPlaceholder('搜索聊天记录');
    const hits = win.locator('.bot-tools .bot-record');
    await hits.filter({ hasText: '已创建登录页' }).waitFor();
    assert.equal(await win.locator('.bot-tabs').count(), 0);
    assert.equal(await hits.count(), 3, 'only the user message, question and reply belong to chat');
    await shot(win, 'chat-history');
    await search.fill('新建 cala test');
    await hits.filter({ hasText: '已创建登录页' }).waitFor({ state: 'detached' });
    await hits.filter({ hasText: '新建 Cala Test' }).waitFor();
    assert.equal(await hits.count(), 1);
    assert.equal(await hits.locator('mark').innerText(), '新建 Cala Test');
    await hits.click();
    await win.waitForFunction(() =>
      Array.from(CSS.highlights.get('cala-bot-match') ?? []).some((range) => range.toString() === '新建 Cala Test'),
    );
    await search.fill('unmatched-query');
    await win.locator('.bot-tools .bot-empty').waitFor();
    assert.equal(await win.evaluate(() => CSS.highlights.has('cala-bot-match')), false);
    await search.fill('邮箱验证码');
    await hits.filter({ hasText: '邮箱验证码' }).click();
    await shot(win, 'decision');
    assert.equal(await win.locator('[data-picked=true]').innerText(), '邮箱验证码');
    await win.getByRole('button', { name: '跟进此 Topic' }).click();
    await win.getByRole('button', { name: '停止跟进' }).waitFor();
    assert.equal((await api('bot/watches')).watches.length, 1);
    await win.keyboard.press('Escape');
    await search.fill('');
    await hits.filter({ hasText: '已创建登录页' }).waitFor();
    assert.equal(await hits.count(), 3, 'following a Topic does not add a chat message');
    await compoundQuestion();
    await win.keyboard.press('Escape');
    await win.keyboard.press('Meta+Shift+k');
    await input.fill('去登录页');
    await input.press('Enter');
    await win.locator('.bot-sheet[data-mode=side]').waitFor();
    await win.locator('[id="topic-' + snapshot.topics.find((t) => t.title === '登录页').id + '"]').waitFor();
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
    await win.keyboard.press('Meta+Shift+k');
    await input.fill('错误恢复');
    await input.press('Enter');
    await win.locator('.bot-entry[data-kind=error]').waitFor();
    await win.locator('.bot-entry[data-kind=user] .bot-link').click();
    assert.equal(await input.inputValue(), '错误恢复');
    await win.keyboard.press('Escape');
    assert.equal((await api('workspace/activity?q=' + encodeURIComponent('错误恢复'))).items.length, 1);
    // Client effects run in the originating window. A fresh request may close the
    // panel (navigation) or keep it open (appearance).
    await win.keyboard.press('Meta+Shift+k');
    await input.fill('设置深色');
    await input.press('Enter');
    await win.locator('.workspace-app[data-theme=dark]').waitFor();
    await win.getByText('已核对界面结果 applied').first().waitFor();
    await win.keyboard.press('Escape');
    await phone.keyboard.press('Escape');
    await phone.locator('.ios-bot-panel').waitFor({ state: 'detached' });
    await phone.keyboard.press('Escape');
    await phone.locator('.bot-sheet').waitFor({ state: 'hidden' });
    await panel(phone);
    await phone.locator('.bot-compose textarea').fill('设置浅色');
    await phone.locator('.bot-compose .chat-send').tap();
    await phone.locator('.workspace-app[data-theme=light]').waitFor();
    assert.equal(await win.locator('.workspace-app').getAttribute('data-theme'), 'dark');
    await win.keyboard.press('Meta+Shift+k');
    await input.fill('打开 Cala Test Radar');
    await input.press('Enter');
    await win.locator('.workspace-radar .radar-workspace').waitFor();
    await win.locator('.bot-sheet[data-mode=side]').waitFor();
    await win.keyboard.press('Meta+Shift+k');
    // No extension installed. Failed installation stays in chat and retries in place.
    await input.fill('连接飞书');
    await input.press('Enter');
    const inline = win.locator('.bot-transcript .bot-connection');
    await inline.locator('[role=alert]').waitFor();
    assert.equal(await win.locator('.connector-dialog').count(), 0);
    const connectors = env.CALA_EXTENSION_SOURCE_DIR;
    const header = fs.readFileSync(path.join(root,'connectors/dist/feishu-worker.mjs'),'utf8').split('\n',1)[0];
    const { size, data } = require('../desktop/node_modules/qrcode').create('cala-test-grant', {version:19}).modules;
    fs.mkdirSync(connectors, { recursive: true });
    fs.writeFileSync(
      path.join(connectors, 'feishu-worker.mjs'),
      `${header}
// Supports Lark
      import fs from 'node:fs';
      import path from 'node:path';
      const brand=process.env.FEISHU_BRAND;
      const draft=process.env.CALA_FEISHU_ACCOUNT;
      if(brand!==(draft.startsWith('lark')?'lark':'feishu')) throw Error('Incorrect brand');
      const file = name => path.join(process.env.CALA_DATA_DIR, name);
      const write = phase => fs.writeFileSync(file('feishu-status.json'), JSON.stringify(
        phase === 'scan' ? {phase, size:${size}, qr:'${data.join('')}'} : {phase}));
      if(process.env.CALA_FEISHU_DRAFT !== '1' && !fs.existsSync(file('feishu-account.json'))) throw Error('Expected a draft');
      write(fs.existsSync(file('feishu-account.json')) ? 'connected' : 'scan');
      const poll = setInterval(() => {
        if (!fs.existsSync(file('test-grant'))) return;
        clearInterval(poll);
        fs.writeFileSync(file('feishu-account.json'), JSON.stringify({FEISHU_BRAND:brand}));
        write('connected');
        setInterval(()=>{}, 1000);
      }, 80);
    `,
    );
    let browser;
    for (const cancel of [true, false]) {
      if (cancel) await inline.locator('.bot-link').click();
      else {
        await input.fill('连接飞书');
        await input.press('Enter');
      }
      await inline.locator('svg[role=img]').waitFor();
      const phase = async () => (await api('connectors/feishu/setup?draft=default')).phase;
      assert.equal(await phase(), 'scan');
      const pending = (await api('workspace/activity?tab=pending')).items[0];
      assert.equal(pending.data.draft, 'default');
      assert.ok(!JSON.stringify(pending).includes(data.join('')));
      assert.equal(await phone.locator('.bot-connection').count(), 0);
      if (cancel) {
        await shot(win, 'bot-scan');
        await inline.locator('.bot-cancel').click();
      } else fs.writeFileSync(path.join(env.CALA_DATA_DIR, 'test-grant'), '');
      await inline.waitFor({ state: 'detached' });
      const entries = async () => (await api('workspace/activity?flow=' + pending.flow)).items;
      for (let i = 0; i < 60 && (await entries())[0].state !== 'idle'; i++) await pause(100);
      const items = await entries();
      assert.equal(
        items.find((item) => item.id === pending.id).answer.status,
        cancel ? 'cancelled' : 'applied',
      );
      assert.equal(await phase(), cancel ? 'idle' : 'connected');
      if (!cancel) {
        assert.equal(items[0].text, '已核对界面结果 applied');
        await browser.locator('.connections-page .settings-refresh').click();
        const titles = browser.locator('.connector-group h3');
        await titles.first().waitFor();
        assert.deepEqual(await titles.allTextContents(), ['飞书']);
      }
      if (cancel) {
        browser = await web.newPage({ locale: 'zh-CN', viewport: { width: 1440, height: 900 } });
        browser.setDefaultTimeout(8000);
        browser.on('pageerror', (e) => errors.push(e.message));
        const pair = await api('pairing/invites', { local_url: base });
        await browser.addInitScript(() => localStorage.setItem('cala.setup.complete', '1'));
        await browser.goto(base + '/app');
        await browser.getByLabel('配对码', { exact: true }).fill(pair.qr_payload.code);
        await browser.getByRole('button', { name: '配对', exact: true }).click();
        await panel(browser);
        for (const [page, name] of [[browser, 'web'], [phone, 'ios']]) {
          await page.locator('.bot-compose textarea').fill('连接 Lark');
          await page.locator('.bot-compose .chat-send').click();
          const card = page.locator('.bot-transcript .bot-connection');
          await card.getByRole('img', { name: /Lark/ }).waitFor();
          assert.equal((await api('connectors/feishu/setup?draft=lark')).phase, 'scan');
          assert.equal(await inline.count(), 0);
          await shot(page, name + '-lark-scan');
          await card.locator('.bot-cancel').click();
          await card.waitFor({ state: 'detached' });
          for (let i = 0; i < 60 && (await api('workspace/activity?tab=pending')).items.length; i++) await pause(100);
          assert.equal((await api('connectors/feishu/setup?draft=lark')).phase, 'idle');
        }
        await browser.locator('.bot-trigger').click();
        await browser.locator('.sidebar-user-settings').click();
        await browser.locator('.settings-navigation').getByRole('button', { name: '连接', exact: true }).click();
        const addBot = browser.locator('.connector-heading').getByRole('button', { name: '添加机器人', exact: true });
        await addBot.waitFor();
        assert.equal(await browser.locator('.connector-group').count(), 0);
        await addBot.click();
        await browser.getByRole('menuitem', { name: 'Lark', exact: true }).waitFor();
        assert.equal(await browser.locator('.connector-dialog').count(), 0);
        await shot(browser, 'connections-lark');
        await browser.getByRole('menuitem', { name: 'Lark', exact: true }).click();
        await browser.locator('.connector-dialog').getByRole('img', {name:/Lark/}).waitFor();
        await browser.locator('.connector-dialog .remote-close').click();
        await addBot.click();
        await browser.getByRole('menuitem', { name: '飞书', exact: true }).click();
        const settingsDialog = browser.locator('.connector-dialog');
        await settingsDialog.locator('svg[role=img]').waitFor();
        assert.equal(await settingsDialog.locator('footer button').count(), 1);
        await settingsDialog.locator('.remote-close').click();
        for (let i = 0; i < 30 && (await phase()) !== 'idle'; i++) await pause(100);
      }
    }
    // Upgrade an installed pre-Lark worker, then grant Lark alongside live Feishu.
    const installed = path.join(env.CALA_DATA_DIR, 'extensions/connectors/feishu-worker.mjs');
    fs.writeFileSync(installed, '// old worker');
    await input.fill('连接 Lark');
    await input.press('Enter');
    await inline.getByRole('img', {name:/Lark/}).waitFor();
    assert.equal((await api('connectors/feishu/setup?account=default')).phase, 'connected');
    // Preserve native pixel density for QR verification on Retina displays.
    await win.screenshot({path:path.join(dir,'bot-lark-scan.png')});
    fs.writeFileSync(path.join(env.CALA_DATA_DIR, 'feishu-accounts/lark/test-grant'), '');
    await win.locator('.bot-receipt[data-state=applied]').filter({ hasText: 'Lark' }).waitFor();
    await api('connectors/feishu/accounts', {draft:'lark',name:'Cala'});
    const extra = 'lark-' + crypto.randomUUID();
    await api('connectors/feishu/setup?draft=' + extra, {});
    await fetch(base+'/v1/connectors/feishu/setup?draft='+extra, {method:'DELETE',headers:{Authorization:'Bearer '+token}});
    assert.equal((await api('connectors/feishu/setup?draft='+extra)).phase,'idle');
    const accounts = (await api('connection-catalog')).feishu;
    assert.deepEqual(accounts.map(a=>[a.brand,a.phase]), [['feishu','connected'],['lark','connected']]);
    await browser.locator('.connections-page .settings-refresh').click();
    const groups = browser.locator('.connector-group');
    await groups.nth(1).waitFor();
    assert.deepEqual(await groups.locator('h3').allTextContents(), ['飞书','Lark']);
    assert.equal(await groups.locator('.connector-brand-badge,.settings-connection-icon').count(), 0);
    const names = groups.locator('.connection-name');
    assert.deepEqual(await names.allTextContents(), accounts.map(a=>a.name));
    const offsets = await names.evaluateAll(nodes=>nodes.map(node=>node.getBoundingClientRect().left));
    assert.equal(offsets[0],offsets[1]);
    await browser.close();
    await input.fill('连接 Lark');
    await input.press('Enter');
    await win.locator('.bot-receipt[data-state=applied]').filter({ hasText: 'Lark' }).nth(1).waitFor();
    assert.equal((await api('connection-catalog')).feishu.length,2);
    fs.writeFileSync(path.join(connectors, 'slack-worker.mjs'), `${header}
      import fs from 'node:fs';
      import path from 'node:path';
      if (process.env.SLACK_APP_TOKEN === 'invalid-test') process.exit(1);
      fs.writeFileSync(path.join(process.env.CALA_DATA_DIR, 'slack-identity.json'), JSON.stringify({pid: process.pid}));
      setInterval(()=>{}, 1000);
    `);
    await input.fill('连接 Slack');
    await input.press('Enter');
    await inline.locator('[name=app_token]').fill('invalid-test');
    await inline.locator('[name=bot_token]').fill('xoxb-private-test');
    await inline.locator('[name=owner_id]').fill('UREVIEW');
    await inline.locator('[type=submit]').click();
    await inline.locator('[role=alert]').waitFor();
    assert.equal(await inline.locator('[name=bot_token]').inputValue(), 'xoxb-private-test');
    await inline.locator('[name=app_token]').fill('xapp-private-test');
    await shot(win, 'bot-slack');
    await inline.locator('[type=submit]').click();
    await win.locator('.bot-receipt[data-state=applied]').filter({ hasText: 'Slack' }).waitFor();
    assert.ok(!JSON.stringify(await api('workspace/activity?tab=chat')).includes('private-test'));
    await input.fill('连接 Slack');
    await input.press('Enter');
    await win.locator('.bot-receipt[data-state=applied]').filter({ hasText: 'Slack' }).nth(1).waitFor();
    assert.equal((await api('connection-catalog')).slack.length, 1);
    // Wait for the final agent reply as well as the client receipt before
    // initiating the next keyboard shortcut.
    for (let i=0;i<60;i++) {
      const last=(await api('workspace/activity?tab=chat')).items[0];
      if(last.kind==='show' && last.state==='idle' && last.text==='已核对界面结果 applied') break;
      await pause(100);
    }
    // The project is created in the same turn. Navigation must synchronize
    // the board before checking the active project and reporting success.
    async function command(text, expected) {
      await win.keyboard.press('Meta+Shift+k');
      await input.fill(text);
      await input.press('Enter');
      await win
        .locator(text.startsWith('更改') ? '.bot-sheet[data-mode=full]' : '.bot-sheet[data-mode=side]')
        .waitFor();
      for (let i = 0; i < 80; i++) {
        const rows = (await api('workspace/activity?q=' + encodeURIComponent(expected))).items;
        if (rows.some((r) => r.kind === 'show' && r.state === 'idle' && r.text === expected)) return;
        await pause(100);
      }
      throw Error('No verified result for ' + text);
    }
    await command('新建 Cala Test 2，直接打开 Radar', 'Cala Test 2 Radar opened');
    await win
      .locator('.workspace-radar header')
      .getByText(/Cala Test 2/)
      .first()
      .waitFor();
    await command('打开登录页会话', 'Login session opened');
    await win.locator('.session-page').waitFor();
    await command('更改管家', 'next agent saved');
    assert.deepEqual(await win.evaluate(() => JSON.parse(localStorage.getItem('bot.agent'))), {
      agent: 'codex',
      model: 'fixture-worker',
    });
    assert.deepEqual(errors, []);
    console.log(
      'PASS: shortcuts, CLI, native controls, invalid/late answers, restart, paired phone, resumed thread, history, watch, compound form, navigation, focus, recovery, desktop + mobile settings, Radar, inline Feishu + Lark + Slack, same-turn creation, session targeting and Agent selection',
    );
  } catch (err) {
    for (const [p, n] of [
      [win, 'desktop'],
      [phone, 'web'],
    ])
      if (p && !p.isClosed()) {
        await shot(p, n + '-error');
        console.log(
          n,
          await p
            .locator('body')
            .innerText()
            .then((x) => x.slice(-430)),
        );
      }
    console.error(err);
    process.exitCode = 1;
  } finally {
    core?.kill('SIGKILL');
    await web?.close();
    await app?.close();
  }
})();
