const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {execFile} = require('node:child_process');
const run = require('node:util').promisify(execFile);

test('desktop uses the user profile regardless of working directory', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'cala-desktop-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  const home = path.join(root, 'home'), checkout = path.join(root, 'repo');
  for (const directory of [home, checkout]) await fs.mkdir(path.join(directory, '.cala'), {recursive: true});
  await fs.writeFile(path.join(checkout, '.cala', 'token'), 'old');
  const env = {...process.env, HOME: home, USERPROFILE: home};
  delete env.CALA_DATA_DIR;
  delete env.CALA_TOKEN;
  const probe = "require(process.argv[1]).hostToken().then(t => process.stdout.write(t)).catch(e => {console.error(e.code);process.exitCode=1})";
  const read = overrides => run(process.execPath, ['-e', probe, require.resolve('../host-token.cjs')], {
    cwd: checkout, env: {...env, ...overrides}
  });
  await assert.rejects(read(), error => error.stderr.trim() === 'ENOENT');
  await fs.writeFile(path.join(home, '.cala', 'token'), 'current');
  assert.equal((await read()).stdout, 'current');
  assert.equal((await read({CALA_DATA_DIR: path.join(checkout,'.cala')})).stdout, 'old');
  assert.equal((await read({CALA_TOKEN: 'explicit'})).stdout, 'explicit');
});
