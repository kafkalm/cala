// Shared isolated Core workspace for the README and desktop comparisons.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { setTimeout: wait } = require('node:timers/promises');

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
  const pairing = await launch(cala, t('验证局域网设备配对', 'Test local pairing'));
  // The notification list uses the order in which requests reach Core.
  // Let the first agent ask before starting the independent question.
  // Reading a whole board starts a Git scan. Wait until these two tasks
  // have a checkout, or a scan can cache 'unknown' for the first 12 seconds.
  await until(async () => (await api('tasks/' + pairing.task.id)).status === 'waiting_for_approval');
  const policy = await launch(checkout, t('运行订单回归测试', 'Choose a refund retry policy'));
  await until(async () => (await api('tasks/' + policy.task.id)).status === 'needs_input');
  let pending;
  const tasks = await until(async () => {
    const { tasks } = await api('snapshot');
    pending = tasks;
    const count = (status) => tasks.filter((task) => task.status === status).length;
    return (
      count('completed') === 8 &&
      count('running') === 3 &&
      count('waiting_for_approval') === 1 &&
      count('needs_input') === 1 &&
      tasks
    );
  }).catch((error) => {
    console.error('Seed status', pending?.map(({ title, status }) => [title, status]));
    throw error;
  });
  await api(
    'tasks/read',
    Object.fromEntries(tasks.filter((x) => x.unread_event).map((x) => [x.id, x.unread_event])),
  );
  return cala;
}

module.exports = {seed, until};
