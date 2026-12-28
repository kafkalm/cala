const {uiText,selectLocale}=require('./src/i18n/catalog.cjs');
const {app, BrowserWindow, Menu, dialog, ipcMain, globalShortcut, powerMonitor, systemPreferences} = require('electron');
const path = require('node:path');

const fs = require('node:fs');
const icons = {
  light: path.join(__dirname, '../assets/desktop/cala-light.png'),
  dark: path.join(__dirname, '../assets/desktop/cala.png')
};
let iconMode = 'light';
ipcMain.on('cala:copy-image', ({sender}, x, y) => sender.copyImageAt(x, y));
ipcMain.handle('cala:copy-menu', ({sender}) => new Promise(resolve => {
  Menu.buildFromTemplate([{label: uiText('copy'), click: () => resolve(true)}])
    .popup({window: BrowserWindow.fromWebContents(sender), callback: () => resolve(false)});
}));
ipcMain.handle('cala:reveal-file', (_, file) => {
  if (path.isAbsolute(file)) require('electron').shell.showItemInFolder(file);
});
ipcMain.handle('cala:terminal-path', async (_, file) => {
  if (!path.isAbsolute(file)) throw new Error(file);
  const {shell} = require('electron');
  const stat = await fs.promises.stat(file);
  if ((stat.isFile() && (stat.mode & 0o111)) || /\.(app|command|exe|bat|cmd|sh)$/i.test(file)) {
    shell.showItemInFolder(file);
    return '';
  }
  return shell.openPath(file);
});
let currentWorkspace;
let locked = false;
let screensAsleep = false;
function updateDisplay() {
  if (currentWorkspace && !currentWorkspace.isDestroyed())
    currentWorkspace.webContents.send('cala:display-paused', locked || screensAsleep);
}

let closeKey;
let toolKeys = [];
const nativeClose = process.platform === 'darwin' ? 'Meta+W' : 'Control+W';

