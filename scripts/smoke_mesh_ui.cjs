// Run from smoke_mesh.py --ui. Electron, browser and WK resource all use live Cores.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {
  CALA_URL: base,
  CALA_MESH_HOME: home,
  CALA_MESH_TARGET: host,
  CALA_MESH_INVITE: invitation,
} = process.env;
const profile = path.join(home, 'electron');
const images = process.env.CALA_MESH_SHOTS || home;
const root = path.resolve(__dirname, '..');

async function verifyActivity(page, name) {
  const section = page.locator('.bot-pulse .bot-section').first();
  const task = section.locator('.bot-job').filter({ hasText: 'Mesh regression' });
  await task.waitFor();
  await section.locator('.bot-job').filter({ hasText: '登录回归' }).waitFor();
  const device = task.locator('.bot-task-device');
  assert.equal(await device.innerText(), 'Mac mini');
  assert.equal(await device.locator('svg').count(), 1);
  assert.equal(await task.locator('.bot-activity-title').innerText(), 'Mesh regression');
  assert.equal(await task.locator('.bot-activity-project').innerText(), 'Inspiration');
  await section.screenshot({ path: path.join(images, name + '.png'), scale: 'css', animations: 'disabled' });
  const layout = await section.locator('.bot-job').evaluateAll((rows) =>
    rows.map((row) => {
      const box = (selector) => row.querySelector(selector).getBoundingClientRect();
      const center = (rect) => (rect.top + rect.bottom) / 2;
      const bounds = row.getBoundingClientRect();
      const title = box('.bot-activity-title');
      const project = box('.bot-activity-project');
      const device = row.querySelector('.bot-task-device > span');
      const badge = row.querySelector(':scope > small');
      const status = badge.getBoundingClientRect();
      const arrow = box(':scope > svg:last-child');
      const divider = getComputedStyle(row, '::before');
      return {
        textStart: title.left - bounds.left,
        statusEnd: bounds.right - status.right,
        top: title.top - bounds.top,
        bottom: bounds.bottom - project.bottom,
        centered: [box(':scope > svg:first-child'), box('.bot-activity-label'), status, arrow].every(
          (rect) => Math.abs(center(rect) - center(bounds)) < 1,
        ),
        aligned:
          Math.abs(title.left - project.left) < 1 &&
          (divider.content === 'none' || Math.abs(bounds.left + parseFloat(divider.left) - title.left) < 1),
        metadata:
          title.bottom < project.top &&
          project.right < box('.bot-task-device').left &&
          Math.abs(center(project) - center(box('.bot-task-device > svg'))) < 1 &&
          Math.abs(center(project) - center(device.getBoundingClientRect())) < 1,
        pill:
          parseFloat(getComputedStyle(badge).borderRadius) >= status.height / 2 &&
          status.left - title.right >= 9 &&
          arrow.left - status.right >= 6,
        fits: [device, badge, row].every((el) => el.scrollWidth <= el.clientWidth),
      };
    }),
  );
  for (const row of layout) {
    assert.equal(row.textStart, layout[0].textStart);
    assert.equal(row.statusEnd, layout[0].statusEnd);
    assert.ok(row.top >= (name.includes('mobile') ? 14 : 12) && Math.abs(row.top - row.bottom) < 1);
    assert.ok(row.centered && row.aligned && row.metadata && row.pill && row.fits, JSON.stringify(row));
  }
}

