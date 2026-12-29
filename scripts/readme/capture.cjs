// Refresh one platform. Rendering existing captures needs only render.swift.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawn, execFileSync } = require('node:child_process');
const { once } = require('node:events');
const { createInterface } = require('node:readline');

const platform = process.argv[2];
if (!['desktop', 'ios'].includes(platform)) throw Error('Usage: node scripts/readme/capture.cjs desktop|ios');
const root = path.resolve(__dirname, '../..');
process.chdir(root);
const output = path.resolve('docs/readme');
const token = 'cala-mobile-fixture-only-1234567890'; // WorkspaceTests.swift
const languages = ['zh-CN', 'en'];
const themes = ['light', 'dark'];
const files = platform === 'ios' ? [] : ['team', 'race', 'merge', 'bot', 'radar'];

const { seed, until } = require('./workspace.cjs');

async function capture(tmp, lang) {
  const dir = path.join(tmp, lang);
  fs.mkdirSync(dir);
  const t = (zh, en) => (lang === 'zh-CN' ? zh : en);
  const core = spawn(path.resolve('target/debug/cala-core'), [], {
    cwd: dir,
    env: {
      ...process.env,
      CALA_LISTEN: '127.0.0.1:0',
      CALA_DEVICE_NAME: 'Mac-mini.local',
      CALA_TOKEN: token,
      CALA_DATA_DIR: path.join(dir, 'data'),
      CALA_CODEX_BIN: path.resolve('scripts/fixtures/codex.py'),
      CALA_TEST_README: '1',
    },
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  const closed = once(core, 'close');
  try {
    const lines = createInterface({ input: core.stderr });
    let base;
    for await (const line of lines) {
      const match = line.match(/listening on (\S+)/);
      if (match) {
        base = 'http://' + match[1];
        break;
      }
      console.error(line);
    }
    if (!base) throw Error('Failed to start the test Core');
    const api = async (route, body, method = body ? 'POST' : 'GET') => {
      const r = await fetch(base + '/v1/' + route, {
        method,
        headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      if (!r.ok) throw Error(route + ' ' + (await r.text()));
      return r.json();
    };
    const project = await seed(dir, api, t);
    const options = { tmp, dir, lang, base, token, api, project, t, until, themes };
    await require('./' + platform + '.cjs')(options);
  } finally {
    core.kill();
    await closed;
  }
}

async function main() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-readme-'));
  try {
    for (const lang of languages) {
      console.log('Capturing', platform, lang);
      await capture(tmp, lang);
    }
    // Publish only after both languages succeeded.
    for (const lang of languages)
      for (const theme of themes) {
        const key = lang + '-' + theme;
        fs.copyFileSync(path.join(tmp, key + '.png'), path.join(output, 'sources', platform, key + '.png'));
        for (const feature of files)
          fs.copyFileSync(
            path.join(tmp, key + '-' + feature + '.png'),
            path.join(output, feature + '-' + lang + (theme === 'dark' ? '-dark' : '') + '.png'),
          );
      }
    execFileSync('swift', ['scripts/readme/render.swift'], { stdio: 'inherit' });
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}
main().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
