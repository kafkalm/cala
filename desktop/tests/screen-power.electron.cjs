// macOS: run against an isolated local Core after build:desktop.
const { app, powerMonitor, systemPreferences } = require('electron');
const { once } = require('node:events');
const assert = require('node:assert/strict');
const { setTimeout: wait } = require('node:timers/promises');

assert(process.env.CALA_DATA_DIR && process.env.CALA_URL && process.env.CALA_URL !== 'http://127.0.0.1:4318');
app.setPath('userData', require('node:path').join(process.env.CALA_DATA_DIR, 'electron'));
app.once('browser-window-created', (_, win) => {
  const js = source => win.webContents.executeJavaScript(source);
  async function check(label, paused) {
    await wait(250);
    const time = () => js('document.querySelector("#power-test").getAnimations()[0].currentTime');
    const start = await time();
    await wait(500);
    const elapsed = Math.round(await time() - start);
    console.log(label, elapsed, 'ms');
    assert.equal(elapsed === 0, paused, label);
  }
  win.webContents.once('did-finish-load', async () => {
    try {
      const addIcon = () => js(`document.body.insertAdjacentHTML('beforeend',
        '<svg id="power-test" class="project-working-icon" width="12" height="12"><path d="M0 0L12 12" stroke="red"/></svg>')`);
      await addIcon();
      await check('active', false);
      systemPreferences.postWorkspaceNotification('NSWorkspaceScreensDidSleepNotification', {});
      await check('display asleep', true);
      systemPreferences.postWorkspaceNotification('NSWorkspaceScreensDidWakeNotification', {});
      await check('display awake', false);
      powerMonitor.emit('lock-screen');
      await check('locked', true);
      const loaded = once(win.webContents, 'did-finish-load');
      win.reload();
      await loaded;
      await addIcon();
      await check('reloaded while locked', true);
      const health = await fetch(new URL('/health', process.env.CALA_URL));
      assert(health.ok || health.status === 401);
      systemPreferences.postWorkspaceNotification('NSWorkspaceScreensDidSleepNotification', {});
      systemPreferences.postWorkspaceNotification('NSWorkspaceScreensDidWakeNotification', {});
      await check('awake but locked', true);
      powerMonitor.emit('unlock-screen');
      await check('unlocked', false);
      app.exit(0);
    } catch (error) {
      console.error(error);
      app.exit(1);
    }
  });
});
setTimeout(() => app.exit(1), 15000);
require('../main.cjs');
