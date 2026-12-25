// Refresh one platform. Rendering existing captures needs only render.swift.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawn, execFileSync } = require('node:child_process');
const { once } = require('node:events');
const { setTimeout: wait } = require('node:timers/promises');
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

async function until(check) {
  for (let i = 0; i < 100; i++) {
    const value = await check();
    if (value) return value;
    await wait(200);
  }
  throw Error('Timed out waiting for ' + check);
}

async function seed(dir, api, t) {
  async function project(name, icon) {
    const workdir = path.join(dir, name);
    fs.mkdirSync(workdir);
    const git = (...args) => execFileSync('git', args, { cwd: workdir });
    git('init', '-qb', 'main');
    git('config', 'user.email', 'demo@example.com');
    git('config', 'user.name', 'Cala');
    git('config', 'commit.gpgsign', 'false');
    git('commit', '--allow-empty', '-qm', 'chore(project): initialize project');
    git('init', '--bare', '-q', '-b', 'main', workdir + '.git');
    git('remote', 'add', 'origin', workdir + '.git');
    git('push', '-qu', 'origin', 'main');
    return (await api('projects', { name, icon, workdir, space_id: 'personal' })).id;
  }
  const cala = await project('Cala', '🏝️'),
    checkout = await project('Checkout', '🛒');
  const launch = (project_id, title, extra) =>
    api('topics/start', { project_id, title, prompt: title, agent: 'codex', ...extra });
  await launch(checkout, t('核对退款金额', 'Check cart totals'));
  const prompt = t('恢复工具标签页', 'Restore tool tabs');
  const team = await api('topics', { project_id: cala, title: t(prompt, 'Restore tabs'), prompt });
  const entry = await api('orchestrations', {
    topic_id: team.id,
    title: t('恢复流程', 'Restore tabs'),
    prompt,
    commander: { agent: 'codex' },
    worker: { agent: 'codex' },
  });
  await api('tasks/' + entry.commander_task_id + '/run', {});
  const contestants = ['ask_for_approval', 'approve_for_me']
    .flatMap((permission_mode) =>
      ['fixture-lead', 'fixture-worker', null].map((model) => ({
        agent: { agent: 'codex', model, permission_mode },
      })),
    )
    .slice(0, 5);
  await launch(cala, t('对比终端布局方案', 'Compare terminal layouts'), {
    race: { kind: 'individual', contestants },
  });
  await launch(checkout, t('排查重复的支付回调', 'Trace duplicate webhooks'));
  await launch(cala, t('验证局域网设备配对', 'Test local pairing'));
  await launch(checkout, t('运行订单回归测试', 'Choose a refund retry policy'));
  const tasks = await until(async () => {
    const { tasks } = await api('snapshot');
    const count = (status) => tasks.filter((task) => task.status === status).length;
    return (
      count('completed') === 8 &&
      count('running') === 3 &&
      count('waiting_for_approval') === 1 &&
      count('needs_input') === 1 &&
      tasks
    );
  });
  await api(
    'tasks/read',
    Object.fromEntries(tasks.filter((x) => x.unread_event).map((x) => [x.id, x.unread_event])),
  );
  return cala;
}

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
