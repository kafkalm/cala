const {uiText}=require('./src/i18n/catalog.cjs');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {createHash} = require('node:crypto');

const run = promisify(execFile);
const version = '0.64.4';
const installerDigest = '97483f4e98e7268ca575cc22d842351aaa4d6101334924e5931b36a049f39417';
const localBin = process.env.CUA_DRIVER_RS_INSTALL_DIR || process.env.CUA_DRIVER_RS_BIN_DIR || path.join(os.homedir(), '.local/bin');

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
  const existing = await findDriver();
  const destination = existing || process.env.CALA_CUA_DRIVER_BIN;
  if (destination && (!path.isAbsolute(destination) || path.basename(destination) !== 'cua-driver'))
    throw Error(uiText('invalidDriver'));
  // Keep existing installations in place. On first install use the official default.
  const location = destination ? ['--bin-dir', path.dirname(destination)] : [];
  const url = 'https://github.com/trycua/cua/releases/download/cua-driver-rs-v' + version + '/_install-rust.sh';
  const {stdout} = await run('/usr/bin/curl', ['-fsSL', '--max-time', '60', url], {encoding:'buffer'});
  if (createHash('sha256').update(stdout).digest('hex') !== installerDigest)
    throw Error(uiText('driverCheck'));
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'cala-driver-'));
  try {
    const script = path.join(dir, 'install.sh');
    await fs.writeFile(script, stdout);
    await run('/bin/bash', [script, ...location, '--no-connect', '--no-test', '--no-modify-path'],
      {env:{...process.env, CUA_DRIVER_RS_VERSION:version}, timeout: 300000});
  } finally {
    await fs.rm(dir, {recursive:true, force:true});
  }
}

async function driverStatus() {
  const file = await findDriver();
  if (!file) return {installed:false,target:version};
  const {stdout} = await run(file, ['--version'], {timeout:5000});
  const current = stdout.match(/\b\d+\.\d+\.\d+\b/)?.[0];
  if (!current) throw Error(uiText('driverVersion'));
  const available = current.localeCompare(version, 'en', {numeric:true}) < 0;
  return {installed:true,current,target:version,available};
}

module.exports = {findDriver,install,driverStatus};
