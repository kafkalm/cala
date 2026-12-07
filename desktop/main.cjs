const {app, BrowserWindow, dialog, ipcMain} = require('electron');
const path = require('node:path');

const icon = path.join(__dirname, 'assets/cala-light.png');

function openWorkspace() {
  const window = new BrowserWindow({
    title: 'Cala',
    icon,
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
  if (process.platform === 'darwin') app.dock.setIcon(icon);
  ipcMain.handle('cala:pick-workdir', async event => {
    const owner = BrowserWindow.fromWebContents(event.sender);
    const {canceled, filePaths} = await dialog.showOpenDialog(owner, {properties:['openDirectory']});
    if (canceled || !filePaths.length) return null;
    const directory = filePaths[0];
    return {name:path.basename(directory) || directory, path:directory};
  });
  const workspace = openWorkspace();
  require('./feishu-menu.cjs').installFeishuMenu();
  require('./computer-use.cjs').setupComputerUse(workspace);
  app.on('activate', () => {
    if (!BrowserWindow.getAllWindows().length) openWorkspace();
  });
});
app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
