const assert = require('node:assert/strict');

module.exports = async ({ win, app, api, shot, panel, pause, chromium, devices, base }) => {
  const badge = '.bot-trigger .bot-unread';
  const count = (page, n) => page.waitForFunction(
    ([selector, n]) => Number(document.querySelector(selector)?.textContent || 0) === n, [badge, n],
  );
  const inbox = async () => (await api('workspace/activity?tab=unread')).unread;
  async function send(text = 'fixture-next') {
    const body = { id: crypto.randomUUID(), text, space: 'personal', project: 'inspiration' };
    const response = await api('bot/send', body);
    assert.deepEqual(await api('bot/send', body), response);
    return response.flow;
  }
  async function until(check) {
    for (let attempt = 0; attempt < 120; attempt++) {
      if (await check()) return;
      await pause(80);
    }
    throw Error(String(check));
  }
  const trigger = win.locator('.bot-trigger');
  const original = await trigger.boundingBox();
  await send('fixture-stream');
  await pause(1500);
  assert.deepEqual(await inbox(), []);
  await count(win, 1);
  await shot(win, 'single');
  async function checkBadge() {
    assert.deepEqual(await trigger.boundingBox(), original);
    const box = await win.locator(badge).boundingBox();
    assert.equal(box.height, 16);
    assert.equal(box.y, original.y - 2);
    assert.equal(box.x + box.width / 2, original.x + original.width / 2 + 10);
    const color = await win.locator(badge).evaluate(el => getComputedStyle(el).backgroundColor);
    const [r, g, b] = color.match(/\d+/g).map(Number);
    assert.ok(b > r && b > g, color);
  }
  await checkBadge();
  console.log('Single streamed reply, blue badge and stable toolbar');
  await win.reload();
  await count(win, 1);
  for (let n = 2; n <= 10; n++) {
    await send(n === 2 ? 'fixture-later' : 'fixture-next');
    await until(async () => (await inbox()).length === n);
  }
  await count(win, 10);
  await shot(win, 'multiple');
  await checkBadge();
  await trigger.hover();
  await checkBadge();
  await panel(win);
  await win.locator('.bot-result').last().waitFor();
  await until(async () => (await inbox()).length < 10);
  await pause(350);
  const left = (await inbox()).length;
  assert.ok(left > 0 && left < 10);
  await count(win, left);
  console.log('Partial read', left);
  await shot(win, 'partial');
  const list = win.locator('.bot-chat-scroll');
  for (let i = 0; i < 10 && await list.evaluate(el => el.scrollTop > 0); i++) {
    await list.evaluate(el => { el.scrollTop -= el.clientHeight / 2; });
    await pause(120);
  }
  await until(async () => !(await inbox()).length);
  await count(win, 0);
  await send();
  await count(win, 1);
  await list.evaluate(el => { el.scrollTop = el.scrollHeight; });
  await count(win, 0);
  await until(async () => !(await inbox()).length);
  await win.evaluate(selector => {
    window.badges = [];
    new MutationObserver(() => {
      if (document.querySelector(selector)) window.badges.push(document.querySelector(selector).textContent);
    }).observe(document.querySelector('.bot-trigger'), { childList: true, subtree: true });
  }, badge);
  await send('fixture-stream');
  await win.locator('[data-stream]').waitFor();
  await win.locator('[data-stream]').waitFor({ state: 'detached' });
  await pause(500);
  assert.deepEqual(await inbox(), []);
  assert.deepEqual(await win.evaluate(() => window.badges), []);
  console.log('Scrolled away, scroll to read and foreground stream passed');
  // Playwright normally keeps every page focused even when its native window is hidden.
  const session = await win.context().newCDPSession(win);
  await session.send('Emulation.setFocusEmulationEnabled', { enabled: false });
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].hide());
  await until(() => win.evaluate(() => document.hidden || !document.hasFocus()));
  await send();
  await until(async () => (await inbox()).length === 1);
  await pause(450);
  assert.equal((await inbox()).length, 1);
  await app.evaluate(({ BrowserWindow }) => {
    const w = BrowserWindow.getAllWindows()[0];
    w.show();
    w.focus();
  });
  await until(async () => !(await inbox()).length);
  await win.keyboard.press('Escape');
  await win.locator('.bot-sheet').waitFor({ state: 'hidden' });
  await send();
  await count(win, 1);
  const web = await chromium.launch({
    executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true,
  });
  try {
    const phone = await web.newPage({ ...devices['iPhone 13'], deviceScaleFactor: 1, reducedMotion: 'reduce' });
    phone.setDefaultTimeout(8000);
    const invite = await api('pairing/invites', { local_url: base });
    await require('./ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await count(phone, 1);
    await shot(phone, 'phone-single');
    await panel(phone);
    await count(win, 0);
    assert.deepEqual(await inbox(), []);
    console.log('Background window, restore and paired iOS read passed');
  } finally {
    await web.close();
  }
};