function openWorkspace() {
  const window = new BrowserWindow({
    title: 'Cala',
    icon: icons[iconMode],
    width: 1440,
    height: 900,
    backgroundColor: '#101720',
    webPreferences: {preload:path.join(__dirname,"feishu-preload.cjs"), sandbox: true, contextIsolation: true, nodeIntegration: false, webviewTag: true}
  });
  // A focused webview receives input instead of its host. Keep Close local to Cala.
  function workspaceShortcut(event, input, guest = false) {
    if (input.type !== 'keyDown') return;
    const key = input.code === 'Backquote' ? '`' : input.code.startsWith('Key') ? input.code.slice(3) : input.key;
    const chord = [input.meta && 'Meta', input.control && 'Control', input.alt && 'Alt',
      input.shift && 'Shift', key].filter(Boolean).join('+');
    if (guest && toolKeys.includes(chord) && !input.isComposing) {
      event.preventDefault();
      if (!input.isAutoRepeat) window.webContents.send('cala:tool-key', {
        code: input.code, key: input.key, metaKey: input.meta, ctrlKey: input.control,
        altKey: input.alt, shiftKey: input.shift,
      });
      return;
    }
    // A reassigned Cmd+W must not fall through to Electron's Close Window menu.
    if (chord !== nativeClose && chord !== closeKey) return;
    event.preventDefault();
    if (chord === closeKey && !input.isAutoRepeat && !input.isComposing) {
      window.webContents.send('cala:close-current');
    }
  }
  window.webContents.on('before-input-event', workspaceShortcut);
  window.webContents.on('context-menu', (_, {mediaType, x, y, selectionText}) => {
    const image = mediaType === 'image';
    if (!image && !selectionText) return;
    Menu.buildFromTemplate([{
      label: uiText(image ? 'copyImage' : 'copy'),
      click: () => image ? window.webContents.copyImageAt(x, y) : window.webContents.copy(),
    }]).popup({window});
  });
  window.webContents.setWindowOpenHandler(({url}) => {if(/^https?:/.test(url))void require('electron').shell.openExternal(url);return {action:'deny'};});
  window.webContents.on('will-navigate', event => event.preventDefault());
  window.webContents.on('did-attach-webview', (_event, guest) => {
    guest.on('before-input-event', (event, input) => workspaceShortcut(event, input, true));
    guest.setWindowOpenHandler(({url}) => {
      if (/^https?:/.test(url)) void guest.loadURL(url).catch(() => {});
      return {action:'deny'};
    });
  });
  window.webContents.on('dom-ready', updateDisplay);
  window.loadFile(path.join(__dirname, 'dist/index.html'));
  currentWorkspace=window;
  return window;
}
app.whenReady().then(() => {
  if (process.platform === 'darwin') {
    // A dev restart can happen after the screen has already locked.
    locked = powerMonitor.getSystemIdleState(1) === 'locked';
    powerMonitor.on('lock-screen', () => { locked = true; updateDisplay(); });
    powerMonitor.on('unlock-screen', () => { locked = false; updateDisplay(); });
    systemPreferences.subscribeWorkspaceNotification('NSWorkspaceScreensDidSleepNotification', () => {
      screensAsleep = true;
      updateDisplay();
    });
    systemPreferences.subscribeWorkspaceNotification('NSWorkspaceScreensDidWakeNotification', () => {
      screensAsleep = false;
      updateDisplay();
    });
    const speech = path.join(__dirname, 'dist/cala-speech');
    ipcMain.handle('cala:apple-speech', (_event, locale, samples) => {
      if (!fs.existsSync(speech)) return [];
      return new Promise((resolve, reject) => {
        const child = require('node:child_process').execFile(speech, locale ? [locale] : [],
          {timeout: 60000}, (error, output) => {
            if (error) return reject(error);
            if (locale) return resolve(output.trim());
            try { resolve(JSON.parse(output)); } catch (e) { reject(e); }
          });
        child.stdin.on('error', reject);
        child.stdin.end(samples);
      });
    });
    const darkPreference = path.join(app.getPath('userData'), 'dark-dock-icon');
    iconMode = fs.existsSync(darkPreference) ? 'dark' : 'light';
    app.dock.setIcon(icons[iconMode]);
    ipcMain.handle('cala:dock-icon', (_event, mode) => {
      if (mode === undefined || mode === iconMode) return iconMode;
      if (mode === 'dark') fs.writeFileSync(darkPreference, '');
      else if (mode === 'light') fs.rmSync(darkPreference, {force: true});
      else throw new Error(uiText('invalidDock'));
      app.dock.setIcon(icons[mode]);
      iconMode = mode;
      return iconMode;
    });
  }
  const lastWorkdir = path.join(app.getPath('userData'), 'last-workdir');
  let workdir = fs.promises.readFile(lastWorkdir, 'utf8').catch(() => app.getPath('home'));
  ipcMain.handle('cala:pick-workdir', async (event, defaultPath) => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    const {canceled, filePaths} = await dialog.showOpenDialog(owner, {defaultPath:defaultPath || await workdir, properties:defaultPath ? ['openDirectory','createDirectory'] : ['openDirectory']});
    if (canceled || !filePaths.length) return null;
    const directory = filePaths[0];
    if (!defaultPath) {
      workdir = Promise.resolve(directory);
      void fs.promises.writeFile(lastWorkdir, directory).catch(error => console.warn(error.message));
    }
    return {name:path.basename(directory) || directory, path:directory};
  });
  ipcMain.handle('cala:pick-extension', async (event, kind) => {
    const options = kind === 'zip'
      ? {properties:['openFile'], filters:[{name:'ZIP',extensions:['zip']}]}
      : {properties:['openDirectory']};
    const {canceled,filePaths} = await dialog.showOpenDialog(BrowserWindow.fromWebContents(event.sender),options);
    return canceled ? null : filePaths[0];
  });
  const workspace = openWorkspace();
  let voiceKey = '', registered = false;
  function speak() {
    const existing=currentWorkspace&&!currentWorkspace.isDestroyed();
    const win=existing?currentWorkspace:openWorkspace();
    if(win.isMinimized())win.restore();
    if(process.platform==='darwin')app.show();
    win.show();
    win.focus();
    const start=()=>{if(!win.isDestroyed())win.webContents.send('cala:bot-voice')};
    if(win.webContents.isLoadingMainFrame())win.webContents.once('did-finish-load',start);
    else start();
  }
  ipcMain.handle('cala:set-shortcuts', (event, bot, close, tools = []) => {
    if (event.sender !== currentWorkspace?.webContents) return false;
    closeKey = close;
    toolKeys = tools;
    const next = bot.replace('Meta', 'Command');
    if (voiceKey !== next) {
      if (registered) globalShortcut.unregister(voiceKey);
      voiceKey = next;
      registered = !!next && globalShortcut.register(next, speak);
    }
    return registered;
  });
  ipcMain.handle('cala:bot-shortcut',()=>registered);
  ipcMain.handle('cala:microphone-ready',()=>
    !['darwin','win32'].includes(process.platform) || systemPreferences.getMediaAccessStatus('microphone')==='granted');
  app.on('will-quit',()=>{if(registered)globalShortcut.unregister(voiceKey)});
  const feishu=require('./feishu-menu.cjs').installFeishuMenu();
  const setup=require('./setup.cjs').registerSetup();
  ipcMain.on('cala:locale',(event,locale)=>{
    if(event.senderFrame!==event.sender.mainFrame || !selectLocale(locale))return;
    feishu();
    setup();
  });
  app.on('activate', () => {
    if (!BrowserWindow.getAllWindows().length) openWorkspace();
  });
});
app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
