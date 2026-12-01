// One process owns one Task's live page. stdin EOF also closes Chromium.
import { chromium } from 'playwright-core';
import { createInterface } from 'node:readline';

let browser, page;
async function action({ name, arguments: args }) {
  if (name === 'browser_open') {
    const url = new URL(args.url);
    if (!['http:', 'https:'].includes(url.protocol)) throw new Error('Expected an HTTP(S) URL');
    if (!browser) {
      browser = await chromium.launch({ executablePath: process.env.CALA_CHROMIUM_BIN || undefined });
      page = await browser.newPage();
      page.setDefaultTimeout(8000);
    }
    await page.goto(url.href, { waitUntil: 'domcontentloaded', timeout: 20000 });
  } else {
    if (!page) throw new Error('Open this Task browser first');
    if (name === 'browser_screenshot') {
      return { type: 'image', mimeType: 'image/png', data: (await page.screenshot()).toString('base64') };
    }
    if (name === 'browser_click' || name === 'browser_fill') {
      const element = page.getByRole(args.role, { name: args.name, exact: true });
      if (name === 'browser_fill') await element.fill(args.value);
      else await element.click();
    } else if (name !== 'browser_snapshot') throw new Error('Unknown browser action');
  }
  return { url: page.url(), title: await page.title(), snapshot: await page.locator('body').ariaSnapshot() };
}

try {
  for await (const line of createInterface({ input: process.stdin })) {
    let reply;
    try { reply = { result: await action(JSON.parse(line)) }; }
    catch (error) { reply = { error: error.message }; }
    process.stdout.write(JSON.stringify(reply) + '\n');
  }
} finally {
  await browser?.close();
}
