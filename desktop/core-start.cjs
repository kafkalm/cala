const {uiText}=require('./src/i18n/catalog.cjs');
const {spawn} = require('node:child_process');
const {existsSync, mkdirSync, openSync, closeSync} = require('node:fs');
const {homedir} = require('node:os');
const path = require('node:path');
const {setTimeout:delay} = require('node:timers/promises');

let starting;
async function startCore() {
  const url = new URL(process.env.CALA_URL || 'http://127.0.0.1:4318');
  // Remote hosts are managed on their own machines.
  if (!['localhost', '127.0.0.1', '[::1]'].includes(url.hostname)) return;
  async function ready() {
    try {
      const response = await fetch(new URL('/health', url), {signal:AbortSignal.timeout(1000)});
      return response.ok || response.status === 401; // Core protects its health endpoint too.
    }
    catch {return false;}
  }
  if (await ready()) return;
  const root = path.join(__dirname, '..');
  const data = process.env.CALA_DATA_DIR || path.join(homedir(), '.cala');
  mkdirSync(data, {recursive:true});
  const logPath = path.join(data, 'core.log');
  const log = openSync(logPath, 'a');
  const debug = path.join(root, 'target/debug/cala-core');
  const binary = existsSync(debug) ? debug : path.join(root, 'target/release/cala-core');
  const env = {...process.env, CALA_LISTEN:url.host, CALA_DATA_DIR:data};
  if (process.platform === 'darwin') env.PATH = require('./dev-path.cjs').devPath(env.PATH);
  const child = spawn(binary, [], {
    cwd:root, detached:true, stdio:['ignore', log, log],
    env
  });
  closeSync(log);
  let failure;
  child.once('error', error => {failure = error;});
  child.once('exit', code => {failure = new Error(uiText('coreExited',{code,path:logPath}));});
  child.unref();
  for (let attempt = 0; attempt < 100; attempt++) {
    if (failure) throw failure;
    if (await ready()) return;
    await delay(100);
  }
  throw new Error(uiText('coreTimeout',{path:logPath}));
}
function ensureCore() {
  if (!starting) starting = startCore().finally(() => {starting = undefined;});
  return starting;
}
module.exports = {ensureCore};
