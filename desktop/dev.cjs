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
const profile = process.env.PROFILE || (daily ? 'release' : 'debug');
const binary = (profile, name) => path.join(root, 'target', profile, name);
const client = binary(profile, 'cala-desktop');
// Distinguish development windows sharing a checkout but using different Core data.
const args = daily ? [] : ['--dev-data-dir=' + data];
const log = path.join(data, 'dev.log');

function instances() {
  const lock = path.join(data, 'host.lock');
  const owner = existsSync(lock) ? spawnSync('/usr/sbin/lsof', ['-t', lock], {encoding:'utf8'}).stdout.trim() : '';
  const processes = execFileSync('/bin/ps', ['-axww', '-o', 'pid=,command='], {encoding:'utf8'})
    .split('\n').map(line => line.trim().match(/^(\d+) (.+)$/)).filter(Boolean);
  // A restart can switch profiles. Match both, scoped to this checkout and data directory.
  const profiles = ['debug', 'release'];
  const commands = profiles.map(p => [binary(p, 'cala-desktop'), ...args].join(' '));
  const windows = processes.filter(([, , cmd]) => commands.includes(cmd))
    .map(([, pid]) => Number(pid));
  const host = processes.find(([, pid]) => pid === owner)?.[2];
  const running = profiles.find(p => host === binary(p, 'cala-core'));
  if (owner && !running) {
    const location = host?.match(/\/target\/(debug|release)\/cala-core$/) ? path.resolve(host, '../../..') : 'its checkout';
    throw Error('Another Core owns ' + data + '. Run scripts/cala-dev from ' + location);
  }
  return {windows, owner: Number(owner), running};
}

function alive(pid) {
  try { process.kill(pid, 0); return true; }
  catch (err) { if (err.code === 'ESRCH') return false; throw err; }
}

async function coreReady() {
  // Core takes host.lock before it binds the HTTP listener.
  const response = await fetch(new URL('/health', url), {signal: AbortSignal.timeout(1000)}).catch(() => null);
  return response?.ok || response?.status === 401;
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
  const {windows, owner, running} = instances();
  console.log(root, 'GPUI:', windows.join(',') || '-', 'Core:', owner || '-', running || '');
  if (mode === 'status' || (mode === 'start' && windows.length && owner)) return;
  if (process.argv[3] !== '--built') {
    execFileSync('bash', ['scripts/desktop/dev.sh', 'build'], {cwd:root, stdio:'inherit', env:{...process.env, PROFILE:profile}});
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
  // A running client with a live Core has already returned above.
  for (const pid of windows) await stop(pid);
  if (mode === 'restart' && owner) await stop(owner);
  mkdirSync(data, {recursive:true});
  const fd = openSync(log, 'a');
  spawn(client, args, {cwd:root, detached:true, stdio:['ignore',fd,fd]}).unref();
  for (let attempt = 0; attempt < 50; attempt++) {
    await delay(200);
    const current = instances();
    if (current.windows.length && current.owner && await coreReady()) {
      console.log('Ready:', url, 'GPUI:', current.windows.join(','), 'Core:', current.owner);
      return;
    }
  }
  throw Error('Startup failed. Check ' + log);
}

main().catch(err => { console.error(err.message); process.exitCode = 1; });
