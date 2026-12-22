// Run with electron tests/close-current.electron.cjs against a running local Core.
const { app } = require('electron');
const { mkdtempSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { setTimeout: sleep } = require('node:timers/promises');

app.setPath('userData', mkdtempSync(join(tmpdir(), 'cala-close-')));
app.once('browser-window-created', (_, win) => {
  const page = win.webContents;
  async function waitFor(condition) {
    for (let i = 0; i < 80; i++) {
      if (await page.executeJavaScript(condition)) return;
      await sleep(100);
    }
    throw Error('Timed out waiting for ' + condition);
  }
  async function close(modifier) {
    for (const type of ['keyDown', 'keyUp']) {
      page.sendInputEvent({ type, keyCode: 'W', modifiers: [modifier] });
    }
    await sleep(250);
  }
  page.once('did-finish-load', async () => {
    try {
      win.focus();
      await waitFor("document.querySelector('.setup-steps button:last-child') !== null");
      await page.executeJavaScript("document.querySelector('.setup-steps button:last-child').click()");
      await sleep(200);
      await page.executeJavaScript("document.querySelector('.setup-primary').click()");
      await waitFor("document.querySelector('.global-tools-trigger') !== null");
      await page.executeJavaScript("document.querySelector('.global-tools-trigger').click()");
      await waitFor("document.querySelectorAll('.global-tools .tool-tab').length === 1");
      await page.executeJavaScript("document.querySelector('.global-tools .tool-add').click()");
      await waitFor("document.querySelectorAll('.tool-add-menu [role=menuitem]').length === 2");
      await page.executeJavaScript("document.querySelectorAll('.tool-add-menu [role=menuitem]')[1].click()");
      await waitFor("document.querySelectorAll('.global-tools .tool-tab').length === 2");
      const modifier = process.platform === 'darwin' ? 'meta' : 'control';
      await close(modifier);
      await waitFor("document.querySelectorAll('.global-tools .tool-tab').length === 1");
      await page.executeJavaScript("document.querySelector('.global-tools-trigger').focus()");
      await close('control');
      await waitFor("!document.querySelector('.global-tools')");
      await close(modifier);
      await waitFor("document.querySelector('.global-tools-trigger') !== null");
      console.log('PASS: two tabs closed and workspace stayed open');
      app.exit(0);
    } catch (error) {
      console.error(error);
      app.exit(1);
    }
  });
});
setTimeout(() => app.exit(1), 30000);
require('../main.cjs');
