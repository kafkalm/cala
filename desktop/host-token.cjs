// Credentials are resolved by Electron's main process, never by the renderer.
const {readFile} = require('node:fs/promises');
const {homedir} = require('node:os');
const path = require('node:path');

function readToken(dir) {
  return readFile(path.join(dir, 'token'), 'utf8').then(value => value.trim());
}

async function optionalToken(dir) {
  try { return await readToken(dir); }
  catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return null;
  }
}

async function hostToken(base, {checkout, env = process.env, home = homedir()} = {}) {
  if (env.CALA_TOKEN) return env.CALA_TOKEN;
  if (env.CALA_DATA_DIR) return readToken(env.CALA_DATA_DIR);

  const defaultDir = path.join(home, '.cala');
  if (!checkout || !['localhost', '127.0.0.1', '[::1]'].includes(new URL(base).hostname)) {
    return readToken(defaultDir);
  }

  const local = await optionalToken(path.join(checkout, '.cala'));
  if (!local) return readToken(defaultDir);
  const standard = await optionalToken(defaultDir);
  if (!standard || standard === local) return local;

  // Both Cores have been run on this machine. Authenticate a read before dispatching any mutation.
  const probe = await fetch(base + '/v1/agents', {
    headers: {Authorization: 'Bearer ' + standard}, redirect: 'error', signal: AbortSignal.timeout(15000)
  });
  await probe.body?.cancel();
  return probe.status === 401 ? local : standard;
}

module.exports = {hostToken};
