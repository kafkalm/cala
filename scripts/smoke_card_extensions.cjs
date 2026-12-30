// The iOS client renders cards from a Core with local and ZIP extensions.
const { chromium } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const fs = require('node:fs'),
  path = require('node:path'),
  os = require('node:os');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..'),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-card-'));
const token = require('node:crypto').randomUUID();
let base;
const data = path.join(dir, 'core');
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
  let browser, phone, core;
  const errors = [];
  console.log(dir);
  try {
    fs.mkdirSync(repo);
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
    const above = '[data-zone=below_title] .extension-expand';
    const below = '[data-zone=footer] .extension-expand';
    assert.equal((await target()).card_extensions.by_extension.sources.total, 21);
    await until(async () => (await snapshot()).requests.length === 1);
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
    const checkSourceMenu = async (page, topic) => {
      await topic.locator('.topic-more').click();
      await page.getByRole('menuitem', { name: '关联来源', exact: true }).click();
      const dialog = page.locator('.topic-sources-dialog');
      await dialog.locator('.topic-source-entry').first().waitFor();
      await dialog.locator('.topic-sources-close').click();
      await dialog.waitFor({ state: 'hidden' });
    };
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
    const globalRoute = '/v1/card-extensions/defaults';
    const withoutDevice = defaults.map(row => row.id === 'device' ? { ...row, enabled: false } : row);
    await api(globalRoute, withoutDevice, 'PUT');
    assert.ok((await api(route)).find(row => row.id === 'device').enabled);
    assert.ok(!(await api('/v1/projects/inspiration/card-extensions')).find(row => row.id === 'device').enabled);
    await api(route, undefined, 'DELETE');
    assert.equal((await api(route + '?include_defaults=true')).custom, null);
    assert.ok(!(await snapshot()).projects.find(row => row.id === project.id).card_extensions.includes('device'));
    await api(globalRoute, defaults, 'PUT');
    assert.ok((await api(route)).find(row => row.id === 'device').enabled);
    await api(route, withoutDevice, 'PUT');
    for (const [kind, name] of [['zip', 'source.zip'], ['directory', 'test.report']]) {
      const { ticket } = await api('/v1/card-extensions/inspect', { kind, value: path.join(dir, name) });
      await api('/v1/card-extensions/install', { ticket });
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
    assert.ok(fs.lstatSync(path.join(data, 'card-extensions/test.report')).isSymbolicLink());
    assert.ok(!fs.existsSync(path.join(dir, 'test.report/reads')));
    const report = prefs.find(p => p.id === 'test.report');
    const source = prefs.find(p => p.id === 'test.source');
    await api(route, [
      { ...report, enabled: true, zone: 'below_title' },
      { ...source, enabled: true },
      ...prefs.filter(p => p !== report && p !== source),
    ], 'PUT');
    await until(async () => (await api(route))[0].id === 'test.report');
    await until(async () => (await target()).card_extensions?.total === 23);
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
    const mobileCard = phone.locator('[id^="topic-"][id*="' + card.id + '"]');
    await phone.locator('.mobile-stages [data-stage=EXECUTING]').click();
    await mobileCard.locator(above).waitFor();
    await delay(320);
    assert.match(await mobileCard.locator('.card-extension-item').first().innerText(), /状态/);
    assert.equal(await mobileCard.locator('.card-extension-item:visible').count(), 1);
    assert.equal(await mobileCard.locator('.extension-count:visible').innerText(), '+22');
    await phone.screenshot({ path: path.join(dir, 'mobile.png') });
    const narrow = phone.locator('[id^="topic-"][id*="' + multi.topic.id + '"]');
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
      await phone.locator('[id^="topic-"][id*="' + other.id + '"] ' + above).tap();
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
    assert.equal((await target()).source_summary.target_count, 21);
    assert.equal((await snapshot()).requests.length, 1);
    assert.deepEqual(errors, []);
    console.log('PASS iOS cards with ZIP and directory extensions, 21 sources, search, retry and settings');
  } catch (e) {
    console.error(errors);
    if (phone) await phone.screenshot({ scale: 'css', path: path.join(dir, 'mobile-error.png') }).catch(() => {});
    throw e;
  } finally {
    await browser?.close();
    core?.kill();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
