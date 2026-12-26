// macOS development launcher. See desktop/README.md.
const {execFileSync, spawn, spawnSync} = require('node:child_process');
const {existsSync, mkdirSync, openSync} = require('node:fs');
const {homedir} = require('node:os');
const path = require('node:path');
const {setTimeout: delay} = require('node:timers/promises');
const {devPath} = require('./dev-path.cjs');

const root = path.dirname(__dirname);
const data = path.resolve(process.env.CALA_DATA_DIR || path.join(homedir(), '.cala'));
const daily = data === path.join(homedir(), '.cala');
const url = process.env.CALA_URL || 'http://127.0.0.1:4318';
const core = path.join(root, 'target/debug/cala-core');
const electron = require('electron');
const args = [...(daily ? [] : ['--user-data-dir=' + path.join(data, 'electron')]), __dirname];
const log = path.join(data, 'dev.log');

function instances() {
  const lock = path.join(data, 'host.lock');
  const owner = existsSync(lock) ? spawnSync('/usr/sbin/lsof', ['-t', lock], {encoding:'utf8'}).stdout.trim() : '';
  const processes = execFileSync('/bin/ps', ['-axww', '-o', 'pid=,command='], {encoding:'utf8'})
    .split('\n').map(line => line.trim().match(/^(\d+) (.+)$/)).filter(Boolean);
  const command = [electron, ...args].join(' ');
  const windows = processes.filter(([, , cmd]) => cmd === command || (daily && cmd === electron + ' .'))
    .map(([, pid]) => Number(pid));
  const host = processes.find(([, pid]) => pid === owner)?.[2];
  if (owner && host !== core) {
    const location = host?.endsWith('/target/debug/cala-core') ? path.resolve(host, '../../..') : 'its checkout';
    throw Error('Another Core owns ' + data + '. Run scripts/cala-dev from ' + location);
  }
  return {windows, owner: Number(owner)};
}

function alive(pid) {
  try { process.kill(pid, 0); return true; }
  catch (err) { if (err.code === 'ESRCH') return false; throw err; }
}

async function stop(pid) {
  if (!alive(pid)) return;
  process.kill(pid, 'SIGTERM');
  for (let n = 0; n < 300; n++) {
    if (!alive(pid)) return;
    await delay(100);
  }
  throw Error('Timed out stopping PID ' + pid);
}

async function main() {
  const mode = process.argv[2] || 'start';
  if (process.platform !== 'darwin' || !['start','restart','status'].includes(mode)) {
    throw Error('Usage on macOS: scripts/cala-dev [start|restart|status]');
  }
  if (!['127.0.0.1','localhost','[::1]'].includes(new URL(url).hostname) ||
      daily !== (new URL(url).port === '4318')) {
    throw Error('Use the default local Core, or set both CALA_DATA_DIR and a separate local CALA_URL.');
  }
  process.env.PATH = devPath(process.env.PATH).split(':')
    .filter(dir => dir !== process.env.CALA_CLI_DIR).join(':');
  const {windows, owner} = instances();
  console.log(root, 'Electron:', windows.join(',') || '-', 'Core:', owner || '-');
  if (mode === 'status' || (mode === 'start' && windows.length && owner)) return;
  if (process.argv[3] !== '--built') {
    execFileSync('npm', ['run','build:desktop'], {cwd:__dirname, stdio:'inherit'});
    execFileSync('cargo', ['build','--locked','-p','cala-core'], {cwd:root, stdio:'inherit'});
    if (process.env.CALA_ROLE) {
      // Restarting our own host ends this turn. Hand off before sending SIGTERM.
      const env = {...process.env};
      for (const key of Object.keys(env)) {
        if (/^CALA_(ROLE|CLI_DIR|TOKEN|NATIVE_SUBSCRIPTION|.*_ID)$/.test(key) ||
            (key.startsWith('CODEX_') && key !== 'CODEX_HOME')) delete env[key];
      }
      mkdirSync(data, {recursive:true});
      const fd = openSync(log, 'a');
      spawn(process.execPath, [__filename, mode, '--built'], {cwd:root, env, detached:true, stdio:['ignore',fd,fd]}).unref();
      console.log('Continuing independently:', log);
      return;
    }
    return execFileSync(process.execPath, [__filename, mode, '--built'], {stdio:'inherit'});
  }
  if (mode === 'restart') {
    for (const pid of windows) await stop(pid);
    if (owner) await stop(owner);
  }
  await require('./core-start.cjs').ensureCore();
  if (!windows.length || mode === 'restart') {
    const fd = openSync(log, 'a');
    spawn(electron, args, {cwd:root, detached:true, stdio:['ignore',fd,fd]}).unref();
  }
  await delay(1000);
  const current = instances();
  if (!current.windows.length || !current.owner) throw Error('Startup failed. Check ' + log);
  console.log('Ready:', url, 'Electron:', current.windows.join(','), 'Core:', current.owner);
}

main().catch(err => { console.error(err.message); process.exitCode = 1; });
