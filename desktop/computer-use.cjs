const {app, dialog, Menu, MenuItem} = require('electron');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {createHash} = require('node:crypto');

const run = promisify(execFile);
const version = '0.64.4';
const installerDigest = '97483f4e98e7268ca575cc22d842351aaa4d6101334924e5931b36a049f39417';
const localBin = path.join(os.homedir(), '.local/bin');

async function findDriver() {
  const override = process.env.CALA_CUA_DRIVER_BIN;
  const candidates = override !== undefined ? [override] : [localBin, ...(process.env.PATH || '').split(':')]
    .filter(path.isAbsolute).map(dir => path.join(dir, 'cua-driver'));
  for (const file of candidates.filter(path.isAbsolute)) {
    try {
      if (!(await fs.stat(file)).isFile()) continue;
      await fs.access(file, fs.constants.X_OK);
      return file;
    } catch { /* Try the next installation location. */ }
  }
}

async function install() {
  const url = 'https://github.com/trycua/cua/releases/download/cua-driver-rs-v' + version + '/_install-rust.sh';
  const {stdout} = await run('/usr/bin/curl', ['-fsSL', '--max-time', '60', url], {encoding:'buffer'});
  if (createHash('sha256').update(stdout).digest('hex') !== installerDigest)
    throw Error('下载的安装程序校验失败，请重试。');
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'cala-driver-'));
  try {
    const script = path.join(dir, 'install.sh');
    await fs.writeFile(script, stdout);
    await run('/bin/bash', [script, '--bin-dir', localBin, '--no-connect', '--no-test', '--no-modify-path'],
      {env:{...process.env, CUA_DRIVER_RS_VERSION:version}, timeout: 300000});
  } finally {
    await fs.rm(dir, {recursive:true, force:true});
  }
}

function setupComputerUse(window) {
  if (process.platform !== 'darwin') return;
  const host = new URL(process.env.CALA_URL || 'http://127.0.0.1:4318').hostname;
  if (!['localhost','127.0.0.1','[::1]'].includes(host)) return;
  const marker = path.join(app.getPath('userData'), 'computer-use-onboarding');
  let busy = false;
  async function setup(automatic) {
    if (busy) return;
    busy = true;
    try {
      if (automatic && await fs.stat(marker).then(()=>true,()=>false)) return;
      let driver = await findDriver();
      if (!driver && process.env.CALA_CUA_DRIVER_BIN !== undefined)
        throw Error('CALA_CUA_DRIVER_BIN 应指向可执行文件的绝对路径。');
      const options = {message:'配置桌面操作', detail:'允许 Codex 和 Claude Code 通过 CuaDriver 查看屏幕、操作应用。请在系统设置中为 CuaDriver 打开辅助功能和屏幕录制。稍后也可在「桌面操作」菜单配置。',
        buttons:[driver ? '配置权限' : '安装 Driver 并配置权限','稍后'], cancelId:1};
      const {response} = window.isDestroyed() ? await dialog.showMessageBox(options) : await dialog.showMessageBox(window, options);
      if (response === 0) {
        if (!driver) {
          if (!window.isDestroyed()) window.setProgressBar(2);
          try {
            await install();
          } finally {
            if (!window.isDestroyed()) window.setProgressBar(-1);
          }
          driver = await findDriver();
          if (!driver) throw Error('安装后未找到 cua-driver。');
        }
        await run(driver, ['permissions','grant']);
        await dialog.showMessageBox({message:'桌面操作已就绪', detail:'在此 Mac 上新启动或续接的 Codex 和 Claude Code 会话可以调用 Cua Driver。'});
      }
      await fs.writeFile(marker, '');
    } catch (error) {
      dialog.showErrorBox('桌面操作配置未完成', error.message + '\n可从「桌面操作」菜单重试。');
    } finally { busy = false; }
  }
  const menu = Menu.getApplicationMenu();
  menu.append(new MenuItem({label:'桌面操作', submenu:[{label:'配置 Cua Driver 权限…', click:()=>setup(false)}]}));
  Menu.setApplicationMenu(menu);
  void setup(true);
}

module.exports = {setupComputerUse};
