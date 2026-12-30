// Run from smoke_mesh.py --ui with two iOS clients paired to live Cores.
const { chromium, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const path = require('node:path');
const assert = require('node:assert/strict');
const {
  CALA_URL: base,
  CALA_MESH_HOME: home,
  CALA_MESH_TARGET: host,
  CALA_MESH_INVITE: invitation,
} = process.env;
const images = process.env.CALA_MESH_SHOTS || home;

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
    assert.ok(row.top >= 14 && Math.abs(row.top - row.bottom) < 1);
    assert.ok(row.centered && row.aligned && row.metadata && row.pill && row.fits, JSON.stringify(row));
  }
}

async function exercise() {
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
    web = await chromium.launch({
      executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      headless: true,
    });
    async function pair(invite) {
      const phone = await web.newPage({ ...devices['iPhone 13'], deviceScaleFactor: 1 });
      observe(phone);
      await phone.addInitScript(() => localStorage.setItem('cala.workspace.locale', 'zh-CN'));
      await require('./fixtures/ios.cjs').openIOS(phone, base);
      await phone.locator('.intro-connect').tap();
      await phone.locator('form input').fill(invite);
      await phone.locator('.bot-trigger').tap();
      await phone.locator('.bot-linked-task').first().waitFor();
      return phone;
    }
    const phone = await pair(invitation);
    const peerMessage = phone.locator('.bot-sheet').getByText('环境', { exact: true });
    await peerMessage.waitFor();
    assert.equal(await peerMessage.count(), 1);
    await phone.locator('.bot-linked-task').first().scrollIntoViewIfNeeded();
    await phone.screenshot({ path: path.join(images, 'mesh-task.png') });
    const claim = await fetch(base + '/v1/pairing/invites?mesh=true', {
      method: 'POST',
      headers: { Authorization: 'Bearer ' + process.env.CALA_TOKEN, 'Content-Type': 'application/json' },
      body: '{}',
    });
    assert.ok(claim.ok);
    const otherPhone = await pair(JSON.stringify((await claim.json()).qr_payload));
    await phone.locator('.bot-compose textarea').fill('手机发起');
    await phone.locator('.bot-compose .chat-send').tap();
    await otherPhone.locator('.bot-sheet').getByText('手机发起', { exact: true }).first().waitFor();
    for (const view of [otherPhone, phone]) {
      const draft = view.locator('[data-stream]').filter({ hasText: '正在整理结果。' });
      await draft.waitFor();
      assert.ok(!(await draft.innerText()).includes('<a2'));
      await view.screenshot({ path: path.join(images, view === otherPhone ? 'stream-other.png' : 'stream-ios.png'), scale: 'css' });
    }
    await otherPhone.locator('[data-stream]').waitFor({ state: 'hidden' });
    await phone.locator('[data-stream]').waitFor({ state: 'hidden' });
    await otherPhone.locator('.bot-compose textarea').fill('另一台设备回复');
    await otherPhone.locator('.bot-compose .chat-send').tap();
    await phone.locator('.bot-sheet').getByText('另一台设备回复', { exact: true }).first().waitFor();
    await otherPhone.locator('.bot-work[data-state=running]').waitFor({ state: 'hidden' });
    await otherPhone.screenshot({ path: path.join(images, 'mesh-other.png'), scale: 'css' });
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
    await otherPhone.locator('.ios-bot-nav [data-pane=pulse]').tap();
    await verifyActivity(otherPhone, 'activity-other');
    await otherPhone.locator('.bot-job').filter({ hasText: 'Mesh regression' }).locator('small').click();
    await otherPhone.locator('.session-request').first().waitFor();
    assert.deepEqual(errors, []);
    console.log('paired iOS client sees cross-device chat and linked tasks on', host);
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
  }
}
exercise().catch((e) => {
  console.error(e.message.slice(0, 480));
  process.exitCode = 1;
});
