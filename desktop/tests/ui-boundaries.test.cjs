const assert = require('node:assert/strict');
const { existsSync, readFileSync, readdirSync } = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const { build } = require('esbuild');
const assetBuild = require('../asset-build.cjs');
const postcss = require('postcss');

const root = path.resolve(__dirname, '..');
const src = path.join(root, 'src');

test('desktop and iOS each build a single UI without importing pages through shared code', async () => {
  assert.equal(existsSync(path.join(src, 'App.tsx')), false);
  assert.equal(existsSync(path.join(src, 'mobile')), false);
  for (const ui of ['desktop', 'ios']) {
    const directory = 'src/' + ui + '/';
    const { inputs } = (await build({
      absWorkingDir: root,
      entryPoints: [directory + 'App.tsx'],
      bundle: true,
      write: false,
      metafile: true,
      packages: 'external',
      ...assetBuild,
    })).metafile;
    assert.ok(inputs[directory + 'App.tsx']);
    assert.ok(inputs['../assets/shared/bot/puffin.inline.svg']);
    assert.ok(inputs['../assets/shared/bot/puffin.svg']);
    assert.ok(inputs['../assets/shared/agents/openai.inline.svg']);
    for (const [file, module] of Object.entries(inputs)) {
      if (file.startsWith('../assets/')) {
        assert.ok(file.startsWith('../assets/shared/') || file.startsWith('../assets/' + ui + '/'), ui + ' bundles ' + file);
      }
      if (ui === 'ios') {
        for (const item of module.imports) assert.doesNotMatch(item.path, /^@xterm\//, file);
      }
      if (file.startsWith(directory)) continue;
      assert.doesNotMatch(file, /^src\/(desktop|ios|mobile)\//, ui + ' bundles ' + file);
      for (const item of module.imports) {
        assert.ok(!item.path.startsWith(directory), file + ' imports ' + item.path);
      }
    }
  }
});

test('shared controls and desktop pages do not switch UI by platform or screen width', () => {
  for (const file of readdirSync(src, { recursive: true })) {
    const [folder] = file.split(path.sep);
    if (['api', 'i18n'].includes(folder)) continue;
    if (!/\.(tsx?|css)$/.test(file)) continue;
    const source = readFileSync(path.join(src, file), 'utf8');
    assert.doesNotMatch(source, /data-mobile\b|\.mobile-app\b|data-ios\b|\/mobile['"]/, file);
    if (folder === 'ios') {
      assert.doesNotMatch(
        source,
        /\.desktop-app\b|bot-tide|--bot-wave|nativeMobile|\bmatchMedia\([^)]*width\b/,
        file,
      );
      continue;
    }
    assert.doesNotMatch(source, /\.ios-app\b|--ios-/, file);
    if (file.endsWith('.css')) {
      if (folder !== 'desktop') assert.doesNotMatch(source, /\.desktop-app\b/, file);
      postcss.parse(source, { from: file }).walkAtRules('media', (rule) => {
        assert.doesNotMatch(rule.params, /\bwidth\b/, file + ' ' + rule.params);
      });
    } else {
      assert.doesNotMatch(source, /\b(?:nativeMobile|isMobile|mobileHostPage|calaMobile)\b/, file);
      assert.doesNotMatch(source, /\bmobile\s*(?:[?:=,})]|&&|\|\|)/, file);
      assert.doesNotMatch(source, /matchMedia\(\s*['"\x60][^)]*width\b/, file);
    }
  }
});
