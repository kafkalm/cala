// macOS capture, private Core, and the same protocol fixture as smoke_project_history.py.
const assert = require('node:assert/strict');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const board = c => c.api('workspace/spaces/personal/snapshot?cards=true');
const scope = ['until=connected:true', 'tap=Checkout', 'until=scoped:true,done_cards:1'];
const title = '核对退款金额';
// The first command in the Topic context menu is Open Full Screen.
const fullscreen = ['right_button=Topic~·~' + title, 'until=card_menu:true',
  'key=home', 'key=enter', 'until=card_menu:false,rail_width:240'];

async function deletion(c, tree) {
  const {parent, fork} = tree ? await require('./related-test.cjs').branch(c)
    : {parent: (await c.api('snapshot')).tasks.find(t => t.title === title)};
  const ids = tree ? [parent.id, fork.id] : [parent.id];
  const route = 'tasks/' + parent.id + '?delete_preview=true';
  const preview = await c.api(route);
  assert.deepEqual(preview.sessions.map(s => s.id), ids);
  assert.ok(preview.revision);
  if (tree) assert.ok(preview.sessions[1].fork);
  const name = tree ? 'delete-tree' : 'delete-single';
  // Git actions vary by checkout. Delete is the final enabled session command.
  const menu = ['right_button=' + title, 'until=git_menu:true'];
  const inspect = ['until=git_menu:false,delete_targets:' + ids.length,
    'button=确认删除'];
  let cancelled = false;
  const teamMenu = tree ? ['right_button=子会话~·~' + title, 'until=git_menu:true,card_menu:false',
    'key=escape', 'until=git_menu:false'] : [];
  await native(c, [...scope, ...teamMenu, ...fullscreen, 'until=session_full:true',
    'tap=' + title, 'until=task_id:' + parent.id, ...menu, name + '-menu', 'tap=删除会话', ...inspect, name, 'tap=取消',
    'until=delete_targets:0,task_id:' + parent.id, 'probe=cancel', ...menu, 'key=end', 'key=enter', ...inspect, 'tap=确认删除',
    'until=session:false,rail_width:240,busy:false', 'button=新建会话|right', name + '-empty',
    'tap=新建会话|right', 'until=form_kind:Task', 'key=escape', 'until=form:false',
    'tap=返回看板', 'until=rail_width:0,session:false', ...fullscreen,
    'expect=session:false', 'button=新建会话|right', name + '-reopened',
    'expect=rail_results:0,rail_done:0', 'tap=新建会话|left', 'until=form_kind:Task', 'key=escape', 'until=form:false'], async () => {
    assert.deepEqual(await c.api(route), preview);
    assert.equal((await c.api('session-retention')).trashed, 0);
    cancelled = true;
  });
  assert.ok(cancelled);
  const trash = await c.api('session-retention');
  assert.deepEqual(trash.sessions.map(s => s.id).sort(), [...ids].sort());
  const after = await board(c);
  assert.ok(after.topics.some(t => t.id === parent.topic_id && !t.entry_task_id));
  assert.ok(!after.tasks.some(t => t.topic_id === parent.topic_id));
}

async function history(c) {
  const before = await board(c);
  const project = before.projects.find(p => p.name === 'Checkout').id;
  const source = 'project-sessions?project_id=' + encodeURIComponent(project) + '&history=';
  const external = (await c.api(source + 'codex')).items;
  assert.deepEqual(external.map(row => row.thread), ['external-session']);
  const prompt = '请把字体嵌入导出的报告';
  const open = [...scope, 'key=cmd-n', 'until=form_kind:Topic', 'tap=已有会话'];
  const original = before.topics.map(t => t.id).sort();
  // An already linked session opens in place. The later preview checks the
  // original topic set again, before the only write in this scenario.
  const existing = before.tasks.find(t => t.title === title);
  await native(c, [...open, 'button=' + title, 'text=退款', 'until=project_history_rows:1',
    'tap=' + title, 'until=task_id:' + existing.id + ',status:completed']);
  let previewed = false;
  await native(c, [...open, 'button=' + external[0].title, 'text=missing',
    'until=project_history_rows:0', 'history-no-results', 'resize=1170,720', 'wait=350',
    'key=cmd-a', 'text=中文字体',
    'until=project_history_rows:1', 'tap=' + external[0].title, 'button=从这里新开',
    'resize=1440,868', 'wait=420', 'history-reply', 'tap=从这里新开', 'button=新开并发送', 'text=' + prompt,
    'history-copy', 'probe=preview', 'tap=新开并发送',
    'until=session:true,status:completed,error:false', 'history-created'], async () => {
    assert.deepEqual((await board(c)).topics.map(t => t.id).sort(), original);
    previewed = true;
  });
  assert.ok(previewed);
  const created = (await board(c)).topics.filter(t => !original.includes(t.id));
  assert.equal(created.length, 1);
  const [topic] = created;
  assert.equal(topic.project_id, project);
  assert.equal(topic.title, external[0].title);
  const id = topic.entry_task_id;
  const task = await c.api('tasks/' + id);
  assert.equal(task.prompt, prompt);
  assert.ok(task.session.native_session_id);
  assert.notEqual(task.session.native_session_id, external[0].thread);
  const {events} = await c.api('events?task_id=' + id);
  assert.deepEqual(events.filter(e => e.payload?.method === 'fixture/fork').map(e => e.payload.params),
    [{parent: external[0].thread, turn: 'ready'}]);
  const linked = await c.api(source + 'linked&search=' + encodeURIComponent('中文字体'));
  assert.deepEqual(linked.items.map(row => [row.task, row.open]), [[id, true]]);
}

