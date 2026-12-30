// Exercise two Core instances, a temporary Git remote and a paired iOS client.
const { chromium } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..'),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-merge-ui-')),
  token = 'cala-merge-ui-token-0000000000000',
  children = [];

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
    },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  children.push(child);
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(base + '/health', { headers: { Authorization: 'Bearer ' + token } })).ok) return base;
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
  let browser, phone;
  try {
    console.log(dir);
    const base = await start('Mac mini', 43965),
      repo = path.join(dir, 'repo'),
      remote = path.join(dir, 'remote');
    git(dir, 'init', '-q', '--bare', '-b', 'main', remote);
    git(dir, 'init', '-q', '-b', 'main', repo);
    git(repo, 'config', 'user.name', 'Test');
    git(repo, 'config', 'user.email', 'test@example.com');
    git(repo, 'commit', '-q', '--allow-empty', '-m', 'test(merge): initialize fixture');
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
      git(tree, 'commit', '-qm', 'test(merge): edit fixture');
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
    const peerInvite = await api(base, '/v1/pairing/invites?mesh=true', { local_url: base });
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
    browser = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    phone = await browser.newPage({ viewport: { width: 390, height: 844 }, locale: 'zh-CN', hasTouch: true });
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      if (!localStorage.getItem('cala.workspace.theme')) localStorage.setItem('cala.workspace.theme', 'dark');
    });
    const invitation = await api(controller, '/v1/pairing/invites?mesh=true', { local_url: controller });
    await require('./fixtures/ios.cjs').openIOS(phone, controller);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invitation.qr_payload));
    await phone.locator('.merge-list .merge-row:first-of-type').waitFor({ timeout: 8000 });
    await phone.locator('[data-tab=board]').tap();
    await phone.locator('.mobile-stages [data-stage=SHIPPED]').tap();
    const done = phone.locator('.stage-column[data-stage=SHIPPED]');
    const filter = done.getByRole('button', { name: '未合入 2' });
    const rows = done.locator('.stage-cards > [data-reading-id]');
    await filter.waitFor();
    assert.equal(await rows.count(), 4);
    // Measure layout independently of the touch press animation and the lane swipe.
    const filterLayout = () => filter.evaluate(el => [el.offsetLeft, el.offsetTop, el.offsetWidth, el.offsetHeight]);
    const before = await filterLayout();
    assert.equal(await done.locator('.done-all').getAttribute('aria-pressed'), 'true');
    await filter.tap();
    assert.equal(await filter.getAttribute('aria-pressed'), 'true');
    assert.equal(await rows.count(), 2);
    assert.equal(await done.locator('.stage-count').innerText(), '4');
    assert.equal(await done.locator('.stage-heading').evaluate(el => el.scrollWidth > el.clientWidth), false);
    await phone.waitForFunction(() =>
      document.querySelector('.unmerged-filter[aria-pressed=true]')?.getAnimations().length === 0);
    await phone.screenshot({ path: path.join(dir, 'done-mobile.png'), animations: 'disabled' });
    assert.deepEqual(await filterLayout(), before);
    await done.getByRole('button', { name: '全部', exact: true }).tap();
    assert.equal(await rows.count(), 4);
    const branch = await filter.locator('svg').innerHTML();
    await phone.locator('[data-tab=attention]').tap();
    const request = (await snapshot()).requests.find((r) => r.status === 'pending');
    assert.equal(await phone.locator('.mobile-request').count(), 1);
    // Git and notifications describe the same work independently.
    await phone.locator('.unread-result').filter({hasText: '远程设备邀请'}).waitFor();
    assert.equal(await phone.locator('.activity-merged').count(), 1);
    const mergedTask = tasks[2];
    await api(base, '/v1/tasks/read', { [mergedTask.id]: mergedTask.unread_event });
    await phone.locator('.unread-result').filter({ hasText: '远程设备邀请' }).waitFor({state:'detached'});
    assert.deepEqual(await phone.locator('.activity-section .activity-heading strong').allTextContents(),
      ['需要你 · 1', '未读 · 4', '未合入 · 2', '已合入 · 1']);
    assert.equal(await phone.locator('.merge-list .activity-dot').count(), 0);
    assert.deepEqual(await phone.locator('.merge-list .activity-icon svg').evaluateAll(
      icons => icons.map(icon => icon.innerHTML)), [branch, branch]);
    assert.equal(await phone.locator('.activity-merged .merge-row:visible').count(), 0);
    assert.equal(await phone.locator('.activity-section + .activity-section').evaluateAll(groups =>
      groups.every(group => getComputedStyle(group).borderTopWidth === '1px')), true);
    await phone.locator('.merge-list summary').click();
    assert.equal(await phone.locator('.merge-list .merge-row:visible').count(), 0);
    await phone.locator('.merge-list summary').click();
    await phone.locator('.activity-merged summary').click();
    assert.equal(await phone.locator('.merge-row:visible').count(), 3);
    assert.equal(await phone.locator('.merge-list').evaluate((e) => e.scrollWidth > e.clientWidth), false);
    await phone.screenshot({ path: path.join(dir, 'phone.png') });
    // Reading all completions clears every blue dot, leaving the two Git rows.
    await phone.locator('.activity-heading button').click();
    await phone.locator('.unread-result').first().waitFor({state:'detached'});
    assert.equal(await phone.locator('.merge-list .merge-row').count(), 2);
    await phone.locator('.merge-list .merge-row').filter({ hasText: '会话终端' }).click();
    await phone.locator('.session-header [data-git=pending]').waitFor({ timeout: 5000 });
    await phone.getByRole('heading', { name: more.title, exact: true }).waitFor({ timeout: 3500 });
    await sleep(350);
    const meta = phone.locator('.session-header .session-meta');
    assert.equal(await meta.evaluate(el => el.scrollWidth > el.clientWidth), false);
    const title = phone.locator('.session-title-text');
    assert.ok(await title.evaluate(el => el.scrollWidth > el.clientWidth && el.clientHeight <= Math.ceil(parseFloat(getComputedStyle(el).lineHeight))));
    await phone.screenshot({ path: path.join(dir, 'mobile-session.png') });
    await phone.locator('.session-compose').waitFor();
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
    // Check status updates while the board exceeds its virtualization threshold.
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
    const newResults = board.tasks.filter(t => t.title.includes('无代码变更的方案讨论'));
    assert.equal(newResults.length, 50);
    await api(base, '/v1/tasks/read', Object.fromEntries(newResults.map(t => [t.id, t.unread_event])));
    git(repo, 'merge', '-q', '--ff-only', 'origin/main');
    git(repo, 'merge', '-q', '-m', 'test(merge): integrate fixture', git(a, 'rev-parse', 'HEAD'));
    await expectState(['unpushed', 'dirty', 'merged']);
    await phone.locator('.session-header [data-git=unpushed]').waitFor();
    git(repo, 'push', '-q', 'origin', 'main');
    await expectState(['merged', 'dirty', 'merged']);
    await phone.locator('.session-header [data-git=merged]').waitFor();
    fs.writeFileSync(path.join(a, 'terminal.txt'), 'another change');
    await expectState(['dirty', 'dirty', 'merged']);
    await phone.locator('.session-header [data-git=dirty]').waitFor();
    await api(base, '/v1/tasks/' + request.task_id + '/requests/' + request.id + '/respond', {
      response: { kind: 'approval', action_id: 'accept' },
    });
    for (let i = 0; i < 100; i++) {
      const task = (await snapshot()).tasks.find(t => t.id === request.task_id);
      if (task.status === 'completed') {
        await api(base, '/v1/tasks/read', { [task.id]: task.unread_event });
        break;
      }
      await sleep(100);
    }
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
    if (phone) await phone.screenshot({ path: path.join(dir, 'phone-error.png') });
    throw e;
  } finally {
    await browser?.close();
    for (const child of children) child.kill('SIGTERM');
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
