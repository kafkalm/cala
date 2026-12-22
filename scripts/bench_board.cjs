// Run through bench_workspace.py --suite ui against its isolated, paired Core.
const assert = require('node:assert/strict');
const { chromium } = require('../crates/cala-core/browser/node_modules/playwright-core');
const [, , base, archived] = process.argv;

async function checkArchive(page) {
  await page.locator('.board-overflow-trigger:visible').first().click();
  await page.getByRole('menuitem', { name: '已归档' }).click();
  const rows = page.locator('.archive-topic-row');
  await rows.first().waitFor();
  const panel = page.locator('.topic-archive-page');
  const bottom = () => panel.evaluate((el) => (el.scrollTop = el.scrollHeight));
  const times = [];
  // Each page contains 50 records sharing a timestamp. The final pinned row
  // identifies how much data has arrived without rendering the entire archive.
  for (let loaded = 50; loaded < Number(archived); loaded += 50) {
    const start = Date.now();
    await bottom();
    await page.waitForFunction(
      (index) => document.querySelector('.archive-topic-row:last-child')?.dataset.index === String(index),
      loaded + 49,
    );
    await page.evaluate(
      () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
    );
    times.push(Date.now() - start);
  }
  assert.ok((await rows.count()) < 50, 'loading more pages must not keep their DOM rows');
  console.log(
    'archive mounted rows',
    await rows.count(),
    'last ten page times ms',
    times.slice(-10).join(','),
  );
  await bottom();
  const last = rows.last().locator('.archive-restore');
  await last.focus();
  await page.keyboard.press('Shift+Tab');
  const active = page.locator('.archive-topic-row:focus-within');
  assert.equal(await active.locator('strong').textContent(), 'Review issue 2');
  await page.keyboard.press('Enter');
  await page.waitForFunction(
    () => document.querySelector('.archive-topic-row:focus-within strong')?.textContent === 'Review issue 1',
  );
  assert.ok(await panel.evaluate((el) => el.scrollTop > el.scrollHeight - 2 * el.clientHeight));
  const search = page.locator('.archive-search input');
  await search.fill('Review issue 832');
  await page.waitForFunction(() => document.querySelectorAll('.archive-topic-row').length === 11);
  await search.fill('Review issue 8320');
  await page.waitForFunction(() => document.querySelectorAll('.archive-topic-row').length === 1);
  await page.locator('.archive-restore').click();
  await page.waitForFunction(
    () =>
      document.activeElement.matches('.archive-search input') &&
      !document.querySelector('.archive-topic-row'),
  );
}

async function run() {
  const browser = await chromium.launch({
    executablePath:
      process.env.CALA_CHROMIUM_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  });
  try {
    const page = await browser.newPage({ locale: 'zh-CN', viewport: { width: 1440, height: 940 } });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.addInitScript((token) => {
      localStorage.setItem('cala.setup.complete', '1');
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      sessionStorage.setItem('cala.mobile.deviceToken', token);
    }, process.env.CALA_DEVICE_TOKEN);
    const start = Date.now();
    await page.goto(base + '/app');
    const lane = page.locator('[data-stage=SHIPPED] .stage-cards');
    await lane.locator('.board-task-link').first().waitFor();
    const ready = Date.now() - start;
    const rows = await lane.locator('[data-reading-id]').count();
    const frames = await lane.evaluate(async (el) => {
      const samples = [];
      let last = performance.now();
      for (let step = 0; step <= 20; step++) {
        el.scrollTop = (el.scrollHeight * step) / 20;
        await new Promise(requestAnimationFrame);
        const now = performance.now();
        samples.push(now - last);
        last = now;
      }
      return samples;
    });
    const median = frames.sort((a, b) => a - b)[10];
    console.log('first card ms', ready, 'mounted rows', rows, 'frame median ms', median.toFixed(1));
    // Reaching the last item must also work after real row heights replace estimates.
    await lane.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-stage=SHIPPED] .stage-cards');
      const end = list.querySelector('[data-reading-id]:last-child');
      return (
        end?.innerText.includes('Review issue 10000') &&
        end.getBoundingClientRect().top < list.getBoundingClientRect().bottom
      );
    });
    assert.ok(rows > 0 && rows < 50, 'expected only nearby cards to be mounted');
    if (Number(archived)) await checkArchive(page);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}

run().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
