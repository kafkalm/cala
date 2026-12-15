const {uiText,selectLocale}=require('./src/i18n/catalog.cjs');
const {app, BrowserWindow, dialog, ipcMain} = require('electron');
const path = require('node:path');

const fs = require('node:fs');
const icons = {
  light: path.join(__dirname, 'assets/cala-light.png'),
  dark: path.join(__dirname, 'assets/cala.png')
};
let iconMode = 'light';

function openWorkspace() {
  const window = new BrowserWindow({
    title: 'Cala',
    icon: icons[iconMode],
    width: 1440,
    height: 900,
    backgroundColor: '#101720',
    webPreferences: {preload:path.join(__dirname,"feishu-preload.cjs"), sandbox: true, contextIsolation: true, nodeIntegration: false, webviewTag: true}
  });
  window.webContents.setWindowOpenHandler(({url}) => {if(/^https?:/.test(url))void require('electron').shell.openExternal(url);return {action:'deny'};});
  window.webContents.on('will-navigate', event => event.preventDefault());
  window.webContents.on('did-attach-webview', (_event, guest) => {
    guest.setWindowOpenHandler(({url}) => {
      if (/^https?:/.test(url)) void guest.loadURL(url).catch(() => {});
      return {action:'deny'};
    });
  });
  window.loadFile(path.join(__dirname, '../docs/design/workspace/preview.html'));
  return window;
}
app.whenReady().then(() => {
  if (process.platform === 'darwin') {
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
  ipcMain.handle('cala:pick-workdir', async event => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    const {canceled, filePaths} = await dialog.showOpenDialog(owner, {defaultPath:await workdir, properties:['openDirectory']});
    if (canceled || !filePaths.length) return null;
    const directory = filePaths[0];
    workdir = Promise.resolve(directory);
    void fs.promises.writeFile(lastWorkdir, directory).catch(error => console.warn(error.message));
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
