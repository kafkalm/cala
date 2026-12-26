// Real local host, desktop and paired web client. The extension only reads supplied topic fields.
const { chromium, _electron } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const fs = require('node:fs'),
  path = require('node:path'),
  os = require('node:os');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..'),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-card-'));
const token = require('node:crypto').randomUUID();
let base;
const data = path.join(dir, 'core'),
  profile = path.join(dir, 'desktop');
const repo = path.join(dir, 'project');
const delay = (ms) => new Promise((r) => setTimeout(r, ms));
async function api(route, body, method = body ? 'POST' : 'GET') {
  const res = await fetch(base + route, {
    method,
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
    body: body ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  assert.ok(res.ok, route + ': ' + text);
  return JSON.parse(text);
}
async function until(fn) {
  for (let i = 0; i < 100; i++) {
    if (await fn()) return;
    await delay(120);
  }
  throw Error('Timed out: ' + fn);
}
function writeExtension(id, manifest, script) {
  const folder = path.join(dir, id);
  fs.mkdirSync(folder, { recursive: true });
  fs.writeFileSync(
    path.join(folder, 'extension.json'),
    JSON.stringify({ api_version: 1, id, command: [process.execPath, 'read.cjs'], ...manifest }),
  );
  fs.writeFileSync(path.join(folder, 'read.cjs'), script);
}
(async () => {
  let app, browser, win, phone, core;
  const errors = [];
  console.log(dir);
  try {
    fs.mkdirSync(repo);
    fs.mkdirSync(profile);
    fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
    writeExtension(
      'test.report',
      {
        name: '执行报告',
        author: 'North Labs',
        version: '1.2.0',
        input: 'topic',
        zone: 'footer',
        fields: ['status'],
        preview: [
          { label: '状态', text: '工作中' },
          { label: '报告', text: '生成中' },
        ],
      },
      `
      const fs=require('node:fs'),{targets}=JSON.parse(fs.readFileSync(0,'utf8'));
      fs.appendFileSync('reads',JSON.stringify(targets)+'\\n');
      console.log(JSON.stringify({results:targets.map(({id,status})=>({id,items:[
        {key:'state',label:'状态',text:status},{key:'report',label:'报告',text:status.toUpperCase()}
      ]}))}));`,
    );
    writeExtension(
      'test.source',
      {
        name: '工单编号',
        input: 'source',
        preview: [{ label: 'CAL-21', text: '工单', link: true }],
        origins: ['https://issues.example.org'],
      },
      `
      const {targets}=JSON.parse(require('node:fs').readFileSync(0,'utf8'));
      console.log(JSON.stringify({results:targets.map(({id,url})=>({id,items:[
        {key:'source',label:'CAL-'+new URL(url).pathname.slice(1),text:'工单'}
      ]}))}));`,
    );
    require('node:child_process').execFileSync('zip', ['-qr', 'source.zip', 'test.source'], { cwd: dir });
    core = spawn(path.join(root, 'target/debug/cala-core'), [], {
      cwd: root,
      env: {
        ...process.env,
        CALA_LISTEN: '127.0.0.1:0',
        CALA_DATA_DIR: data,
        CALA_TOKEN: token,
        CALA_DEVICE_NAME: 'Mac mini',
        CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
        CALA_APP_HTML: path.join(root, 'desktop/dist/index.html'),
      },
      stdio: ['ignore', 'ignore', 'pipe'],
    });
    const lines = require('node:readline').createInterface({ input: core.stderr });
    for await (const line of lines) {
      const address = line.match(/listening on (\S+)/);
      if (address) {
        base = 'http://' + address[1];
        break;
      }
      console.error(line);
    }
    assert.ok(base, 'Core failed to start');
    await api('/health');
    const project = await api('/v1/projects', { name: 'Cala Test', space_id: 'personal', workdir: repo });
    const create = (title) => api('/v1/topics', { project_id: project.id, title });
    const card = await create('修复 PDF 导出中文字体丢失');
    const other = await create('优化移动端搜索');
    const github = process.argv.includes('--github');
    const pull = 'https://github.com/cli/cli/pull/1#discussion';
    if (github) {
      for (const url of [pull, 'https://github.com/cli/cli/issues/15353'])
        await api('/v1/topics/' + other.id + '/sources', { url });
    }
    await api('/v1/topics/start', {
      project_id: project.id,
      title: '更新结算页的深色外观与间距',
      prompt: 'approve',
    });
    const multi = await api('/v1/topics/start', {
      project_id: project.id,
      title: '同步设计规范并核对桌面与移动端的字号、间距和深色模式',
      prompt: '核对深色模式下的间距',
    });
    await api('/v1/tasks', { topic_id: multi.topic.id, title: '统一移动端与桌面端的字号和行高', prompt: 'hello' });
    await api('/v1/topics/' + multi.topic.id + '/sources', {
      url: 'https://docs.example.org/design',
      label: '设计规范',
    });
    for (let i = 1; i <= 21; i++)
      await api('/v1/topics/' + card.id + '/sources', {
        url: 'https://issues.example.org/' + i,
        label: '移动端工单 ' + i,
      });
    const snapshot = () => api('/v1/workspace/spaces/personal/snapshot');
    const target = async () => (await snapshot()).topics.find((i) => i.id === card.id);
    const route = '/v1/projects/' + project.id + '/card-extensions';
    const defaults = await api(route);
    assert.equal(defaults.filter((p) => p.enabled).length, 6);
    await api(
      route,
      defaults.map(({ id, enabled }) => ({ id, enabled })),
      'PUT',
    );
    assert.ok(!defaults.some(({ id }) => id === 'progress'));
    assert.equal((await target()).card_extensions.total, 21);
    const details = '/v1/topics/' + card.id + '/card-extensions';
    const beforeList = await api(details);
    assert.equal(beforeList.items.length, 21);
    const projectList = await api('/v1/snapshot?projects_only=true');
    assert.deepEqual(Object.keys(projectList), ['projects']);
    assert.deepEqual(await api(details), beforeList, 'reading the project list cleared extension details');
    assert.ok(!(await snapshot()).projects.find((p) => p.id === project.id).card_extensions.includes('progress'));
    app = await _electron.launch({
      executablePath: require('../desktop/node_modules/electron'),
      args: [path.join(root, 'desktop'), '--user-data-dir=' + profile],
      env: { ...process.env, CALA_URL: base, CALA_TOKEN: token },
    });
    win = await app.firstWindow();
    win.setDefaultTimeout(9000);
    win.on('pageerror', (e) => errors.push(e.message));
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1440, 940));
    await win.evaluate(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
    await win.emulateMedia({ colorScheme: 'light' });
    await win.reload();
    const desktopCard = win.locator('#topic-' + card.id);
    const above = '[data-zone=below_title] .extension-expand';
    const below = '[data-zone=footer] .extension-expand';
    await desktopCard.locator(above).waitFor();
    assert.equal((await target()).card_extensions.by_extension.sources.total, 21);
    await desktopCard.locator(above + ' .extension-count:visible').filter({ hasText: /^\+20$/ }).waitFor();
    if (github) {
      const linked = win.locator('#topic-' + other.id);
      const link = linked.locator('a[data-extension=sources]');
      await link.filter({ hasText: 'PR #1 · 已合并' }).waitFor({ timeout: 35000 });
      assert.equal(await link.getAttribute('href'), pull);
      await linked.screenshot({ scale: 'css', path: path.join(dir, 'github.png') });
      await linked.locator(above).click();
      const sources = win.locator('.extension-panel .extension-entry[data-extension=sources]');
      await sources.filter({ hasText: '已关闭' }).waitFor();
      assert.equal(await sources.count(), 2);
      assert.match(await sources.nth(1).innerText(), /Issue #15353/);
      await delay(280);
      await win.locator('.extension-panel').screenshot({ scale: 'css', path: path.join(dir, 'github-panel.png') });
      await win.keyboard.press('Escape');
      await win.locator('.extension-panel').waitFor({ state: 'hidden' });
      console.log('PASS · live GitHub PR and Issue on two original source links');
    }
    await until(async () => (await snapshot()).requests.length === 1);
    const multiCard = win.locator('#topic-' + multi.topic.id);
    await multiCard.locator('.card-task-progress').filter({ hasText: '1/2' }).waitFor();
    await multiCard.locator('[data-zone=footer]').waitFor();
    assert.equal(await multiCard.locator('.card-extension-row').count(), 2);
    assert.equal(await multiCard.locator('.extension-expand').count(), 2);
    assert.equal(await multiCard.locator('[data-extension=progress]').count(), 0);
    assert.equal(await desktopCard.locator('.card-task-progress').count(), 0);
    await delay(320);
    await multiCard.screenshot({ scale: 'css', path: path.join(dir, 'zones.png') });
    await win.screenshot({ scale: 'css', path: path.join(dir, 'builtins.png') });
    const checkFolded = async (page, topic, original, alternate) => {
      await page.emulateMedia({ colorScheme: alternate, reducedMotion: 'reduce' });
      await delay(300);
      await topic.screenshot({ scale: 'css', path: path.join(dir, 'zones-' + alternate + '.png') });
      const heading = topic.locator('.execution-heading');
      await heading.click();
      assert.equal(await topic.locator('.card-extension-row:visible').count(), 0);
      assert.equal(await heading.locator('.card-task-progress:visible').count(), 1);
      await topic.screenshot({ scale: 'css', path: path.join(dir, 'folded-' + alternate + '.png') });
      await heading.click();
      assert.equal(await topic.locator('.card-extension-row:visible').count(), 2);
      await page.emulateMedia({ colorScheme: original, reducedMotion: 'no-preference' });
    };
    await checkFolded(win, multiCard, 'light', 'dark');
    const checkSourceMenu = async (page, topic) => {
      await topic.locator('.topic-more').click();
      if (page === win) {
        const menu = page.getByRole('menu');
        await menu.waitFor();
        const items = await menu.getByRole('menuitem').allTextContents();
        await page.keyboard.press('Escape');
        await menu.waitFor({ state: 'hidden' });
        await topic.locator('.execution-title strong').click({ button: 'right' });
        await menu.waitFor();
        assert.deepEqual(await menu.getByRole('menuitem').allTextContents(), items);
      }
      await page.getByRole('menuitem', { name: '关联来源', exact: true }).click();
      const dialog = page.locator('.topic-sources-dialog');
      await dialog.locator('.topic-source-entry').first().waitFor();
      await dialog.locator('.topic-sources-close').click();
      await dialog.waitFor({ state: 'hidden' });
    };
    await checkSourceMenu(win, multiCard);
    assert.equal(await multiCard.locator('details').first().evaluate(el => el.open), true,
      'refresh after a quick fold and unfold must preserve the last interaction');
    const checkInline = async (page, topic, suffix) => {
      const top = topic.locator('[data-zone=below_title] .extension-panel');
      const bottom = topic.locator('[data-zone=footer] .extension-panel');
      const sessions = topic.locator('.session-tree').first();
      const offset = () =>
        sessions.evaluate(
          (el) => el.getBoundingClientRect().top - el.closest('article').getBoundingClientRect().top,
        );
      const tags = topic.locator('[data-zone=below_title] .card-extension-item:visible');
      const tagTop = () => tags.first().evaluate(el => el.getBoundingClientRect().top - el.closest('article').getBoundingClientRect().top);
      const initialTop = await tagTop();
      const initialOffset = await offset();
      await topic.locator(above).click();
      await top.locator('[data-extension=sources]').waitFor();
      await delay(270);
      assert.ok((await offset()) > initialOffset);
      assert.equal(await tagTop(), initialTop);
      assert.equal(await top.locator('[data-extension=timing]').count(), 0);
      assert.equal(await top.getByRole('button', { name: '关联来源' }).count(), 0);
      assert.equal(await page.locator('[role=dialog]:visible,.topic-sources-popup:visible').count(), 0);
      await topic.screenshot({ scale: 'css', path: path.join(dir, 'inline-title' + suffix + '.png') });
      await topic.locator(below).click();
      await bottom.locator('[data-extension=timing]').waitFor();
      assert.equal(await bottom.locator('[data-extension=sources]').count(), 0);
      assert.equal(await topic.locator('.extension-panel:visible').count(), 2);
      await delay(270);
      await topic.screenshot({ scale: 'css', path: path.join(dir, 'details' + suffix + '.png') });
      await topic.locator(above).click();
      await top.waitFor({ state: 'hidden' });
      assert.equal(await bottom.isVisible(), true);
      await topic.screenshot({ scale: 'css', path: path.join(dir, 'inline-footer' + suffix + '.png') });
      await topic.locator(below).press('Escape');
      await bottom.waitFor({ state: 'hidden' });
      assert.equal(await topic.locator(below).getAttribute('aria-expanded'), 'false');
      assert.equal(await topic.locator(below).evaluate((el) => el === document.activeElement), true);
      for (const key of ['Enter', 'Space', 'Enter']) await topic.locator(below).press(key);
      await bottom.locator('[data-extension=timing]').waitFor();
      await topic.locator(below).click();
      await bottom.waitFor({ state: 'hidden' });
    };
    await checkInline(win, multiCard, '');
    await desktopCard.locator('button.card-extension-item').first().click();
    const device = win.locator('.extension-panel [data-extension=device]');
    await device.waitFor();
    await until(() =>
      device.evaluate((el) => {
        const list = el.parentElement.getBoundingClientRect(),
          row = el.getBoundingClientRect();
        return row.top >= list.top - 1 && row.bottom <= list.bottom + 1;
      }),
    );
    await win.keyboard.press('Escape');
    await win.locator('.extension-panel').waitFor({ state: 'hidden' });
    await win.locator('[data-project-nav="' + project.id + '"]:visible').press('Shift+F10');
    await win.getByRole('menuitem', { name: '项目设置' }).click();
    const settings = win.locator('.extension-settings');
    const follow = win.getByRole('button', { name: '跟随全局', exact: true });
    const customize = win.getByRole('button', { name: '自定义', exact: true });
    const globalRoute = '/v1/card-extensions/defaults';
    const fromGlobal = async () => (await api(route + '?include_defaults=true')).custom === null;
    await win.locator('.extension-mode').waitFor();
    assert.equal(await customize.getAttribute('aria-pressed'), 'true');
    await win.locator('.extension-heading .settings-link').click();
    await win.getByRole('switch', { name: '执行设备', exact: true }).click();
    assert.equal(await win.locator('.project-settings-page .form-submit').count(), 0);
    await until(async () => !(await api(globalRoute)).find(row => row.id === 'device').enabled);
    assert.ok((await api(route)).find(row => row.id === 'device').enabled);
    assert.ok(!(await api('/v1/projects/inspiration/card-extensions')).find(row => row.id === 'device').enabled);
    await win.locator('.settings-breadcrumb').click();
    await follow.click();
    assert.equal(await win.locator('.project-settings-page .form-submit').count(), 0);
    await until(fromGlobal);
    assert.ok(!(await snapshot()).projects.find(row => row.id === project.id).card_extensions.includes('device'));
    await delay(300);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'inherit.png') });
    await win.locator('.settings-navigation').getByRole('button', { name: '通用', exact: true }).click();
    await win.getByRole('button', { name: '卡片扩展', exact: true }).click();
    await win.getByRole('switch', { name: '执行设备', exact: true }).click();
    assert.equal(await win.locator('.project-settings-page .form-submit').count(), 0);
    await until(async () => (await api(route)).find(row => row.id === 'device').enabled);
    await delay(300);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'global.png') });
    await win.locator('.settings-navigation').getByRole('button', { name: 'Space', exact: true }).click();
    const choose = win.locator('.space-connections .settings-segment button').last();
    await choose.click();
    await win.locator('.space-connections button[aria-pressed=true]').filter({hasText:'选择继承'}).waitFor();
    assert.equal(await win.locator('.space-connections .settings-status').count(), 0);
    await win.locator('.settings-back').click();
    await win.locator('[data-project-nav="' + project.id + '"]:visible').press('Shift+F10');
    await win.getByRole('menuitem', { name: '项目设置' }).click();
    await follow.waitFor();
    assert.equal(await follow.getAttribute('aria-pressed'), 'true');
    await customize.click();
    console.log('PASS · global defaults, existing override, reset, subsequent changes and connection feedback');
    // Supply the system file picker selection, leaving installation to the real host.
    await app.evaluate(
      ({ dialog }, files) => {
        dialog.showOpenDialog = async (_, options) => ({
          canceled: false,
          filePaths: [options.properties.includes('openFile') ? files.zip : files.directory],
        });
      },
      { zip: path.join(dir, 'source.zip'), directory: path.join(dir, 'test.report') },
    );
    const installButton = win.locator('.extension-add');
    const modal = win.locator('.extension-install');
    await installButton.click();
    await modal.locator('input').fill('bad repo');
    await modal.getByRole('button', { name: '预览', exact: true }).click();
    await modal.locator('[role=alert]').waitFor();
    await modal.getByRole('button', { name: '取消', exact: true }).click();
    await settings.getByRole('switch', { name: '执行设备', exact: true }).click();
    for (const [tab, name] of [
      ['本地目录', '执行报告'],
      ['ZIP 文件', '工单编号'],
    ]) {
      await installButton.click();
      await modal.getByRole('tab', { name: tab }).click();
      await modal.locator('.extension-file').click();
      await modal.locator('.extension-preview-card').waitFor();
      assert.match(await modal.locator('.extension-package').innerText(), new RegExp(name));
      await delay(250);
      await win.screenshot({ scale: 'css', path: path.join(dir, tab === '本地目录' ? 'install.png' : 'zip.png') });
      assert.ok(!(await api(route)).some((p) => p.name === name));
      await modal.getByRole('button', { name: '安装', exact: true }).click();
      await modal.waitFor({ state: 'hidden' });
      assert.equal(
        await settings.getByRole('switch', { name, exact: true }).getAttribute('aria-checked'),
        'false',
      );
    }
    const prefs = await api(route);
    assert.equal(prefs.length, 8);
    await assert.rejects(
      api(
        route,
        prefs.map((row) => (row.input === 'source' ? { ...row, zone: 'footer' } : row)),
        'PUT',
      ),
      /no independent placement/,
    );
    assert.equal(
      await settings.getByRole('switch', { name: '执行设备', exact: true }).getAttribute('aria-checked'),
      'false',
    );
    assert.ok(fs.lstatSync(path.join(data, 'card-extensions/test.report')).isSymbolicLink());
    assert.ok(!fs.existsSync(path.join(dir, 'test.report/reads')));
    for (const name of ['执行报告', '工单编号']) {
      await settings.getByRole('switch', { name, exact: true }).click();
    }
    const search = win.getByRole('searchbox', { name: '搜索扩展' });
    const filter = win.locator('.extension-filter');
    const menu = win.locator('.extension-filter-popup');
    const order = win.locator('.extension-order');
    const names = async () => {
      await win.locator('.extension-catalog[aria-busy=false]').waitFor();
      return settings.locator('.extension-label>span').allTextContents();
    };
    const combined = win.locator('.extension-preview-card');
    const originalPreview = await combined.innerText();
    const initialNames = [
      'Agent 与模型',
      'Git 合入状态',
      'Token 用量',
      '关联来源',
      '耗时',
      '执行设备',
      '工单编号',
      '执行报告',
    ];
    assert.deepEqual(await names(), initialNames);
    await search.fill('NORTH labs');
    await search.press('Enter');
    assert.deepEqual(await names(), ['执行报告']);
    assert.ok((await api(route)).every((r) => r.id !== 'test.report' || !r.enabled));
    await search.fill('example.org');
    assert.deepEqual(await names(), ['工单编号']);
    await search.fill('github');
    assert.deepEqual(await names(), ['关联来源']);
    await search.fill('git');
    assert.deepEqual(await names(), ['Git 合入状态', '关联来源']);
    await filter.click();
    const option = (name) => menu.getByRole('menuitemradio', { name, exact: true });
    await option('社区').click();
    await option('已启用').click();
    await win.keyboard.press('Escape');
    assert.equal(await settings.count(), 0);
    await win.getByRole('button', { name: '清除筛选' }).click();
    assert.deepEqual(await names(), initialNames);
    await filter.click();
    await option('内置').click();
    await option('未启用').click();
    await win.keyboard.press('Escape');
    assert.deepEqual(await names(), ['执行设备']);
    assert.equal(await combined.innerText(), originalPreview);
    await settings.getByRole('switch', { name: '执行设备' }).press('Space');
    await until(() => search.evaluate((el) => document.activeElement === el));
    await win.getByRole('button', { name: '清除筛选' }).click();
    await settings.getByRole('switch', { name: '执行设备' }).click();
    await filter.click();
    await option('内置').click();
    await option('未启用').click();
    await win.keyboard.press('Escape');
    await order.click();
    assert.equal(await settings.locator('.extension-grip').count(), 7);
    await win.locator('.extension-heading').evaluate((el) => el.scrollIntoView({ block: 'start' }));
    await delay(200);
    const grip = (name) => settings.getByRole('button', { name: '调整 ' + name + ' 的顺序' });
    assert.equal(await settings.locator('[data-id="test.report"]').getAttribute('data-drop'), 'footer');
    assert.equal(await settings.locator('[data-id=progress]').count(), 0);
    assert.equal(await settings.locator('[data-id="test.source"] .extension-grip').count(), 0);
    await grip('执行报告').scrollIntoViewIfNeeded();
    const start = await grip('执行报告').boundingBox(),
      end = await grip('关联来源').boundingBox();
    await win.mouse.move(start.x + 10, start.y + 10);
    await win.mouse.down();
    await win.mouse.move(end.x + 10, end.y + 10, { steps: 15 });
    await win.mouse.up();
    await delay(220);
    assert.match(
      await settings.locator('.extension-setting[data-drop=below_title]').first().innerText(),
      /执行报告/,
    );
    assert.equal(await combined.locator('[data-zone=below_title] [data-extension="test.report"]').count(), 1);
    await grip('Git 合入状态').press('ArrowDown');
    assert.equal(await settings.locator('[data-id=git]').getAttribute('data-drop'), 'footer');
    await grip('Git 合入状态').press('ArrowUp');
    assert.equal(await settings.locator('[data-id=git]').getAttribute('data-drop'), 'below_title');
    await win.screenshot({ scale: 'css', path: path.join(dir, 'reorder.png') });
    assert.match(await win.locator('.extension-preview-card .card-extension-item').first().innerText(), /工作中/);
    assert.ok(!fs.existsSync(path.join(dir, 'test.report/reads')));
    await win.locator('.extension-heading').evaluate((el) => el.scrollIntoView({ block: 'start' }));
    await order.click();
    assert.deepEqual(await names(), ['执行设备']);
    await search.fill('no matching extension');
    await win.getByRole('button', { name: '清除筛选' }).click();
    assert.deepEqual(await names(), initialNames);
    await win.locator('.extension-heading').evaluate((el) => el.scrollIntoView({ block: 'start' }));
    await win.mouse.move(260, 400);
    await delay(240);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'settings.png') });
    const anchorY = (await filter.boundingBox()).y;
    await filter.click();
    await option('社区').click();
    assert.ok(Math.abs((await filter.boundingBox()).y - anchorY) < 2, 'Filter anchor jumped');
    await option('已启用').click();
    await delay(220);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'filters.png') });
    await win.keyboard.press('Escape');
    assert.deepEqual(await names(), ['工单编号', '执行报告']);
    assert.equal(await win.locator('.project-settings-footer').count(), 0);
    await until(async () => (await api(route))[0].id === 'test.report');
    await win.locator('.settings-back').click();
    await until(async () => (await target()).card_extensions?.total === 23);
    await desktopCard
      .getByText(/CAL-1 ·/)
      .first()
      .waitFor();
    const reads = () =>
      fs
        .readFileSync(path.join(data, 'card-extensions/test.report/reads'), 'utf8')
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line));
    for (const batch of reads()) {
      assert.equal(batch.length, new Set(batch.map((t) => t.status)).size);
      for (const target of batch) assert.deepEqual(Object.keys(target).sort(), ['id', 'status']);
    }
    const saved = await api(route);
    assert.equal(saved.find((p) => p.id === 'test.report').zone, 'below_title');
    assert.equal(
      (await snapshot()).projects.find((p) => p.id === project.id).card_extension_zones['test.report'],
      'below_title',
    );
    const before = reads().length;
    const useDefault = saved.map(({ id, enabled }) => ({ id, enabled }));
    await api(route, useDefault, 'PUT');
    assert.equal(
      (await snapshot()).projects.find((p) => p.id === project.id).card_extension_zones['test.report'],
      'footer',
    );
    await api(route, [...saved].reverse(), 'PUT');
    assert.equal((await target()).card_extensions.total, 23);
    await api(route, saved, 'PUT');
    assert.equal((await target()).card_extensions.total, 23);
    assert.equal(reads().length, before);
    await desktopCard.locator(above).click();
    const panel = win.locator('.extension-panel');
    await panel.locator('input').fill('执行报告');
    await until(async () => (await panel.locator('.extension-entry').count()) === 2);
    await panel.locator('input').fill('CAL-21');
    await panel.locator('.extension-entry').filter({ hasText: 'CAL-21' }).waitFor();
    await panel.locator('input').fill('no such ticket');
    await panel.locator('.topic-source-empty').waitFor();
    assert.equal(
      await panel
        .locator('.extension-pin, .extension-pin-count, [data-extension=progress], [role=switch]')
        .count(),
      0,
    );
    await win.keyboard.press('Escape');
    await panel.waitFor({ state: 'hidden' });
    assert.match(await desktopCard.locator('.card-extension-item').first().innerText(), /状态/);
    await multiCard.screenshot({ scale: 'css', path: path.join(dir, 'tags.png') });
    await win.screenshot({ scale: 'css', path: path.join(dir, 'desktop.png') });
    await desktopCard.locator(above).click();
    await panel.locator('.extension-entry').first().waitFor();
    await delay(250);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'expanded.png') });
    await win.keyboard.press('Escape');
    browser = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    phone = await browser.newPage({
      viewport: { width: 390, height: 844 },
      locale: 'zh-CN',
      hasTouch: true,
      colorScheme: 'dark',
    });
    phone.setDefaultTimeout(9000);
    phone.on('pageerror', (e) => errors.push(e.message));
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
    });
    const invite = await api('/v1/pairing/invites', { local_url: base });
    await require('./fixtures/ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.getByLabel('配对码', { exact: true }).fill(JSON.stringify(invite.qr_payload));
    await phone.getByRole('button', { name: '看板', exact: true }).first().click();
    const mobileCard = phone.locator('#topic-' + card.id);
    await phone.locator('.mobile-stages [data-stage=EXECUTING]').click();
    await mobileCard.locator(above).waitFor();
    await delay(320);
    assert.match(await mobileCard.locator('.card-extension-item').first().innerText(), /状态/);
    assert.equal(await mobileCard.locator('.card-extension-item:visible').count(), 1);
    assert.equal(await mobileCard.locator('.extension-count:visible').innerText(), '+22');
    await phone.screenshot({ path: path.join(dir, 'mobile.png') });
    const narrow = phone.locator('#topic-' + multi.topic.id);
    assert.equal(await narrow.locator('.card-task-progress').count(), 1);
    assert.equal(await narrow.locator('[data-zone=below_title] .card-extension-item:visible').count(), 1);
    assert.equal(await narrow.locator('[data-zone=footer] .card-extension-item:visible').count(), 2);
    assert.equal(await narrow.locator('.extension-expand').count(), 2);
    await narrow.screenshot({ path: path.join(dir, 'zones-mobile.png') });
    await checkFolded(phone, narrow, 'dark', 'light');
    await checkSourceMenu(phone, mobileCard);
    await checkInline(phone, narrow, '-mobile');
    await phone.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
    let readsDuringPoll = 0;
    let failFirst = true;
    await phone.route('**/topics/' + card.id + '/card-extensions*', async (request) => {
      if (request.request().method() === 'GET') {
        if (failFirst) {
          failFirst = false;
          await request.abort('failed');
          return;
        }
        readsDuringPoll++;
        await delay(4000); // Let another real board snapshot arrive before the response.
      }
      await request.continue();
    });
    await mobileCard.locator(above).tap();
    const sheet = phone.locator('.extension-panel');
    await sheet.locator('.extension-entry').first().waitFor();
    await sheet.locator('[role=alert]').waitFor();
    await sheet.locator('input').fill('CAL-19');
    await sheet.locator('[role=alert] button').tap();
    await sheet.locator('.extension-loading').waitFor();
    await mobileCard.screenshot({ path: path.join(dir, 'mobile-loading.png') });
    assert.equal(await sheet.getByRole('button', { name: '关联来源' }).count(), 0);
    await delay(240);
    await sheet.locator('.extension-loading').waitFor({ state: 'hidden' });
    assert.equal(await sheet.locator('input').inputValue(), 'CAL-19');
    await sheet.locator('.extension-entry').filter({ hasText: 'CAL-19' }).waitFor();
    await sheet.locator('input').fill('');
    await sheet.locator('.extension-list').evaluate((el) => (el.scrollTop = el.scrollHeight));
    await sheet.locator('.extension-entry').filter({ hasText: 'CAL-21' }).waitFor();
    await sheet.locator('.extension-list').evaluate((el) => (el.scrollTop = 0));
    await mobileCard.screenshot({ path: path.join(dir, 'mobile-panel.png') });
    assert.equal(readsDuringPoll, 1);
    await sheet.locator('input').fill('CAL-2');
    assert.equal(
      await sheet
        .locator('.extension-pin, .extension-pin-count, [data-extension=progress], [role=switch]')
        .count(),
      0,
    );
    assert.equal(await sheet.locator('input').evaluate((el) => getComputedStyle(el).outlineStyle), 'none');
    assert.notEqual(
      await sheet.locator('.extension-search').evaluate((el) => getComputedStyle(el).boxShadow),
      'none',
    );
    await phone.keyboard.press('Escape');
    if (github) {
      await sheet.waitFor({ state: 'hidden' });
      await phone.locator('#topic-' + other.id + ' ' + above).tap();
      const sources = sheet.locator('.extension-entry[data-extension=sources]');
      await sources.filter({ hasText: '已合并' }).waitFor();
      await sources.filter({ hasText: '已关闭' }).waitFor();
      assert.equal(await sources.count(), 2);
      await phone.keyboard.press('Escape');
    }
    await phone.locator('.cala-mobile-dock button[title="项目"]').click();
    await phone.locator('.mobile-settings:visible').click();
    await phone.locator('.settings-advanced > summary').tap();
    assert.equal(await phone.getByRole('button', { name: '卡片扩展', exact: true }).count(), 0);
    await phone.locator('.settings-advanced').getByRole('button', { name: '项目', exact: true }).tap();
    await phone.locator('.settings-project-search input').fill('Cala Test');
    const summary = phone.locator('.settings-project-list .project-summary').filter({ hasText: 'Cala Test' });
    await summary.waitFor();
    assert.equal(await phone.locator('.settings-project-list button,.project-settings-tabs,.extension-grip,.extension-add').count(), 0);
    assert.ok((await api(route)).find(row => row.id === 'usage').enabled);
    await phone.screenshot({ path: path.join(dir, 'mobile-settings.png') });
    await api(
      route,
      prefs.map(({ id }) => ({ id, enabled: false })),
      'PUT',
    );
    await until(async () => !(await desktopCard.locator('.card-extension-row').count()));
    await until(async () => !(await multiCard.locator('.card-extension-row').count()));
    assert.equal(await multiCard.locator('.card-task-progress:visible').count(), 1);
    assert.equal(await multiCard.locator('.extension-expand').count(), 0);
    assert.equal((await target()).source_summary.target_count, 21);
    assert.equal((await snapshot()).requests.length, 1);
    // Search the whole catalog before scrolling, then reveal a second batch.
    for (let index = 1; index <= 56; index++) {
      const id = 'test.check.' + index;
      writeExtension(id, { name: 'Check ' + index, input: 'topic', author: 'Studio', fields: ['git'] }, '');
      fs.renameSync(path.join(dir, id), path.join(data, 'card-extensions', id));
    }
    await win.evaluate(() => localStorage.setItem('cala.workspace.theme', 'dark'));
    await win.reload();
    await win.locator('[data-project-nav="' + project.id + '"]:visible').press('Shift+F10');
    await win.getByRole('menuitem', { name: '项目设置' }).click();
    await search.fill('check 56');
    assert.deepEqual(await names(), ['Check 56']);
    await search.fill('studio');
    assert.equal((await names()).length, 40);
    await settings.locator('.extension-setting').last().scrollIntoViewIfNeeded();
    await until(async () => (await names()).length === 56);
    await search.fill('check 56');
    await win.getByRole('switch', { name: 'Check 56', exact: true }).click();
    await filter.click();
    await option('已启用').click();
    await win.keyboard.press('Escape');
    assert.deepEqual(await names(), ['Check 56']);
    await delay(180);
    const groupHeader = await win.locator('.extension-catalog h3').boundingBox();
    const controls = await win.locator('.extension-tools').boundingBox();
    assert.ok(groupHeader.y > controls.y + controls.height);
    await win.screenshot({ scale: 'css', path: path.join(dir, 'search-dark.png') });
    assert.deepEqual(errors, []);
    console.log(
      'PASS · installation, ZIP, local directory, previews, search, filters, manual order, independent inline zones, two providers, 21 sources, global defaults and project overrides, progress without extensions, approval preserved',
    );
  } catch (e) {
    console.error(errors);
    for (const [p, name] of [
      [win, 'desktop'],
      [phone, 'mobile'],
    ])
      if (p) await p.screenshot({ scale: 'css', path: path.join(dir, name + '-error.png') }).catch(() => {});
    throw e;
  } finally {
    await browser?.close();
    await app?.close();
    core?.kill();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
