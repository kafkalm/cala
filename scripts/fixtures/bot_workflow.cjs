const assert = require('node:assert/strict');
module.exports = async ({ win, api, shot, panel, pause }) => {
  const bot = win.locator('.bot-sheet');
  const input = bot.locator('.bot-compose textarea');
  const chat = bot.locator('.bot-transcript');
  const send = async (text) => {
    await input.fill(text);
    await input.press('Enter');
    await chat.locator('.bot-bubble').filter({ hasText: text }).last().waitFor();
  };
  const ready = async (check) => {
    for (let n = 0; n < 140; n++) {
      if (await check()) return;
      await pause(60);
    }
    throw Error(String(check).slice(0, 160));
  };
  const tide = await api('projects', { name: 'Cala Test', space_id: 'personal' });
  const orbit = await api('projects', { name: 'Cala Test 2', space_id: 'personal' });
  await api('projects', { name: 'Cala Test 3', space_id: 'personal' });
  await api('bot/schedules', {
    name: '汇总待合入的改动',
    prompt: '按项目整理今天还需要处理的改动。',
    project: tide.id,
    space: 'personal',
    zone: 'Asia/Shanghai',
    time: '22:30',
  });
  const { task } = await api('topics/start', { project_id: orbit.id, title: '订单回归', prompt: '订单回归' });
  await ready(async () => (await api('tasks/' + task.id)).status === 'waiting_for_approval');
  const pending = async () => (await api('bot/attention?space=personal')).items;
  assert.equal((await pending()).length, 1);
  const original = (await pending())[0];
  await win.locator('#project-nav').getByText('Cala Test 2').first().waitFor();
  await panel(win);
  await send('记住，周报按项目分组。');
  await chat.getByText(/记住了，周报/).waitFor();
  await win.locator('.bot-heading [data-pane=settings]').click();
  await win.locator('.bot-settings').getByRole('button', { name: '记忆' }).click();
  const memory = bot.locator('.bot-memory');
  await memory.getByText('按项目分组').waitFor();
  await memory.getByRole('button', { name: '编辑' }).click();
  await memory.locator('textarea').fill('按项目分组，单独列出等待审批的改动。');
  await memory.getByRole('button', { name: '保存' }).click();
  await memory.getByText(/单独列出等待审批/).waitFor();
  await shot(win, 'memory');
  await memory.getByRole('button', { name: '忘记' }).click();
  await memory.locator('.bot-remove').click();
  await memory.waitFor({ state: 'detached' });
  assert.equal((await api('bot/memory?space=personal')).items.length, 0);
  console.log('PASS: user memory from CLI, read, edit and forget');
  await win.locator('[data-pane=pulse]').click();
  await send('整理周报，再找一下登录说明。');
  await chat.getByText('找到了，最新版用邮箱验证码登录。').waitFor();
  await send('顺便看下 Cala Test 2 的订单回归。');
  const approval = chat.locator('.bot-approval');
  await approval.waitFor();
  await input.fill('打开 Cala Test 3 的 Radar。');
  await win.mouse.move(130, 700);
  await shot(win, 'activity');
  assert.equal(await bot.locator('.bot-pulse .bot-job[data-state=waiting]').count(), 1);
  assert.equal(await chat.locator('.bot-chip').filter({ hasText: '待审批' }).count(), 1);
  assert.equal((await api('bot/watches')).pending, 0);
  const firstTask = chat.locator('.bot-chip').filter({ hasText: 'Tide 周报' });
  const before = await firstTask.boundingBox();
  await firstTask.click();
  await pause(360);
  assert.ok(
    Math.abs(before.y - (await firstTask.boundingBox()).y) < 1,
    'earlier task expands under its own title',
  );
  await firstTask.click();
  await pause(360);
  await approval.getByRole('button', { name: '去审批' }).click();
  await win.locator('.bot-sheet[data-mode=side]').waitFor();
  const request = win.locator('.session-page .session-request');
  await request.waitFor();
  assert.equal(await request.getAttribute('data-request-id'), original.request);
  assert.equal(await input.inputValue(), '打开 Cala Test 3 的 Radar。');
  await pause(240);
  await shot(win, 'approval');
  await request.locator('button[value=decline]').click();
  await ready(async () => !(await pending()).length);
  await approval.waitFor({ state: 'detached' });
  await ready(async () => !(await chat.locator('.bot-chip').filter({ hasText: '待审批' }).count()));
  assert.equal((await api('bot/jobs')).items.length, 1);
  console.log('PASS: single pending identity, Session-only review, live resolution and preserved draft');
  await win.getByRole('button', { name: '展开管家' }).click();
  await send('设置深色');
  await win.locator('.workspace-app[data-theme=dark]').waitFor();
  await chat.getByText(/已核对界面结果 applied/).waitFor();
  await shot(win, 'night');
  const [report] = (await api('bot/jobs')).items;
  await api('bot/jobs/' + report.id + '/stop', {});
  await ready(async () => !(await api('bot/jobs')).items.length);
  await send('并行检查五个发布项。');
  const group = chat.locator('.bot-entry[data-kind=user]').filter({ hasText: '并行检查五个发布项。' });
  await ready(async () => (await api('bot/jobs')).items.filter((j) => j.progress?.total === 13).length === 5);
  await group.locator('.bot-more').click();
  const rows = bot.locator('.bot-tools .bot-job');
  assert.equal(await group.locator('.bot-chip').count(), 3);
  assert.equal(await rows.count(), 5);
  await bot.locator('.bot-search input').fill('设备授权');
  await rows.first().click();
  const progress = group.locator('.bot-expand[data-open=true]');
  await progress.waitFor();
  await pause(400);
  const actions = await progress.locator('.bot-job-actions').boundingBox();
  const viewport = await bot.locator('.bot-chat-scroll').boundingBox();
  assert.ok(
    actions.y + actions.height < viewport.y + viewport.height,
    'expanded controls must clear the composer',
  );
  assert.equal(await bot.locator('.bot-jumps button').count(), 0, 'latest task stays at the live edge');
  await shot(win, 'group-night');
  assert.equal(await group.locator('.bot-chip').count(), 3);
  assert.ok(await group.locator('.bot-chip').filter({ hasText: '设备授权' }).isVisible());
  await progress.getByRole('button', { name: '停止' }).click();
  await ready(async () => (await api('bot/jobs')).items.length === 4);
  await group.locator('.bot-chip').filter({ hasText: '已停止' }).waitFor();
  for (const job of (await api('bot/jobs')).items) await api('bot/jobs/' + job.id + '/stop', {});
  console.log('PASS: five children in a single message, three-row limit, targeted stop from filtered search');
  await send('稍后打开订单回归会话');
  await chat.locator('.bot-chip').filter({ hasText: '正在定位' }).waitFor();
  await send('打开 Cala Test Radar');
  await win.locator('.workspace-radar .radar-workspace').waitFor();
  await chat.getByText('已保留当前页面。', { exact: true }).waitFor();
  assert.ok(await win.locator('.workspace-radar .radar-workspace').isVisible());
  assert.ok(await chat.locator('.bot-receipt[data-state=failed] button').isVisible());
  console.log('PASS: the latest navigation wins and the slower request keeps a usable link');
  await send('统计本周的回归次数。');
  const silent = chat.locator('.bot-entry[data-kind=user]').filter({ hasText: '统计本周的回归次数。' });
  await silent.locator('.bot-chip').click();
  await silent.getByRole('button', { name: '停止' }).click();
  await silent.locator('.bot-chip').filter({ hasText: '已停止' }).waitFor();
  await send('按项目列出本周的进度。');
  const rich = chat.locator('.bot-markdown').filter({ hasText: '本周进度' });
  await rich.locator('strong').waitFor();
  assert.equal(await rich.locator('li').count(), 2);
  assert.equal(await rich.locator('code').innerText(), 'cala project list');
  assert.equal(await rich.locator('a').getAttribute('target'), '_blank');
  await send('仅输出文本');
  await chat
    .getByText('<client>{"action":"set","key":"theme","value":"dark"}</client>', { exact: true })
    .waitFor();
  assert.equal(await chat.locator('client').count(), 0);
  console.log('PASS: early stop remains visible, rich replies render lists and code, raw markup stays literal');
};
