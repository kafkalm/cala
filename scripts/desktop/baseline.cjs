// Evidence for the Electron and Core builds. Do not infer a comparison's
// revision from whichever checkout happens to generate the report later.
const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const root = path.resolve(__dirname, '../..');
const revision = process.env.CALA_TEST_BASELINE || '68b9ac734ad91ca63d1e658dd47d71c31edd945e';

function baseline(profile = process.env.PROFILE || 'release') {
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
  const hash = file => createHash('sha256').update(readFileSync(path.resolve(root, file))).digest('hex');
  const commit = git('rev-parse', '--verify', revision + '^{commit}');
  // The experiment adds a sibling crate, drivers and documentation.
  const sources = [
    'Cargo.lock', 'Cargo.toml', '.cargo', 'rust-toolchain.toml', 'skills/cala',
    'assets', 'connectors', 'crates/cala-core', 'crates/cala-pair', 'crates/cala-relay',
    'desktop', ':!desktop/README.md', ':!desktop/node_modules', ':!crates/cala-core/browser/node_modules',
  ];
  const changed = git('diff', '--name-only', commit, '--', ...sources);
  const added = git('ls-files', '--others', '--exclude-standard', '--', ...sources);
  if (changed || added) throw Error('Reference differs from ' + commit + '\n' + (changed || added));
  const electron = require('../../desktop/node_modules/electron');
  const runtime = process.platform === 'darwin'
    ? path.resolve(path.dirname(electron), '../Frameworks/Electron Framework.framework/Electron Framework')
    : electron;
  const version = require('../../desktop/node_modules/electron/package.json').version;
  if (version !== require('../../desktop/package-lock.json').packages['node_modules/electron'].version)
    throw Error('Electron version differs from desktop/package-lock.json');
  return {
    commit, desktopTree: git('rev-parse', commit + ':desktop'),
    coreTree: git('rev-parse', commit + ':crates/cala-core'),
    version, runtime: hash(runtime), bundle: hash('desktop/dist/index.html'),
    core: hash('target/' + profile + '/cala-core'),
  };
}

module.exports = { baseline };
if (require.main === module) console.log(JSON.stringify(baseline(), null, 2));

