// Exercise the settings thumbnails that are only loaded as their menus open.
const { withCore } = require('./core.cjs');
const { native } = require('./native.cjs');
const { electron } = require('./electron.cjs');
const { sample } = require('./performance.cjs');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

async function gpuiRun(ctx) {
  const seen = [];
  const steps = [
    'wait=800 wait=1400 probe=board',
    'click=206,836 wait=1220 expect=settings:0 probe=settings',
    'click=1210,676 wait=880 expect=preference:true probe=dock key=escape wait=365',
    'click=1210,553 wait=1090 expect=preference:true probe=flags key=escape wait=365',
    'click=333,106 wait=2400 probe=back',
  ];
  await native(ctx, steps.join(' ').split(' '), (phase, pid) => {
    seen.push(phase);
    sample(ctx, phase, [[pid, 'GPUI']]);
  });
  assert.deepEqual(seen, ['board', 'settings', 'dock', 'flags', 'back']);
}

async function electronRun(ctx) {
  await electron(ctx, async ({ app, page, open, one }) => {
    const take = async (name, delay, selector) => {
      await one(selector).waitFor({ state: 'visible' });
      await page.waitForTimeout(delay);
      const ids = await app.evaluate(({ app }) => app.getAppMetrics().map(p => [p.pid, p.type]));
      sample(ctx, name, ids.filter(([pid]) => pid !== ctx.corePid));
    };
    await open();
    await take('board', 2200, '.board-new-topic');
    await page.mouse.click(206, 836);
    await take('settings', 1220, '.settings-navigation');
    for (const [name, y, delay] of [['dock', 676, 880], ['flags', 553, 1090]]) {
      await page.mouse.click(1210, y);
      await take(name, delay, '.choice-menu');
      await page.keyboard.press('Escape');
      await one('.choice-menu').waitFor({state: 'hidden'});
      await page.waitForTimeout(365);
    }
    await page.mouse.click(333, 106);
    await take('back', 2400, '.board-new-topic');
  });
}

withCore(async ctx => {
  for (let trial = 1; trial <= Number(process.env.TRIALS || 3); trial++) {
    for (const client of trial % 2 ? ['GPUI', 'Electron'] : ['Electron', 'GPUI']) {
      const test = client === 'GPUI' ? gpuiRun : electronRun;
      await test({ ...ctx, client, trial, dir: fs.mkdtempSync(path.join(ctx.dir, 'pref-')) });
    }
  }
}).catch(e => { console.error(e); process.exitCode = 1; });
