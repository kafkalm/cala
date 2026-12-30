const assert = require('node:assert/strict');

module.exports = async ({ phone, api, shot, panel, pause }) => {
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
  const trigger = phone.locator('.bot-trigger');
  const original = await trigger.boundingBox();
  await send('fixture-stream');
  await pause(1500);
  assert.deepEqual(await inbox(), []);
  await count(phone, 1);
  await shot(phone, 'single');
  await phone.reload();
  await count(phone, 1);
  for (let n = 2; n <= 10; n++) {
    await send(n === 2 ? 'fixture-later' : 'fixture-next');
    await until(async () => (await inbox()).length === n);
  }
  await count(phone, 10);
  await shot(phone, 'multiple');
  assert.deepEqual(await trigger.boundingBox(), original);
  await panel(phone);
  await phone.locator('.bot-result').last().waitFor();
  await until(async () => (await inbox()).length < 10);
  await pause(350);
  const left = (await inbox()).length;
  assert.ok(left > 0 && left < 10);
  console.log('Partial read', left);
  await shot(phone, 'partial');
  const list = phone.locator('.bot-chat-scroll');
  for (let i = 0; i < 10 && await list.evaluate(el => el.scrollTop > 0); i++) {
    await list.evaluate(el => { el.scrollTop -= el.clientHeight / 2; });
    await pause(120);
  }
  await until(async () => !(await inbox()).length);
  await phone.keyboard.press('Escape');
  await phone.locator('.bot-sheet').waitFor({ state: 'hidden' });
  await count(phone, 0);
  console.log('PASS iOS unread badges, reload and partial reads');
};
