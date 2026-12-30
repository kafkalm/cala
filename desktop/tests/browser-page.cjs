const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require('../../crates/cala-core/browser/node_modules/playwright-core');

const desktop = path.resolve(__dirname, '..');

async function openPage(t, viewport = {width: 800, height: 600}) {
  const browser = await chromium.launch(process.env.CALA_CHROMIUM_BIN
    ? {executablePath: process.env.CALA_CHROMIUM_BIN} : {channel: 'chrome'});
  t.after(() => browser.close());
  const page = await browser.newPage({viewport});
  // Tests use local assets only.
  await page.route(/^https?:/, route => route.abort());
  // A file origin gives Chromium access to IndexedDB.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-browser-'));
  t.after(() => fs.rmSync(dir, {recursive: true, force: true}));
  const file = path.join(dir, 'index.html');
  fs.writeFileSync(file, '<!doctype html><meta charset="utf-8"><body>');
  await page.goto(pathToFileURL(file).href);
  return page;
}

module.exports = {desktop, openPage};