async function historyReference(c) {
  const {electron} = require('./electron.cjs');
  await electron(c, async ({page, open, shot}) => {
    await open();
    await page.locator('.project-name').filter({hasText: /^Checkout$/}).first().click();
    await page.keyboard.press('Meta+n');
    await page.getByRole('button', {name: '已有会话', exact: true}).click();
    const search = page.locator('.history-search input');
    const list = page.locator('.history-list button');
    const source = list.filter({hasText:'导出报告的中文字体'});
    await source.waitFor();
    await search.fill('missing');
    await list.first().waitFor({state:'hidden'});
    await shot('history-no-results');
    await search.fill('中文字体');
    await source.click();
    const branch = page.getByRole('button', {name: '从这里新开', exact: true});
    await branch.waitFor();
    await shot('history-reply');
    await branch.click();
    await page.locator('.history-copy textarea').fill('请把字体嵌入导出的报告');
    await shot('history-copy');
  });
}

async function reference(c) {
  const {electron} = require('./electron.cjs');
  const {parent, fork} = await require('./related-test.cjs').branch(c);
  const {sessions} = await c.api('tasks/' + parent.id + '?delete_preview=true');
  assert.deepEqual(sessions.map(s => s.id), [parent.id, fork.id]);
  assert.ok(sessions[1].fork);
  await electron(c, async ({page, open, shot}) => {
    await open();
    await page.locator('.project-name').filter({hasText: /^Checkout$/}).first().click();
    const card = page.getByRole('article').filter({has: page.locator('.execution-title', {hasText: title})});
    await card.locator('.execution-title > strong').dblclick();
    const row = page.locator(`[data-rail-task="${parent.id}"]`);
    await row.click();
    await row.click({button: 'right'});
    await page.getByRole('menuitem', {name: '删除会话', exact: true}).click();
    const dialog = page.getByRole('dialog', {name: '将 2 个会话移入回收站？ · ' + title, exact: true});
    const children = dialog.getByRole('list', {name: '子会话'});
    await children.getByRole('listitem').filter({hasText: sessions[1].title}).waitFor();
    await dialog.getByRole('button', {name: '确认删除', exact: true}).and(page.locator(':enabled')).waitFor();
    await shot('delete-tree');
    await dialog.getByRole('button', {name: '确认删除', exact: true}).click();
    await page.locator('.topic-rail-empty-list button').waitFor();
    await page.waitForTimeout(480);
    await shot('delete-tree-empty');
  });
}

if (require.main === module) (async () => {
  if (process.argv[2] === 'reference') return withCore(reference);
  const tests = {single: c => deletion(c, false), tree: c => deletion(c, true), history};
  if (process.argv[2] === 'historyReference') tests.historyReference = historyReference;
  for (const name of process.argv.length > 2 ? process.argv.slice(2) : Object.keys(tests)) {
    assert.ok(Object.hasOwn(tests, name), 'Unknown case ' + name);
    if (name === 'history' || name === 'historyReference') {
      // withCore sets HOME, CODEX_HOME, CLAUDE_CONFIG_DIR and XDG_CONFIG_HOME.
      // Remove other local history overrides BEFORE spawning Core.
      for (const key of ['PI_CODING_AGENT_DIR', 'DSH_HOME', 'OPENCODE_DB', 'XDG_DATA_HOME'])
        delete process.env[key];
      process.env.CALA_TEST_PROJECT_HISTORY = '1';
    }
    await withCore(tests[name]);
  }
})().catch(e => { console.error(e); process.exitCode = 1; });
