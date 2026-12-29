const assert = require('node:assert/strict');

module.exports = async ({ win, dir, api, shot, panel, base, chromium, devices, errors, pause }) => {
  const {task} = await api('topics/start', {
    project_id:'inspiration', title:'巡查会话', prompt:'开始跟进', agent:'codex', permission_mode:'ask_for_approval',
  });
  const route = 'tasks/' + task.id;
  const card = win.locator('[id="topic-' + task.topic_id + '"]');
  await card.locator('.execution-title').waitFor();
  const link = card.locator('.execution-task-link').first();
  if (!await link.isVisible()) await card.locator('.execution-title').click();
  await link.click();
  await win.getByText('Fixture completed', {exact:false}).first().waitFor();
  const watch = await api('bot/schedules', {
    name:'三组巡查', task:task.id, prompt:'fixture-scheduled-chat', rule:{every:5},
  });
  // Make an interval several periods overdue during an ordinary conversation.
  const current = () => api('bot/schedules/'+watch.id);
  await api(route+'/reply',{prompt:'hold',expected_idle:true});
  const db = new (require('node:sqlite').DatabaseSync)(require('node:path').join(dir,'core/cala.sqlite'));
  try {
    db.prepare('UPDATE bot_schedules SET next_at=? WHERE id=?').run(Date.now()-601000,watch.id);
  } finally { db.close(); }
  const occupied = await current();
  assert.equal(occupied.busy,false);
  assert.equal(occupied.blockedReason,'session');
  assert.equal(occupied.deferred,true);
  assert.equal((await api('bot/schedules',{id:watch.id,name:'店铺巡查'})).next,occupied.next);
  await win.locator('.session-toolbar .schedule-clock').click();
  await win.getByText('会话占用中 · 待补跑',{exact:false}).first().waitFor();
  await shot(win,'deferred');
  await win.keyboard.press('Escape');
  await pause(5100);
  assert.equal((await current()).next,occupied.next);
  assert.equal((await api('bot/schedules/'+watch.id+'/runs')).items.length,0);
  const active = (await api(route+'?metrics=true')).session;
  assert.equal(active.active_schedule,undefined);
  await api(route+'/steer',{prompt:'finish chat',expected_turn_id:active.active_turn_id});
  let session;
  for (let i=0; i<80; i++) {
    session = (await api(route+'?metrics=true')).session;
    if (session.active_schedule) break;
    await pause(100);
  }
  assert.equal(session.active_schedule,watch.id);
  const main = win.locator('.session-page .session-compose textarea').first();
  const request = '把巡查改成每 10 分钟';
  await main.fill(request);
  await main.press('Enter');
  await win.locator('.session-queue').getByText(request).waitFor();
  assert.equal((await current()).busy,true);
  assert.deepEqual((await current()).rule,{every:5});
  // A raw steer stays in the unattended turn and must still receive 403 on writes.
  await api(route+'/steer',{prompt:'report progress',expected_turn_id:session.active_turn_id});
  await win.getByText('巡查已改为每 10 分钟',{exact:false}).first().waitFor();
  assert.deepEqual((await current()).rule,{every:10});
  assert.equal((await api('bot/schedules/'+watch.id+'/runs')).items.length,1);
  await win.locator('.session-queue').waitFor({state:'hidden'});
  const turns = (await api('events?task_id='+task.id)).events.filter(e => e.kind==='started');
  assert.equal(turns.filter(e => e.payload.prompt===request).length,1);
  assert.equal(turns.at(-1).payload.schedule,undefined);
  assert.equal(turns.at(-2).payload.schedule,watch.id);
  for (const [prompt,reason] of [['approve','approval'],['question','input']]) {
    await api(route+'/reply',{prompt,expected_idle:true});
    for (let i=0; i<60 && (await current()).blockedReason!==reason; i++) await pause(100);
    const held = await current();
    assert.equal(held.blockedReason,reason);
    assert.equal(held.busy,false);
    const before = (await api(route+'/requests')).requests[0];
    assert.ok(before);
    await api('bot/schedules/'+watch.id+'/run',{},400);
    assert.equal((await api(route+'/requests')).requests[0].id,before.id);
    await api(route+'/interrupt',{});
    for (let i=0; i<60 && (await api(route)).status!=='interrupted'; i++) await pause(100);
    assert.equal((await api(route)).status,'interrupted');
  }
  await win.locator('.session-toolbar > .session-back').first().click();
  await win.locator('.session-page').waitFor({state:'hidden'});
  console.log('PASS: scheduled turn cannot edit schedules, queued user message changes interval once');
  await panel(win);
  await win.locator('.bot-pulse [data-pane=schedules]').click();
  await win.getByRole('button', {name:'新建定时任务'}).first().click();
  const form = win.locator('.schedule-form-shell');
  const select = form.locator('.schedule-time-row select');
  const submit = form.locator('[type=submit]');
  const name = '店铺人群分析 · 三组巡查';
  await form.locator('input').first().fill(name);
  await form.locator('textarea').fill('核对三组的开发进度，有变化时汇报。');
  await select.selectOption('every');
  const minutes = form.locator('input[type=number]');
  assert.equal(await minutes.inputValue(), '5');
  await minutes.fill('0');
  await form.locator('[type=submit]:disabled').waitFor();
  await minutes.fill('5');
  await form.locator('[type=submit]:enabled').waitFor();
  await shot(win,'desktop-interval');
  await submit.click();
  await win.locator('.schedule-row-name').filter({hasText:name}).waitFor();
  const row = (await api('bot/schedules')).items.find(s => s.name === name);
  assert.deepEqual(row.rule,{every:5});
  const saved = () => api('bot/schedules/'+row.id);
  const browser = await chromium.launch({
    executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true,
  });
  try {
    const phone = await browser.newPage({...devices['iPhone 13'],viewport:{width:390,height:844},deviceScaleFactor:1,reducedMotion:'reduce'});
    phone.setDefaultTimeout(8000);
    phone.on('pageerror', (e) => errors.push(e.message));
    await phone.addInitScript(() => {
      localStorage.setItem('cala.workspace.locale','zh-CN');
      localStorage.setItem('cala.workspace.theme','dark');
    });
    const invite = await api('pairing/invites',{local_url:base});
    await require('./ios.cjs').openIOS(phone,base);
    await phone.locator('.intro-connect').tap();
    await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
    await panel(phone);
    await phone.locator('.ios-bot-nav [data-pane=pulse]').tap();
    await phone.locator('.bot-pulse [data-pane=schedules]').tap();
    await phone.locator('.schedule-row-btn').filter({hasText:name}).tap();
    await phone.getByText('每 5 分钟',{exact:true}).waitFor();
    await phone.locator('.schedule-actions .bot-secondary').tap();
    const editor = phone.locator('.schedule-form-shell');
    const choice = editor.locator('.schedule-time-row select');
    assert.equal(await choice.inputValue(),'every');
    await shot(phone,'ios-interval');
    await choice.selectOption('at');
    await editor.locator('input[type=datetime-local]').fill('2035-09-19T17:20');
    await editor.locator('[type=submit]:enabled').waitFor();
    await shot(phone,'ios-once');
    await choice.selectOption('cron');
    const cron = editor.locator('.schedule-time-row input');
    await cron.fill('0 9 * *');
    await editor.locator('[role=alert]').waitFor();
    await cron.fill('*/15 9-17 * * MON-FRI');
    await editor.locator('[type=submit]:enabled').waitFor();
    await shot(phone,'ios-cron');
    await editor.locator('[type=submit]').tap();
    await editor.waitFor({state:'hidden'});
    assert.deepEqual((await saved()).rule,{cron:'*/15 9-17 * * MON-FRI'});
    await phone.locator('.schedule-actions .bot-secondary').tap();
    await choice.selectOption('weekends');
    await editor.locator('[type=submit]:enabled').tap();
    await editor.waitFor({state:'hidden'});
    assert.deepEqual((await saved()).days,[6,7]);
    assert.equal((await saved()).rule,null);
    console.log('PASS: Electron interval, iOS preview, Cron and weekend edits via Core');
  } finally {
    await browser.close();
  }
};
