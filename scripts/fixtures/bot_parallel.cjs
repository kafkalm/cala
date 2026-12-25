// Exercise one chronological chat through real Core, desktop IPC and paired Web.
// The test provider emits deterministic CLI calls. No UI state is injected.
const assert = require('node:assert/strict');
module.exports = async ({ win, app, api, shot, panel, base, pause, errors, chromium, devices }) => {
  const input = win.locator('.bot-compose textarea');
  const bot = win.locator('.bot-sheet');
  const tab = (key) => win.locator('.bot-heading [data-pane=' + key + ']');
  const section = (key) => win.locator('.bot-pulse [data-pane=' + key + ']');
  const goBack = () => win.locator('.bot-collection-head .bot-back').click();
  const resize = async (width) => {
    await app.evaluate(
      ({ BrowserWindow }, w) => BrowserWindow.getAllWindows()[0].setContentSize(w, 900),
      width,
    );
    await win.waitForFunction((w) => innerWidth === w, width);
  };
  const side = win.locator('.bot-sheet[data-mode=side]');
  const chat = win.locator('.bot-transcript');
  const job = (name) => win.locator('.bot-chip').filter({ hasText: name }).last();
  const message = (name) => chat.locator('.bot-result').filter({ hasText: name }).last();
  const rect = (loc) => loc.boundingBox();
  const send = async (text) => {
    await input.fill(text);
    await input.press('Enter');
    await win.waitForFunction(() => !document.querySelector('.bot-compose [aria-busy=true]'));
    await chat.locator('.bot-bubble').filter({ hasText: text }).last().waitFor();
  };
  async function until(check) {
    for (let i = 0; i < 120; i++) {
      if (await check()) return;
      await pause(70);
    }
    throw Error('Timed out: ' + String(check).slice(0, 240));
  }
  const project = await api('projects', { name: 'Cala Test', space_id: 'personal' });
  await api('projects', { name: 'Cala Test 2', space_id: 'personal' });
  const { task } = await api('topics/start', {
    project_id: project.id,
    title: '登录页',
    prompt: '设计邮箱验证码的重发流程',
  });
  await until(async () => (await api('tasks/' + task.id)).status === 'completed');
  await panel(win);
  await win.locator('.bot-first').waitFor();
  await shot(win, 'welcome');
  const composer = bot.locator('.bot-compose');
  const initial = await rect(composer);
  const sheet = await rect(bot);
  assert.equal(sheet.y + sheet.height - initial.y - initial.height, 18, 'input starts at the bottom');
  assert.equal(Math.round((await rect(bot)).x), 259);
  assert.equal((await rect(bot)).x, (await rect(win.locator('#project-nav'))).width);
  assert.equal((await rect(win.locator('.bot-compose'))).width, 704);
  assert.equal(await win.locator('.bot-glow').count(), 0);
  const toolbar = bot.locator('.bot-heading nav');
  const icons = toolbar.getByRole('button');
  const positions = () => icons.evaluateAll((buttons) => buttons.map((el) => el.getBoundingClientRect().x));
  const initialPositions = await positions();
  const checkSidebar = async () => {
    const [header, tools] = await bot.evaluate((sheet) =>
      ['.bot-heading nav', '.bot-tools'].map((selector) => sheet.querySelector(selector).getBoundingClientRect().toJSON()),
    );
    assert.equal(header.x, tools.x);
    assert.equal(header.width, tools.width);
    assert.equal(header.y + header.height, tools.y);
  };
  await checkSidebar();
  assert.equal((await toolbar.textContent()).trim(), '');
  assert.deepEqual(
    await toolbar.locator('[data-pane]').evaluateAll((els) => els.map((el) => el.dataset.pane)),
    ['search', 'pulse', 'settings'],
  );
  assert.equal(await bot.locator('h1.bot-title').textContent(), 'Cala Bot');
  await tab('pulse').hover();
  await win.getByRole('tooltip', { name: '概览' }).waitFor();
  assert.deepEqual(await positions(), initialPositions);
  await win.keyboard.press('Escape');
  await win.getByRole('tooltip').waitFor({ state: 'hidden' });
  assert.ok(await bot.isVisible(), 'dismissing a label keeps the conversation open');
  assert.equal(await bot.locator('.bot-pulse .bot-first button').count(), 2);
  await tab('pulse').click();
  await bot.locator('.bot-tools').waitFor({ state: 'hidden' });
  assert.deepEqual(await positions(), initialPositions, 'closing the overview keeps the toolbar in place');
  await tab('pulse').click();
  await resize(1024);
  assert.equal(await win.locator('.space-workspace.desktop-app').count(), 1);
  assert.equal(await bot.getAttribute('data-single'), 'false');
  assert.ok(await win.locator('#project-nav').isVisible());
  assert.ok(await bot.locator('.bot-pulse').isVisible());
  await checkSidebar();
  assert.ok(await input.isVisible());
  await resize(1440);
  await tab('settings').click();
  const preferences = bot.locator('.bot-settings');
  await preferences.locator('.combined-agent-trigger').waitFor();
  assert.equal(await preferences.getByText('Agent', { exact: true }).count(), 1);
  assert.equal(await preferences.locator('#bot-dictation,.lucide-mic').count(), 0);
  assert.equal(await preferences.locator('.bot-line').count(), 1);
  await win.keyboard.press('Escape');
  await bot.locator('.bot-pulse .bot-first').waitFor();

  const driver = await chromium.launch({
    executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    headless: true,
  });
  try {
    const phone = await driver.newPage({
      ...devices['iPhone 13'],
      viewport: { width: 390, height: 844 },
      deviceScaleFactor: 1,
      reducedMotion: 'reduce',
    });
    phone.setDefaultTimeout(7000);
    phone.on('pageerror', (e) => errors.push(e.message));
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale', 'zh-CN');
      localStorage.setItem('cala.workspace.theme', 'light');
    });
    const invite = await api('pairing/invites', { local_url: base });
    await require('./ios.cjs').openIOS(phone, base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await phone.locator('.bot-trigger').waitFor();
    await panel(phone);
    await phone.locator('.bot-hello').waitFor();
    const phoneComposer = phone.locator('.bot-compose');
    const phoneInitial = await rect(phoneComposer);
    assert.equal(phone.viewportSize().height - phoneInitial.y - phoneInitial.height, 18);
    await shot(phone, 'ios-welcome');
    await phone.locator('.ios-bot-nav [data-pane=settings]').tap();
    await phone.locator('.bot-settings .combined-agent-trigger').waitFor();
    assert.equal(await phone.locator('#bot-dictation,.bot-settings .lucide-mic,.bot-trigger[aria-keyshortcuts]').count(), 0);
    await phone.locator('.ios-bot-bar button').last().tap();
    await phoneComposer.waitFor();

    await send('把 Tide 本周的改动整理成一页周报。');
    await job('6/9').waitFor();
    assert.deepEqual(await rect(composer), initial, 'first message keeps the input in the same position');
    assert.equal(await bot.locator('.bot-first,.bot-hello').count(), 0);
    await send('帮我找一下最新的登录说明。');
    await message('找到了').waitFor();
    assert.ok(await job('6/9').isVisible());
    await send('顺便帮我看下订单回归。');
    await win.locator('.bot-request').waitFor();
    await input.fill('打开 Cala 的 Radar。');
    await win.locator('.bot-tile').first().waitFor();
    await shot(win, 'parallel');
    assert.equal((await rect(win.locator('.bot-tools'))).width, 378);
    assert.equal((await rect(win.locator('.bot-compose .chat-send'))).width, 32);
    assert.equal((await rect(win.locator('.bot-compose .chat-send'))).height, 32);
    assert.equal((await api('bot/jobs')).items.length, 2);
    await job('Tide 周报').click();
    await win.locator('.bot-expand[data-open=true]').getByRole('button', { name: '补充要求' }).click();
    assert.equal(await input.inputValue(), '打开 Cala 的 Radar。');
    await input.fill('把待评审的单独列出来。');
    await shot(win, 'quoted');
    await win.locator('.bot-quote').click();
    assert.equal(await input.inputValue(), '把待评审的单独列出来。');
    await win.locator('.bot-expand[data-open=true]').getByRole('button', { name: '补充要求' }).click();
    await input.press('Enter');
    await message('本周共 9 项').waitFor();
    assert.equal((await api('bot/jobs')).items.length, 1);
    await win.locator('.bot-tile').filter({ hasText: 'Tide 周报' }).waitFor();
    await shot(win, 'results');
    // A result can jump to its source and back while an independent question is pending.
    await chat.locator('.bot-source').filter({ hasText: 'Tide 周报' }).last().click();
    await win.locator('.bot-jumps').getByText('回到最新').click();
    await phone.locator('.bot-hello').waitFor({ state: 'detached' });
    assert.deepEqual(await rect(phoneComposer), phoneInitial, 'iOS keeps the input in place');
    await phone.locator('.bot-request label').first().tap();
    await shot(phone, 'ios-parallel');
    await phone.locator('.bot-request [type=submit]').tap();
    await message('已选择预发布环境').waitFor();
    await win.locator('.bot-request').waitFor({ state: 'detached' });
    await send('fixture-stream');
    await Promise.all([win, phone].map(async (view) => {
      const progress = view.locator('.bot-chip').filter({ hasText: '已搜索会话 × 2' });
      await progress.click();
      await view.locator('.bot-expand[data-open=true]').getByText('已查看看板').waitFor();
      await view.locator('[data-stream]').filter({ hasText: '正在整理结果。' }).waitFor();
      await progress.waitFor({ state: 'detached' });
    }));
    await phone.locator('.ios-bot-nav [data-pane=pulse]').tap();
    await phone.locator('.bot-pulse [data-pane=files]').tap();
    assert.equal(await phone.locator('.ios-bot-back:visible').count(), 1);
    assert.equal(await phone.locator('.bot-tools .bot-back:visible').count(), 0);
    await phone.locator('.bot-tools .bot-file').filter({ hasText: 'Tide 周报' }).tap();
    await phone.locator('.bot-file-view').filter({ hasText: '验证码重发' }).waitFor();
    await shot(phone, 'ios-file');
    await phone.locator('.bot-tool-scroll:not([inert]) .bot-primary').tap();
    await phone.locator('.bot-quote').waitFor();
    assert.equal(await phone.locator('.bot-compose textarea').inputValue(), '');
    assert.ok(await phone.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  } finally {
    await driver.close();
  }
  console.log(
    'PASS: live concurrent messages, targeted steering, chronological results and cross-device decisions',
  );
  await send('更新登录说明。');
  await message('已更新重发间隔').waitFor();
  await section('files').click();
  await win.locator('.bot-tile').filter({ hasText: '登录说明' }).click();
  await win.locator('.bot-file-view').getByText(/30 秒/).waitFor();
  await shot(win, 'delivery');
  await win.locator('.bot-file-detail .bot-line').filter({ hasText: 'v1' }).click();
  const detail = win.locator('.bot-tool-scroll:not([inert])');
  await detail.getByText(/一分钟后/).waitFor();
  await detail.locator('.bot-primary').click();
  await send('看一下引用的是哪一版？');
  await message('这是第一版').waitFor();
  await detail.locator('.bot-back').click();
  await detail.getByText(/30 秒/).waitFor();
  await detail.locator('.bot-back').click();
  await goBack();
  await section('schedules').click();
  await win.locator('.bot-section-heading .bot-icon').click();
  const form = win.locator('.bot-editor');
  await form.locator('input').first().fill('工作日简报');
  await form.locator('textarea').fill('fixture-brief');
  await form.locator('input[type=time]').fill('09:30');
  await until(() => form.locator('button[type=submit]').isEnabled());
  await shot(win, 'schedule-create');
  await form.locator('button[type=submit]').click();
  await win.locator('.bot-schedule .bot-record').first().waitFor();
  await win.locator('.bot-schedule [role=switch]').first().click();
  await until(async () => !(await api('bot/schedules')).items[0].enabled);
  await win.locator('.bot-schedule .bot-record').first().click();
  await detail.getByText('立即运行').click();
  await message('简报已交付').waitFor();
  await detail.locator('.bot-record').first().waitFor();
  await shot(win, 'schedule-history');
  await detail.getByText('编辑任务').click();
  await form.locator('input[type=time]').fill('10:30');
  await until(() => form.locator('button[type=submit]').isEnabled());
  await form.locator('button[type=submit]').click();
  await until(async () => (await api('bot/schedules')).items[0].time === '10:30');
  await detail.locator('.bot-back').click();
  await goBack();
  await win.locator('.bot-plan-rows').getByText('已暂停').waitFor();
  console.log('PASS: delivery version selection, quoting, scheduling, pause, run and edit');

  await send('打开登录页会话');
  await side.waitFor();
  const session = win.locator('.session-page');
  const main = win.locator('.session-page .session-compose textarea').first();
  await main.waitFor();
  await main.fill('把倒计时改成 30 秒');
  await input.fill('把这个 Topic 加到明早的简报。');
  await pause(500);
  await shot(win, 'dual');
  assert.ok(
    await bot
      .locator('.bot-chat-scroll')
      .evaluate((el) => Math.abs(el.scrollHeight - el.scrollTop - el.clientHeight) < 2),
    'the side transition must keep the latest response above the composer',
  );
  const botRect = await rect(bot),
    leftRect = await rect(session);
  assert.ok(Math.abs(botRect.width - 461) < 1, JSON.stringify(botRect));
  assert.ok(Math.abs(leftRect.width - 712) < 2, JSON.stringify(leftRect));
  assert.ok(Math.abs(leftRect.x + leftRect.width - botRect.x) <= 1);
  const buttons = await win.locator('.session-send-actions>.chat-send:visible').evaluateAll((nodes) =>
    nodes.map((b) => {
      const box = b.getBoundingClientRect();
      return { y: box.y + box.height / 2, w: box.width, h: box.height, r: getComputedStyle(b).borderRadius };
    }),
  );
  console.log('Paired send buttons', buttons);
  assert.equal(buttons.length, 2);
  assert.ok(buttons.every((b) => b.w === 32 && b.h === 32 && b.r === '50%'));
  assert.equal(buttons[0].y, buttons[1].y);
  assert.equal(buttons[1].y, 848);
  const tools = win
    .locator('.session-header .session-view-actions button[aria-pressed]:not(.terminal-toggle)')
    .last();
  await tools.click();
  await bot.waitFor({ state: 'hidden' });
  await session.locator('.session-tools').waitFor();
  await shot(win, 'tools');
  await tools.click();
  await side.waitFor();
  assert.equal(await main.inputValue(), '把倒计时改成 30 秒');
  assert.equal(await input.inputValue(), '把这个 Topic 加到明早的简报。');
  await tab('pulse').click();
  await side.locator('.bot-file-row,.bot-tile').first().waitFor();
  assert.ok(await main.isVisible());
  assert.ok(!(await input.isVisible()));
  await side.locator('.bot-nav-back').click();
  assert.equal(await input.inputValue(), '把这个 Topic 加到明早的简报。');
  // A later decision to type in the Session wins over an earlier navigation.
  await send('稍后打开登录页会话');
  await job('正在定位').waitFor();
  await main.fill('保存这个草稿，不要切走');
  await message('已保留当前页面').waitFor();
  assert.equal(await main.inputValue(), '保存这个草稿，不要切走');
  await input.fill('管家草稿');
  await win.getByRole('button', { name: '展开管家' }).click();
  await bot.locator('.bot-tools').waitFor();
  await win.getByRole('button', { name: '收至侧栏' }).click();
  await side.waitFor();
  await main.waitFor();
  assert.equal(await main.inputValue(), '保存这个草稿，不要切走');
  assert.equal(await input.inputValue(), '管家草稿');
  await win.keyboard.press('Control+Backquote');
  await bot.waitFor({ state: 'hidden' });
  await session.locator('.session-tools').waitFor();
  await tools.click();
  await side.waitFor();
  await win.locator('.bot-heading .bot-icon').last().click();
  assert.ok(await main.isVisible());
  await panel(win);
  assert.equal(await input.inputValue(), '管家草稿');
  console.log('PASS: no stolen focus, paired drafts, session file tools and terminal priority');
  await send('整理周报，再找一下登录说明。');
  await job('6/9').waitFor();
  const split = win.locator('.bot-entry[data-kind=user]').filter({ hasText: '整理周报，再找一下登录说明。' });
  await until(async () => (await split.locator('.bot-chip').count()) === 2);
  await split.locator('.bot-chip').first().click();
  await shot(win, 'split');
  await split.locator('.bot-expand[data-open=true]').getByRole('button', { name: '停止' }).click();
  await split.locator('.bot-chip').filter({ hasText: '已停止' }).waitFor();
  await split.locator('.bot-chip').filter({ hasText: '已交付' }).waitFor();
  console.log('PASS: single-message delegation and per-job stop');

  if (!((await tab('pulse').getAttribute('aria-pressed')) === 'true')) await tab('pulse').click();
  const labels = [
    '验证码有效期',
    '侧栏动效',
    '长标题截断',
    '错误提示',
    '设置页搜索',
    '快捷键冲突',
    '订阅过期',
    '图片上传',
    '用量统计',
    '历史记录',
    '邀请邮件',
    '桌面通知',
    '账号同步',
    '权限验证',
    '空间切换',
    '项目排序',
    '跟进状态',
    '暗色对比度',
    '断网恢复',
    '移动端登录与消息通知的完整回归检查，含首次配对、重连与设备撤销',
  ];
  const pending = await Promise.all(
    labels.map((name, i) =>
      api('bot/send', {
        id: require('node:crypto').randomUUID(),
        space: 'personal',
        project: project.id,
        text: '检查发布项 ' + String(i + 1).padStart(2, '0') + ' · ' + name,
      }),
    ),
  );
  await until(async () => (await api('bot/jobs')).items.filter((j) => j.progress?.total === 13).length === 20);
  const all = section('jobs').filter({ hasText: '20' });
  await all.click();
  const jobs = win.locator('.bot-tools .bot-job');
  assert.equal(await jobs.count(), 20);
  assert.equal(await jobs.locator('.bot-activity-project').and(win.getByText(project.name, { exact: true })).count(), 20);
  assert.equal(await jobs.locator('.bot-task-device svg').count(), 20);
  await shot(win, 'many');
  await win.locator('.bot-tools .bot-search input').fill('撤销');
  assert.equal(await jobs.count(), 1);
  await jobs.first().click();
  const selected = win.locator('.bot-work[data-job="' + pending[19].flow + '"]');
  await selected.locator('[data-open=true]').waitFor();
  await shot(win, 'locate');
  await selected.getByRole('button', { name: '停止' }).click();
  await selected.locator('.bot-chip').filter({ hasText: '已停止' }).waitFor();
  assert.equal((await api('bot/jobs')).items.length, 19);
  await win.locator('.bot-tools .bot-search input').fill('验证码');
  await jobs.first().click();
  const first = win.locator('.bot-work[data-job="' + pending[0].flow + '"]');
  await first.locator('[data-open=true]').waitFor();
  await pause(480);
  const pos = (await rect(first)).y;
  await api('bot/send', {
    id: require('node:crypto').randomUUID(),
    space: 'personal',
    project: project.id,
    text: 'fixture-cli',
  });
  await message('CLI verified').waitFor({ state: 'attached' });
  await win
    .locator('.bot-jumps')
    .getByText(/新消息/)
    .waitFor();
  assert.ok(Math.abs((await rect(first)).y - pos) < 1);
  await shot(win, 'unread');
  await win
    .locator('.bot-jumps')
    .getByText(/新消息/)
    .click();
  await until(() =>
    win
      .locator('.bot-chat-scroll')
      .evaluate((el) => Math.abs(el.scrollHeight - el.clientHeight - el.scrollTop) < 2),
  );
  await Promise.all(pending.slice(0, -1).map(({ flow }) => api('bot/jobs/' + flow + '/stop', {})));
  await until(async () => (await api('bot/jobs')).items.length === 0);
  console.log(
    'PASS: 20 overlapping jobs, long titles, search, direct jump, individual cancellation, reading anchor and new results',
  );

  await goBack();
  await send('创建 Cala Test 3 项目并准备初始化');
  await job('Cala Test 3 初始化').waitFor();
  await send('打开它的 Radar');
  await message('已打开 Cala Test 3 的 Radar').waitFor();
  await win.locator('.workspace-radar .radar-workspace').waitFor();
  const waiting = (await api('bot/jobs')).items;
  assert.equal(waiting.length, 1);
  assert.equal(waiting[0].progress.step, '初始化工作区');
  assert.equal((await api('snapshot')).projects.filter((p) => p.name === 'Cala Test 3').length, 1);
  await shot(win, 'dependency');
  await api('bot/jobs/' + waiting[0].id + '/stop', {});
  await until(async () => (await api('bot/jobs')).items.length === 0);
  console.log(
    'PASS: the dependent request opened Radar after project creation but before initialization finished',
  );
  await win.getByRole('button', { name: '展开管家' }).click();
  await win.locator('.bot-heading .bot-icon').last().click();
  await bot.waitFor({ state: 'hidden' });
  const batch = await api('bot/send', {
    id: require('node:crypto').randomUUID(),
    space: 'personal',
    project: project.id,
    text: '分别导出所有发行记录',
  });
  await until(async () => (await api('workspace/activity?flow=' + batch.flow)).items[0].state === 'idle');
  await panel(win);
  await message('已交付 66 份').waitFor();
  assert.equal(await chat.locator('.bot-file').filter({ hasText: '发布记录' }).count(), 66);
  await win.locator('.bot-pulse .bot-tile').nth(2).waitFor();
  assert.equal(await win.locator('.bot-pulse .bot-tile').count(), 3);
  await section('files').click();
  const files = win.locator('.bot-tools .bot-file').filter({ hasText: '发布记录' });
  const scroll = win.locator('.bot-tool-scroll:not([inert])');
  await files.first().waitFor();
  await scroll.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await until(async () => (await files.count()) > 32);
  await scroll.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await until(async () => (await files.count()) === 66);
  await send('fixture-cli');
  await until(async () => (await chat.getByText('CLI verified').count()) >= 2);
  assert.equal(await files.count(), 66);
  assert.ok(await scroll.evaluate((el) => el.scrollTop > 500));
  console.log('PASS: reconnected across 66 files and retained all loaded pages during new activity');
};
