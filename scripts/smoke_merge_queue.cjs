// Exercise two paired Cores with a temporary Git remote, Electron and a paired mobile browser.
const { chromium, _electron } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..'),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-merge-ui-')),
  token = 'cala-merge-ui-token-0000000000000',
  children = [];

const apps = [];
async function desktop(base, name) {
  const profile = path.join(dir, name);
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
  const app = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args: [path.join(root, 'desktop'), '--user-data-dir=' + profile],
    env: { ...process.env, CALA_URL: base, CALA_TOKEN: token },
  });
  apps.push(app);
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1440, 960));
  const p = await app.firstWindow();
  await p.waitForLoadState('domcontentloaded');
  await p.evaluate(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
  await p.reload();
  p.setDefaultTimeout(10000);
  return p;
}
async function start(name, port) {
  const base = 'http://127.0.0.1:' + port;
  const child = spawn(path.join(root, 'target/debug/cala-core'), [], {
    cwd: root,
    env: {
      ...process.env,
      CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
      CALA_LISTEN: '127.0.0.1:' + port,
      CALA_DATA_DIR: path.join(dir, name),
      CALA_TOKEN: token,
      CALA_DEVICE_NAME: name,
      CALA_APP_HTML: path.join(root, 'desktop/dist/index.html'),
    },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  children.push(child);
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(base + '/app')).ok) return base;
    } catch {}
    await new Promise((r) => setTimeout(r, 100));
  }
  throw Error('Core unavailable');
}
async function api(base, route, body, method = body ? 'POST' : 'GET') {
  const r = await fetch(base + route, {
    method,
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await r.json();
  assert.ok(r.ok, JSON.stringify(data));
  return data;
}
const git = (cwd, ...args) =>
  require('node:child_process').execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
(async () => {
  let browser, win, phone;
  try {
    console.log(dir);
    const base = await start('Mac mini', 43965),
      repo = path.join(dir, 'repo'),
      remote = path.join(dir, 'remote');
    git(dir, 'init', '-q', '--bare', '-b', 'main', remote);
    git(dir, 'init', '-q', '-b', 'main', repo);
    git(repo, 'config', 'user.name', 'Test');
    git(repo, 'config', 'user.email', 'test@example.com');
    git(repo, 'commit', '-q', '--allow-empty', '-m', 'init');
    git(repo, 'remote', 'add', 'origin', remote);
    git(repo, 'push', '-q', '-u', 'origin', 'main');
    const project = await api(base, '/v1/projects', { name: 'Cala Test', workdir: repo, space_id: 'personal' });

    for (const title of ['会话终端', '移动端配色', '远程设备邀请', '整理设计方案', '任务排队']) {
      await api(base, '/v1/topics/start', {
        project_id: project.id,
        title,
        prompt: title === '任务排队' ? 'approve' : 'hello',
      });
    }
    const snapshot = () => api(base, '/v1/workspace/spaces/personal/snapshot');
    for (let i = 0; i < 60; i++) {
      if ((await api(base, '/v1/snapshot')).tasks.filter((t) => t.status === 'completed').length >= 4) break;
      await sleep(200);
    }
    const tasks = (await api(base, '/v1/snapshot')).tasks;
    assert.equal(tasks.filter((t) => t.status === 'completed').length, 4);
    const [a, b, c] = tasks.map((t) => t.worktree);
    fs.writeFileSync(path.join(a, 'terminal.txt'), 'testing');
    fs.writeFileSync(path.join(b, 'style.txt'), 'dark');
    fs.writeFileSync(path.join(c, 'device.txt'), 'ok');
    for (const tree of [a, c]) {
      git(tree, 'add', '.');
      git(tree, 'commit', '-qm', 'feat: test');
    }
    git(c, 'push', '-q', 'origin', 'HEAD:main');
    async function expectState(states) {
      let values;
      for (let i = 0; i < 85; i++) {
        const topics = (await snapshot()).topics;
        values = topics.map((t) => t.git?.state || 'none');
        if (states.every((s, n) => s === values[n])) return;

        await sleep(300);
      }
      assert.deepEqual(values.slice(0, states.length), states);
    }
    const more = await api(base, '/v1/tasks', {
      topic_id: tasks[0].topic_id,
      title: '回顾开发过程，整理 seller_data_harness 的代码变更并检查测试覆盖情况',
      prompt: 'hello',
    });
    await api(base, '/v1/tasks/' + more.id + '/run', {});
    for (let i = 0; i < 60; i++) {
      if ((await api(base, '/v1/tasks/' + more.id)).status === 'completed') break;
      await sleep(200);
    }
    await expectState(['pending', 'dirty', 'merged', 'none']);
    const controller = await start('MacBook', 43966);
    const peerInvite = await api(base, '/v1/pairing/invites', { local_url: base });
    await api(controller, '/v1/peers', {
      qr_payload: peerInvite.qr_payload,
      device_name: 'MacBook',
      name: 'Mac mini',
    });
    const localName = 'Cala Test · 验证很长的项目名称与标题栏的监控指标不会相互挤压';
    await api(controller, '/v1/projects', { name: localName, space_id: 'personal' });
    const elsewhere = await api(controller, '/v1/spaces', { name: 'Other' });
    const otherProject = await api(controller, '/v1/projects', { name: 'Cala Test 2', space_id: elsewhere.id });
    await api(controller, '/v1/topics/start', {
      project_id: otherProject.id,
      title: 'Outside',
      prompt: 'approve',
    });
    win = await desktop(controller, 'desktop');
    browser = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    phone = await browser.newPage({ viewport: { width: 390, height: 844 }, locale: 'zh-CN', hasTouch: true });
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      if (!localStorage.getItem('cala.workspace.theme')) localStorage.setItem('cala.workspace.theme', 'dark');
    });
    const invitation = await api(controller, '/v1/pairing/invites', { local_url: controller });
    await require('./fixtures/ios.cjs').openIOS(phone, controller);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invitation.qr_payload));
    await phone.locator('.merge-list .merge-row:first-of-type').waitFor({ timeout: 8000 });
    const bell = win.locator('.notification-trigger');
    await bell.waitFor();
    await win.locator('.board-context .wm-monitor').waitFor();
    await phone.locator('[data-tab=board]').tap();
    await phone.locator('.mobile-stages [data-stage=SHIPPED]').tap();
    const checkHeadings = async name => {
      const headings = win.locator('.stage-grid .stage-heading');
      const gaps = await headings.evaluateAll(nodes => nodes.map(node =>
        node.getBoundingClientRect().right - node.querySelector('.stage-count').getBoundingClientRect().right));
      assert.deepEqual(gaps, [0, 0, 0]);
      const bounds = await win.locator('.stage-grid').boundingBox();
      await win.screenshot({ path: path.join(dir, name + '.png'), clip: { ...bounds, height: 60 }, animations: 'disabled' });
    };
    for (const page of [win, phone]) {
      const done = page.locator('.stage-column[data-stage=SHIPPED]');
      const filter = done.getByRole('button', { name: '未合入 2' });
      const rows = done.locator('.stage-cards > [data-reading-id]');
      await filter.waitFor();
      assert.equal(await rows.count(), 4);
      // Measure layout independently of the touch press animation and the lane swipe.
      const filterLayout = () => filter.evaluate(el => [el.offsetLeft, el.offsetTop, el.offsetWidth, el.offsetHeight]);
      const before = await filterLayout();
      if (page === win) {
        await checkHeadings('headings');
        const total = await done.locator('.stage-count').boundingBox();
        const toggle = await filter.boundingBox();
        assert.equal(total.x - toggle.x - toggle.width, 8);
        assert.equal(await filter.locator('span').innerText(), '未合入');
      } else {
        assert.equal(await done.locator('.done-all').getAttribute('aria-pressed'), 'true');
      }
      if (page === phone) await filter.tap();
      else await filter.press('Enter');
      assert.equal(await filter.getAttribute('aria-pressed'), 'true');
      assert.equal(await rows.count(), 2);
      assert.equal(await done.locator('.stage-count').innerText(), '4');
      assert.equal(await done.locator('.stage-heading').evaluate(el => el.scrollWidth > el.clientWidth), false);
      if (page === phone) await page.waitForFunction(() =>
        document.querySelector('.unmerged-filter[aria-pressed=true]')?.getAnimations().length === 0);
      await page.screenshot({ path: path.join(dir, page === win ? 'done.png' : 'done-mobile.png'), animations: 'disabled' });
      if (page === win) await checkHeadings('headings-filtered');
      assert.deepEqual(await filterLayout(), before);
      if (page === phone) await done.getByRole('button', { name: '全部', exact: true }).tap();
      else await filter.click();
      assert.equal(await rows.count(), 4);
      if (page === win) await checkHeadings('headings-reset');
    }
    await phone.locator('[data-tab=attention]').tap();
    const gitFilter = win.locator('.unmerged-filter');
    const navProject = win.locator('#project-nav .project-row').filter({ hasText: 'Cala Test · Mac mini' });
    assert.equal(await navProject.locator('[data-tone=merge]').innerText(), '2');
    const branch = await gitFilter.locator('svg').innerHTML();
    assert.equal(await navProject.locator('[data-tone=merge] svg').innerHTML(), branch);
    assert.equal(await navProject.locator('[data-tone=unread]').innerText(), '5');
    await gitFilter.click();
    await navProject.click();
    assert.equal(await gitFilter.getAttribute('aria-pressed'), 'false');
    for (let i = 0; i < 2; i++) {
      await gitFilter.click();
      await win.locator('.goto-command input').fill('整理设计方案');
      await win.locator('.goto-result').filter({ has: win.getByText('Topic', { exact: true }) })
        .filter({ hasText: '整理设计方案' }).first().click();
      await win.locator('.goto-located').filter({ hasText: '整理设计方案' }).waitFor();
      assert.equal(await gitFilter.getAttribute('aria-pressed'), 'false');
    }
    await win.locator('#project-scopes [title="全部项目"]').click();
    assert.equal(await win.locator('.workspace-header .wm-monitor').count(), 0);
    await sleep(400);
    await win.screenshot({
      path: path.join(dir, 'toolbar.png'),
      clip: { x: 0, y: 0, width: 1440, height: 420 },
    });
    await win.locator('.wm-cell[data-kind=monitorUsage]').click();
    await win.locator('.token-back').click();
    await win.locator('.wm-config-btn').click();
    await win.locator('.wm-config-pop').waitFor();
    assert.equal(await win.locator('.wm-config-pop [role=switch]').count(), 4);
    await win.getByRole('switch', { name: '已完成', exact: true }).click();
    await win.keyboard.press('Escape');
    const completed = win.locator('.wm-cell[data-kind=monitorDelivered] .wm-val');
    assert.equal(await completed.innerText(), '4');
    await win.locator('#project-nav').getByText(localName, { exact: true }).click();
    await win.locator('.board-context h1').filter({ hasText: localName }).waitFor();
    assert.equal(await completed.innerText(), '0');
    await apps[0].evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1100, 800));
    await win.waitForFunction(() => innerWidth === 1100);
    await sleep(300);
    const heading = win.locator('.board-viewport .board-context');
    assert.equal(await heading.evaluate((el) => el.scrollWidth > el.clientWidth), false);
    await win.screenshot({
      path: path.join(dir, 'compact.png'),
      clip: { x: 0, y: 0, width: 1100, height: 200 },
    });
    await apps[0].evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1440, 960));
    await win.waitForFunction(() => innerWidth === 1440);
    // Notifications still include the other project's items while this board is empty.
    await bell.hover();
    const hint = win.getByRole('tooltip', { name: '动态', exact: true });
    await hint.waitFor();
    await bell.click();
    await win.locator('.wm-pending-item').waitFor();
    await hint.waitFor({ state: 'hidden' });
    const assertScope = async (popup, title) => {
      assert.equal(await popup.locator('.wm-pop-head h2').innerText(), title);
      assert.equal(await popup.locator('.wm-pop-head .project-label').innerText(), '全部项目');
      assert.equal(await popup.locator('.wm-pending-copy .project-label').first().innerText(), 'Cala Test');
    };
    await assertScope(win.locator('.wm-pending-pop'), '动态');
    assert.equal(await win.locator('.activity-row:focus-visible').count(), 0);
    await sleep(320);
    await win.screenshot({
      path: path.join(dir, 'attention.png'),
      clip: { x: 0, y: 0, width: 1440, height: 344 },
    });
    assert.equal(await win.locator('.merge-list .merge-row:visible').count(), 2);
    assert.equal(await bell.locator('strong').innerText(), '6');
    await win.locator('.wm-pending-item').click();
    await win.locator('.session-request').waitFor();
    const request = (await snapshot()).requests.find((r) => r.status === 'pending');
    assert.equal(await win.locator('.session-request').getAttribute('data-request-id'), request.id);
    await win.locator('.session-toolbar .session-back').first().click();
    await win.waitForFunction(() => document.activeElement?.getAttribute('data-panel') === 'attention');
    await win.locator('#project-scopes [title="全部项目"]').click();
    await win.locator('.wm-config-btn').click();
    await win.getByRole('switch', { name: '已完成', exact: true }).click();
    await win.keyboard.press('Escape');
    assert.equal(await phone.locator('.mobile-request').count(), 1);
    await win.getByRole('button', { name: '动态 · 6', exact: true }).click();
    await win.keyboard.press('Escape');
    await win.locator('.wm-pending-pop').waitFor({ state: 'hidden' });
    await bell.press('Enter');
    await win.locator('.wm-pending-item:focus-visible').waitFor();
    // Git and notifications describe the same work independently.
    await win.locator('.unread-result').filter({hasText: '远程设备邀请'}).waitFor();
    assert.equal(await win.locator('.activity-merged').count(), 1);
    const mergedTask = tasks[2];
    await api(base, '/v1/tasks/read', { [mergedTask.id]: mergedTask.unread_event });
    for (const page of [win, phone]) {
      await page.locator('.unread-result').filter({ hasText: '远程设备邀请' }).waitFor({state:'detached'});
      assert.deepEqual(await page.locator('.activity-section .activity-heading strong').allTextContents(),
        ['需要你 · 1', '未读 · 4', '未合入 · 2', '已合入 · 1']);
      assert.equal(await page.locator('.merge-list .activity-dot').count(), 0);
      assert.deepEqual(await page.locator('.merge-list .activity-icon svg').evaluateAll(
        icons => icons.map(icon => icon.innerHTML)), [branch, branch]);
      assert.equal(await page.locator('.activity-merged .merge-row:visible').count(), 0);
      assert.equal(await page.locator('.activity-section + .activity-section').evaluateAll(groups =>
        groups.every(group => getComputedStyle(group).borderTopWidth === '1px')), true);
      await page.locator('.merge-list summary').click();
      assert.equal(await page.locator('.merge-list .merge-row:visible').count(), 0);
      await page.locator('.merge-list summary').click();
      await page.locator('.activity-merged summary').click();
      assert.equal(await page.locator('.merge-row:visible').count(), 3);
      assert.equal(await page.locator('.merge-list').evaluate((e) => e.scrollWidth > e.clientWidth), false);
    }
    const headings = await win.locator('.activity-heading strong').evaluateAll(rows =>
      rows.map(row => row.getBoundingClientRect().left));
    assert.equal(new Set(headings).size, 1);
    const starts = await win.locator('.activity-row .wm-pending-copy').evaluateAll(rows =>
      rows.map(row => row.getBoundingClientRect().left));
    assert.equal(new Set(starts).size, 1);
    await win.mouse.move(400, 200);
    await sleep(450);
    await win.screenshot({ path: path.join(dir, 'desktop.png') });
    await win.locator('.wm-pending-pop').screenshot({ path: path.join(dir, 'queue.png') });
    await phone.screenshot({ path: path.join(dir, 'phone.png') });
    const web = await browser.newPage({ locale: 'zh-CN', viewport: {width: 1280, height: 860}, deviceScaleFactor: 2 });
    web.setDefaultTimeout(10000);
    await web.addInitScript(() => {
      localStorage.setItem('cala.setup.complete', '1');
      localStorage.setItem('cala.workspace.theme', 'dark');
    });
    const webInvite = await api(controller, '/v1/pairing/invites', { local_url: controller });
    await web.goto(controller + '/app');
    await web.getByLabel('配对码', {exact:true}).fill(webInvite.qr_payload.code);
    await web.getByRole('button', {name:'配对',exact:true}).click();
    await web.locator('.space-workspace').waitFor();
    await web.evaluate(() => localStorage.setItem('cala.workspace.locale', 'en'));
    await web.reload();
    await web.locator('.notification-trigger strong').filter({hasText:'5'}).click();
    await web.locator('.activity-merged summary').waitFor();
    await web.mouse.move(400, 200);
    await sleep(350);
    assert.deepEqual(await web.locator('.activity-heading strong').allTextContents(),
      ['Needs You · 1', 'Unread · 4', 'Unmerged · 2', 'Merged · 1']);
    await web.locator('.wm-pending-pop').screenshot({path:path.join(dir,'activity-dark.png')});
    await web.close();
    // Reading all completions clears every blue dot, leaving the two Git rows.
    await win.locator('.activity-heading button').click();
    await win.locator('.unread-result').first().waitFor({state:'detached'});
    assert.equal(await win.locator('.merge-list .merge-row').count(), 2);
    assert.equal(await bell.locator('strong').innerText(), '1');
    for (const p of [win, phone]) {
      await p.locator('.merge-list .merge-row').filter({ hasText: '会话终端' }).click();
      await p.locator('.session-header [data-git=pending]').waitFor({ timeout: 5000 });
      await p.getByRole('heading', { name: more.title, exact: true }).waitFor({ timeout: 3500 });
      await sleep(350);
      const meta = p.locator('.session-header .session-meta');
      assert.equal(await meta.evaluate(el => el.scrollWidth > el.clientWidth), false);
      const title = p.locator('.session-title-text');
      assert.ok(await title.evaluate(el => el.scrollWidth > el.clientWidth && el.clientHeight <= Math.ceil(parseFloat(getComputedStyle(el).lineHeight))));
      if (p === win) {
        const box = await win.locator('.session-page:visible').boundingBox();
        const clip = {...box, height: 210};
        const capture = name => win.screenshot({path: path.join(dir, name + '.png'), clip, scale: 'css', animations: 'disabled'});
        await capture('title-default');
        const before = await meta.boundingBox();
        await title.hover();
        const tip = win.locator('.session-title-tip');
        await tip.waitFor();
        assert.equal(await tip.innerText(), more.title);
        assert.deepEqual(await meta.boundingBox(), before);
        await capture('title-hover');
        await win.mouse.move(0, 0);
        await tip.waitFor({state: 'detached'});
      }
      await p.screenshot({ path: path.join(dir, p === win ? 'session.png' : 'mobile-session.png') });
    }
    await phone.locator('.session-page').getByText(/请直接连接运行该会话的设备/).waitFor();
    assert.equal(await phone.locator('.session-compose').count(), 0);
    assert.equal(await phone.getByText(/HTTP 403/).count(), 0);
    await phone.locator('.session-meta .topic-git code').waitFor();
    await phone.setViewportSize({ width: 320, height: 568 });
    await phone.locator('.session-meta .topic-git code').waitFor({state:'hidden'});
    await phone.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.ok(await phone.locator('.mobile-session-heading').evaluate(el => el.scrollWidth <= el.clientWidth));
    const back = await phone.locator('.mobile-session-heading .session-back').first().boundingBox();
    assert.ok(back.x < 44);
    assert.equal(await phone.locator('.session-meta .topic-git>span').evaluate(el => el.scrollWidth > el.clientWidth), false);
    await phone.screenshot({path: path.join(dir, 'mobile-session-small.png'), animations:'disabled'});
    await phone.setViewportSize({ width: 390, height: 844 });
    // Cross the virtual list threshold before toggling the Done filter again.
    for (const name of ['Website', 'SDK']) {
      const workdir = path.join(dir, name);
      fs.mkdirSync(workdir);
      const project = await api(base, '/v1/projects', { name: 'Cala Test ' + name, workdir, space_id: 'personal' });
      for (let i = 0; i < 25; i++)
        await api(base, '/v1/topics/start', {
          project_id: project.id,
          title: name + ' 无代码变更的方案讨论 ' + i,
          prompt: 'hello',
        });
    }
    let board;
    for (let i = 0; i < 100; i++) {
      board = await snapshot();
      if (board.tasks.filter((t) => t.status === 'completed').length === 55) break;
      await sleep(200);
    }
    assert.equal(board.tasks.filter((t) => t.status === 'completed').length, 55);
    await win.getByRole('button', { name: '动态 · 51', exact: true }).waitFor();
    const newResults = board.tasks.filter(t => t.title.includes('无代码变更的方案讨论'));
    assert.equal(newResults.length, 50);
    await api(base, '/v1/tasks/read', Object.fromEntries(newResults.map(t => [t.id, t.unread_event])));
    await win.getByRole('button', { name: '动态 · 1', exact: true }).waitFor();
    git(repo, 'merge', '-q', '--ff-only', 'origin/main');
    git(repo, 'merge', '-q', '--no-edit', git(a, 'rev-parse', 'HEAD'));
    await expectState(['unpushed', 'dirty', 'merged']);
    await win.locator('.session-header [data-git=unpushed]').waitFor();
    git(repo, 'push', '-q', 'origin', 'main');
    await expectState(['merged', 'dirty', 'merged']);
    await win.getByRole('button', { name: '动态 · 1', exact: true }).waitFor();
    await phone.locator('.session-header [data-git=merged]').waitFor();
    fs.writeFileSync(path.join(a, 'terminal.txt'), 'another change');
    await expectState(['dirty', 'dirty', 'merged']);
    await win.getByRole('button', { name: '动态 · 1', exact: true }).waitFor();
    const other = board.tasks.find((t) => t.title.startsWith('SDK '));
    fs.writeFileSync(path.join(other.worktree, 'new.txt'), 'pending');
    await win.getByRole('button', { name: '动态 · 1', exact: true }).click();
    await win.locator('.merge-list .merge-row').filter({ hasText: other.title }).click({ timeout: 25000 });
    await win.locator('.session-header [data-git=dirty]').waitFor();
    await win.locator('.session-context').filter({ hasText: other.title }).waitFor();
    await win.getByRole('heading', { name: 'hello', exact: true }).waitFor();
    const panel = win.locator('.session-page:visible');
    await panel.locator('.chat-assistant .chat-markdown').first().waitFor();
    await panel.locator('.session-status[data-status=completed]').waitFor();
    assert.equal(await panel.locator('.session-title-text').getAttribute('tabindex'), null);
    const box = await panel.boundingBox();
    await win.screenshot({path: path.join(dir, 'session-status.png'), scale: 'css',
      clip: {...box, height: Math.min(box.height, 264)}, animations: 'disabled'});
    const positions = await panel.evaluate(el => {
      const rect = selector => el.querySelector(selector).getBoundingClientRect();
      const middle = selector => rect(selector).top + rect(selector).height / 2;
      return {
        centers: ['.session-topic-title', '.session-status', '.topic-git'].map(middle),
        left: ['.session-topic-title', '.chat-author', '.chat-assistant .chat-markdown'].map(s => rect(s).left - rect('.session-header').left),
        right: ['.topic-git', '.chat-user'].map(s => rect('.session-header').right - rect(s).right)
      };
    });
    assert.ok(Math.max(...positions.centers) - Math.min(...positions.centers) < 1, JSON.stringify(positions));
    assert.deepEqual(positions.left, [20, 20, 20]);
    assert.deepEqual(positions.right, [20, 20]);
    // The last approval leaves pending merges in Activity, even when opened from another session.
    await bell.click();
    await win.locator('.wm-pending-item').click();
    await win.locator('.session-request .chat-review-actions button').first().click();
    await bell.locator('strong').waitFor({ state: 'detached', timeout: 15000 });
    await win.emulateMedia({ reducedMotion: 'reduce' });
    await win.evaluate(() => localStorage.setItem('cala.workspace.theme', 'dark'));
    await win.reload();
    await win.getByRole('button', { name: '动态', exact: true }).click();
    await win.locator('.merge-list').waitFor();
    assert.equal(await win.locator('.wm-pending-item').count(), 0);
    await win.screenshot({
      path: path.join(dir, 'empty-dark.png'),
      clip: { x: 0, y: 0, width: 1440, height: 340 },
    });
    await win.keyboard.press('Escape');
    const doneList = win.locator('.stage-column[data-stage=SHIPPED] .stage-cards');
    const visibleTopic = () => doneList.evaluate(list => {
      const top = list.getBoundingClientRect().top;
      return [...list.children].find(row => row.getBoundingClientRect().bottom > top)?.dataset.readingId;
    });
    await doneList.evaluate(list => list.scrollTop = list.scrollHeight / 2);
    await sleep(400);
    const previous = await visibleTopic();
    assert.ok(previous);
    await gitFilter.click();
    assert.equal(await doneList.locator(':scope > [data-reading-id]').count(), 3);
    assert.equal(await doneList.evaluate(list => list.scrollTop), 0);
    await gitFilter.click();
    await sleep(400);
    assert.equal(await visibleTopic(), previous);
    await win.mouse.move(400, 200);
    await checkHeadings('dark-reset');
    await gitFilter.click();
    await win.mouse.move(400, 200);
    await checkHeadings('dark-filtered');
    await gitFilter.click();
    await win.locator('.wm-config-btn').click();
    await win.locator('.wm-config-pop').waitFor();
    await win.screenshot({
      path: path.join(dir, 'metrics-dark.png'),
      clip: { x: 0, y: 0, width: 1440, height: 468 },
    });
    await phone.evaluate(() => localStorage.setItem('cala.workspace.theme', 'light'));
    await phone.reload();
    // The iOS host restores the open session on relaunch.
    await phone.locator('.session-page .session-back').first().tap();
    await phone.locator('.mobile-attention .merge-list .merge-row:first-of-type').waitFor();
    assert.equal(await phone.locator('.mobile-request').count(), 0);
    await sleep(400);
    await phone.screenshot({ path: path.join(dir, 'phone-light.png'), animations: 'disabled' });
    await phone.locator('[data-tab=projects]').tap();
    await phone.locator('.mobile-project-stats').first().waitFor();
    assert.equal(await phone.locator('.mobile-project .activity-dot').count(), 0);
    await phone.screenshot({ path: path.join(dir, 'phone-projects.png'), animations: 'disabled' });
    console.log('PASS');
  } catch (e) {
    if (win) await win.screenshot({ path: path.join(dir, 'failure.png') });
    if (phone) await phone.screenshot({ path: path.join(dir, 'phone-error.png') });
    throw e;
  } finally {
    await Promise.all(apps.map((app) => app.close()));
    await browser?.close();
    for (const child of children) child.kill('SIGTERM');
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
