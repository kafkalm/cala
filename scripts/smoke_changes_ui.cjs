// Run by smoke_preview.py against its real Core, checkout and paired desktop UI.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { chromium } = require('../crates/cala-core/browser/node_modules/playwright-core');
const [, , base, task] = process.argv;

// Measure the visible ink. Centered CSS boxes can still have misaligned glyphs.
async function checkAlignment(button) {
  const png = await button.screenshot({ animations: 'disabled' });
  const [label, count] = await button.evaluate(async (el, data) => {
    const image = new Image();
    image.src = 'data:image/png;base64,' + data;
    await image.decode();
    const { width, height } = image;
    const ctx = new OffscreenCanvas(width, height).getContext('2d');
    ctx.drawImage(image, 0, 0);
    const box = el.getBoundingClientRect();
    const scale = devicePixelRatio;
    function center(text) {
      const rect = text.getBoundingClientRect();
      const x = Math.ceil((rect.left - box.left) * scale);
      const w = Math.floor((rect.right - box.left) * scale) - x;
      const pixels = ctx.getImageData(x, 0, w, height).data;
      // On the light theme, use the darkest pixel in each row. Ignore edge shadows.
      const rows = Array(height).fill(255);
      for (let y = 3 * scale; y < height - 3 * scale; y++) {
        for (let i = y * w; i < (y + 1) * w; i++) {
          rows[y] = Math.min(rows[y], pixels[i * 4 + 1]);
        }
      }
      const ink = value => value < 165;
      const first = rows.findIndex(ink), last = rows.findLastIndex(ink);
      if (first < 0) throw Error('No visible glyphs in ' + text.textContent);
      return (first + last) / (2 * scale);
    }
    return [...el.children].filter(node => node.offsetWidth).map(center);
  }, png.toString('base64'));
  // Half a physical pixel at 2x allows odd and even glyph heights to meet.
  assert.ok(Math.abs(label - count) <= 0.25, `${await button.innerText()} centers: ${label}, ${count}`);
}

async function run() {
  const browser = await chromium.launch({ executablePath: process.env.CALA_CHROMIUM_BIN || undefined });
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 900 }, locale: 'zh-CN', deviceScaleFactor: 2,
      colorScheme: 'light', reducedMotion: 'reduce',
    });
    page.setDefaultTimeout(10000);
    await page.addInitScript(() => localStorage.setItem('cala.setup.complete', '1'));
    await page.goto(base + '/app');
    await page.getByLabel('配对码', { exact: true }).fill(readFileSync(0, 'utf8'));
    await page.getByRole('button', { name: '配对', exact: true }).click();
    await page.locator('[data-board-task="' + task + '"]').first().click();
    await page.locator('.session-expand').click();
    await page.locator('.session-page[data-tools-open=true]').waitFor();
    const buttons = page.locator('.changes-scope button');
    await buttons.last().locator('small').waitFor();
    async function checkSelection(selected) {
      assert.equal(await selected.getAttribute('aria-pressed'), 'true');
      await checkAlignment(buttons.first());
      await checkAlignment(buttons.last());
    }
    await checkSelection(buttons.first());
    await buttons.last().click();
    await checkSelection(buttons.last());
  } finally {
    await browser.close();
  }
}

run().catch(error => { console.error(error); process.exitCode = 1; });
