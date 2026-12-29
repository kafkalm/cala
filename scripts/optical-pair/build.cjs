// Bundle the production renderer with the offline test reader.
const { buildSync } = require('../../desktop/node_modules/esbuild');
const { readFileSync, writeFileSync, mkdirSync } = require('node:fs');
const { join, dirname } = require('node:path');

const out = join(__dirname, '../../.cala/optical/pairing.html');
const result = buildSync({
  stdin: {
    contents: `export {createRenderer} from '../../desktop/src/desktop/settings/pairing/render';
               export {scan} from '../../desktop/src/shared/pairing/scan';`,
    resolveDir: __dirname,
  },
  bundle: true,
  globalName: 'Optical',
  write: false,
});
const template = readFileSync(join(__dirname, 'index.html'), 'utf8');
mkdirSync(dirname(out), { recursive: true });
writeFileSync(
  out,
  template.replace('/* optical bundle */', () => result.outputFiles[0].text),
);
module.exports = out;
