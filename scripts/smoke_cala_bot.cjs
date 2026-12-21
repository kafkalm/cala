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
  CALA_DATA_DIR: path.join(dir, 'core'),
  CALA_TOKEN: token,
  CALA_APP_HTML: path.join(root, 'docs/design/workspace/preview.html'),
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
    const scenario = ['parallel', 'voice', 'workflow'].find((name) => process.argv.includes('--' + name));
    if (scenario) {
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setContentSize(1440, 900));
      await require('./fixtures/bot_' + scenario + '.cjs')({
        win,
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
    // Exercise the typing fallback deterministically. The voice scenario
    // separately covers the shortcut with microphone access granted.
    await win.evaluate(() => {
      const query = navigator.permissions.query.bind(navigator.permissions);
      Object.defineProperty(navigator.permissions, 'query', {
        value: (permission) => permission.name === 'microphone' ? Promise.resolve({ state: 'denied' }) : query(permission),
      });
    });
    await win.keyboard.press('Meta+k');
    await win.locator('.goto-command input:focus').waitFor();
    assert.ok(!(await win.locator('.bot-sheet').isVisible()));
    await win.keyboard.press('Escape');
    await win.keyboard.press('Meta+Shift+k');
    await win.locator('.bot-compose textarea:focus').waitFor();
    const input = win.locator('.bot-compose textarea');
    await shot(win, 'first');
    await input.fill('新建 Tide，开个登录页 Topic，先让我选登录方式');
    await shot(win, 'quick');
    await input.press('Enter');
    await win.locator('.bot-request').waitFor();
    await shot(win, 'question');
    await win.keyboard.press('Escape');
    await win.locator('.bot-trigger:focus').waitFor();
    const before = await api('workspace/activity?tab=pending');
    assert.equal(before.items.length, 1);
    const id = before.items[0].id,
      context = { questionId: id, selected: ['unknown'] };
    const action = {
      version: '1.0',
      action: { name: 'answer', sourceComponentId: 'ask', surfaceId: id, context },
    };
    await api('bot/actions', action, 400);
    await new Promise((resolve) => {
      core.once('exit', resolve);
      core.kill('SIGKILL');
    });
    await start();
    assert.equal((await api('workspace/activity?tab=pending')).items[0].id, id);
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
    await phone.locator('.bot-link').filter({ hasText: '登录页' }).waitFor();
    context.selected = ['手机验证码'];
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
    await win.locator('.bot-link').filter({ hasText: '登录页' }).waitFor();
    await shot(win, 'panel');
    await win.locator('.bot-heading [data-pane=settings]').click();
    await win.locator('.bot-settings [role=switch]').click();
    assert.equal(await win.evaluate(() => localStorage.getItem('bot.voice')), 'off');
    await win.locator('[data-pane=search]').click();
    const search = win.getByPlaceholder('搜索聊天记录');
    const hits = win.locator('.bot-tools .bot-record');
    await hits.filter({ hasText: '已创建登录页' }).waitFor();
    assert.equal(await win.locator('.bot-tabs').count(), 0);
    assert.equal(await hits.count(), 3, 'only the user message, question and reply belong to chat');
    await shot(win, 'chat-history');
    await search.fill('新建 tide');
    await hits.filter({ hasText: '已创建登录页' }).waitFor({ state: 'detached' });
    await hits.filter({ hasText: '新建 Tide' }).waitFor();
    assert.equal(await hits.count(), 1);
    assert.equal(await hits.locator('mark').innerText(), '新建 Tide');
    await hits.click();
    await win.waitForFunction(() =>
      Array.from(CSS.highlights.get('cala-bot-match') ?? []).some((range) => range.toString() === '新建 Tide'),
    );
    await search.fill('createSurface');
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
    await input.fill('多项');
    await input.press('Enter');
    await win.locator('.bot-request').waitFor();
    assert.equal(await win.locator('.bot-request fieldset').count(), 4);
    await win.locator('.bot-request .choice-picker button').first().click();
    await win.getByRole('menuitemradio', { name: /Tide/ }).click();
    await win.locator('.bot-request .choice-picker button').last().click();
    await win.getByRole('menuitemradio', { name: /codex/i }).first().click();
    await win.locator('.bot-request input[type=checkbox]').first().check();
    await win.locator('.bot-request input[type=text]').fill('登录页');
    assert.ok(await win.locator('.bot-request button[type=submit]').isEnabled());
    await shot(win, 'multiple');
    await win.locator('.bot-cancel').click();
    await win.locator('.bot-request').waitFor({ state: 'detached' });
    assert.equal((await api('bot/watches')).pending, 0);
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
    await input.fill('打开 Tide Radar');
    await input.press('Enter');
    await win.locator('.workspace-radar .radar-workspace').waitFor();
    await win.locator('.bot-sheet[data-mode=side]').waitFor();
    await win.keyboard.press('Meta+Shift+k');
    await input.fill('连接飞书');
    await input.press('Enter');
    await win.locator('.connector-dialog').waitFor();
    await win.locator('.connector-dialog .remote-close').click();
    await win.locator('.connector-dialog').waitFor({ state: 'detached' });
    const openActions = async () => (await api('workspace/activity?tab=pending')).items;
    for (let i = 0; i < 30 && (await openActions()).length; i++) await pause(100);
    assert.deepEqual(await openActions(), []);
    // Exercise real scan polling, cancellation and receipt verification offline.
    const connectors = path.join(env.CALA_DATA_DIR, 'extensions', 'connectors');
    fs.mkdirSync(connectors, { recursive: true });
    fs.writeFileSync(
      path.join(connectors, 'feishu-worker.mjs'),
      `
      import fs from 'node:fs';
      import path from 'node:path';
      const file = name => path.join(process.env.CALA_DATA_DIR, name);
      const write = phase => fs.writeFileSync(file('feishu-status.json'), JSON.stringify({phase}));
      if(process.env.CALA_FEISHU_DRAFT !== '1') throw Error('Expected a draft');
      write('configure');
      const poll = setInterval(() => {
        if (!fs.existsSync(file('test-grant'))) return;
        clearInterval(poll);
        fs.writeFileSync(file('feishu-account.json'), '{}');
        write('connected');
        setInterval(()=>{}, 1000);
      }, 80);
    `,
    );
    for (const cancel of [true, false]) {
      await win.keyboard.press('Meta+Shift+k');
      await input.fill('连接飞书');
      await input.press('Enter');
      await win.locator('.connector-dialog .connector-scan').waitFor();
      const phase = async () => (await api('connectors/feishu/setup?draft=default')).phase;
      for (let i = 0; i < 50 && (await phase()) !== 'configure'; i++) await pause(100);
      assert.equal(await phase(), 'configure');
      const pending = (await api('workspace/activity?tab=pending')).items[0];
      assert.equal(pending.data.draft, 'default');
      if (cancel) await win.locator('.connector-dialog .remote-close').click();
      else fs.writeFileSync(path.join(env.CALA_DATA_DIR, 'test-grant'), '');
      await win.locator('.connector-dialog').waitFor({ state: 'detached' });
      const entries = async () => (await api('workspace/activity?flow=' + pending.flow)).items;
      for (let i = 0; i < 60 && (await entries())[0].state !== 'idle'; i++) await pause(100);
      const items = await entries();
      assert.equal(
        items.find((item) => item.id === pending.id).answer.status,
        cancel ? 'cancelled' : 'applied',
      );
      assert.equal(await phase(), cancel ? 'idle' : 'connected');
      if (!cancel) assert.equal(items[0].text, '已核对界面结果 applied');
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
    await command('新建 Harbor，直接打开 Radar', 'Harbor Radar opened');
    await win
      .locator('.workspace-radar header')
      .getByText(/Harbor/)
      .first()
      .waitFor();
    await command('打开登录页会话', 'Login session opened');
    await win.locator('.workspace-app[data-session=true]').waitFor();
    await command('更改管家', 'next agent saved');
    assert.deepEqual(await win.evaluate(() => JSON.parse(localStorage.getItem('bot.agent'))), {
      agent: 'codex',
      model: 'fixture-worker',
    });
    assert.deepEqual(errors, []);
    console.log(
      'PASS: shortcuts, CLI, A2UI, invalid/late answers, restart, paired phone, resumed thread, history, watch, compound form, navigation, focus, recovery, desktop + mobile settings, Radar, Feishu, same-turn creation, session targeting and Agent selection',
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