async function exercise() {
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
  const app = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args: [path.join(root, 'desktop'), '--user-data-dir=' + profile],
    env: { ...process.env, CALA_APP_HTML: path.join(root, 'desktop/dist/index.html') },
  });
  let web;
  const pages = [],
    errors = [];
  function observe(page) {
    pages.push(page);
    page.setDefaultTimeout(12000);
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('response', (r) => {
      if (r.status() >= 400 && r.url().includes('/workspace/v2'))
        console.log(r.status(), new URL(r.url()).pathname);
    });
  }
  try {
    const win = await app.firstWindow();
    observe(win);
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setContentSize(1440, 900));
    await win.waitForLoadState('domcontentloaded');
    await win.evaluate(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
    await win.reload();
    await win.locator('.bot-trigger').click();
    await win.locator('.bot-linked-task').first().waitFor();
    await win.locator('.bot-sheet').getByText('环境', { exact: true }).first().waitFor();
    await verifyActivity(win, 'activity-desktop');
    console.log('Electron sees both owners');
    web = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    const phone = await web.newPage({ ...devices['iPhone 13'], deviceScaleFactor: 1 });
    observe(phone);
    await phone.addInitScript(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
    await require('./fixtures/ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(invitation);
    await phone.locator('.bot-trigger').tap();
    await phone.locator('.bot-linked-task').first().waitFor();
    const peerMessage = phone.locator('.bot-sheet').getByText('环境', { exact: true });
    await peerMessage.waitFor();
    assert.equal(await peerMessage.count(), 1);
    await phone.locator('.bot-linked-task').first().scrollIntoViewIfNeeded();
    await phone.screenshot({ path: path.join(images, 'mesh-task.png') });
    await phone.locator('.bot-compose textarea').fill('手机发起');
    await phone.locator('.bot-compose .chat-send').tap();
    await win.locator('.bot-sheet').getByText('手机发起', { exact: true }).first().waitFor();
    for (const view of [win, phone]) {
      const draft = view.locator('[data-stream]').filter({ hasText: '正在整理结果。' });
      await draft.waitFor();
      assert.ok(!(await draft.innerText()).includes('<a2'));
      await view.screenshot({ path: path.join(images, view === win ? 'stream-desktop.png' : 'stream-ios.png'), scale: 'css' });
    }
    await win.locator('[data-stream]').waitFor({ state: 'hidden' });
    await phone.locator('[data-stream]').waitFor({ state: 'hidden' });
    await win.locator('.bot-compose textarea').fill('桌面回复');
    await win.locator('.bot-compose textarea').press('Enter');
    await phone.locator('.bot-sheet').getByText('桌面回复', { exact: true }).first().waitFor();
    await win.locator('.bot-work[data-state=running]').waitFor({ state: 'hidden' });
    await win.screenshot({ path: path.join(images, 'mesh-desktop.png'), scale: 'css' });
    await phone.screenshot({ path: path.join(images, 'mesh-phone.png') });
    await phone.locator('.ios-bot-nav [data-pane=pulse]').tap();
    await verifyActivity(phone, 'activity-mobile');
    await phone.emulateMedia({ colorScheme: 'dark' });
    await phone.locator('.workspace-app[data-theme=dark]').waitFor();
    await verifyActivity(phone, 'activity-mobile-dark');
    await phone.emulateMedia({ colorScheme: 'light' });
    await phone.locator('.workspace-app[data-theme=light]').waitFor();
    await phone.locator('.ios-bot-bar button').last().tap();
    await phone.locator('.bot-linked-task').first().tap();
    await phone.locator('.session-request').first().waitFor();
    await phone
      .locator('.session-request')
      .first()
      .evaluate((el) => Promise.all(el.getAnimations({ subtree: true }).map((a) => a.finished)));
    await phone.waitForTimeout(400);
    await phone.screenshot({ path: path.join(images, 'mesh-approval.png') });
    console.log('phone opens remote approval via linked task');
    const browser = await web.newPage();
    observe(browser);
    const claim = await fetch(base + '/v1/pairing/invites?mesh=true', {
      method: 'POST',
      headers: { Authorization: 'Bearer ' + process.env.CALA_TOKEN, 'Content-Type': 'application/json' },
      body: '{}',
    });
    const {
      qr_payload: { code },
    } = await claim.json();
    const grant = await fetch(base + '/v1/pairing/claim', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ device_name: 'Chrome', code }),
    });
    await browser.addInitScript(
      (token) => {
        localStorage.setItem('cala.setup.complete', '1');
        localStorage.setItem('cala.workspace.theme', 'dark');
        sessionStorage.setItem('cala.mobile.deviceToken', token);
      },
      (await grant.json()).token,
    );
    await browser.goto(base + '/app');
    await browser.locator('.bot-trigger').click();
    await browser.locator('.bot-sheet').getByText('手机发起', { exact: true }).first().waitFor();
    await browser.locator('.bot-linked-task').first().waitFor();
    await verifyActivity(browser, 'activity-browser');
    await browser.locator('.bot-job').filter({ hasText: 'Mesh regression' }).locator('small').click();
    await browser.locator('.session-request').first().waitFor();
    assert.deepEqual(errors, []);
    console.log('paired browser sees cross-device chat and linked tasks on', host);
  } catch (e) {
    console.error(errors.slice(0, 3));
    for (const [i, p] of pages.entries()) {
      console.log(
        (
          await p
            .locator('body')
            .innerText({ timeout: 1000 })
            .catch(() => '')
        ).slice(-480),
      );
      await p
        .screenshot({ path: path.join(images, 'mesh-debug-' + i + '.png'), timeout: 2500 })
        .catch(() => {});
    }
    throw e;
  } finally {
    await web?.close();
    await app.close();
  }
}
exercise().catch((e) => {
  console.error(e.message.slice(0, 480));
  process.exitCode = 1;
});
