// node scripts/desktop/fork-turn-test.cjs case | reference
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {withCore, through} = require('./core.cjs');
const {native} = require('./native.cjs');
const zh = require('../../desktop/src/i18n/locales/zh-CN.json');

const title = '核对退款金额';
const prompt = '复查退款明细';
const sourceRow = title + '~·~' + zh.boardDone;

// withCore seeds this completed Codex session in a real Checkout worktree.
// Both answers come from scripts/fixtures/readme_board.py.
async function twoTurns({api, until}) {
  const source = (await api('snapshot')).tasks.find(t => t.title === title);
  assert.ok(source, 'Expected the standard Checkout fixture');
  const route = 'tasks/' + source.id;
  const first = await api(route);
  assert.equal(first.status, 'completed');
  assert.equal(first.session.agent, 'codex');
  assert.ok(first.completed_event > 0);
  assert.equal(fs.readFileSync(path.join(first.worktree, 'totals.txt'), 'utf8'), title);

  await api(route + '/reply', {prompt: '验证项目切换', expected_idle: true});
  const parent = await until(async () => {
    const task = await api(route);
    assert.notEqual(task.status, 'failed', 'Second fixture turn failed');
    return task.status === 'completed' && task.completed_event > first.completed_event && task;
  });
  const {entries} = await api(route + '/session/history?turns=true');
  assert.deepEqual(entries.map(e => e.event_id), [first.completed_event, parent.completed_event]);
  assert.deepEqual(entries.map(e => e.text), ['退款金额已核对', '项目切换验证通过']);
  const row = (await api('snapshot')).tasks.find(t => t.id === parent.id);
  if (row.unread_event) await api('tasks/read', {[parent.id]: row.unread_event});
  return {parent, earlier: entries[0], latest: entries[1]};
}

// Observe the actual idempotency key without changing or discarding any response.
async function createFork(ctx, parent, turn, instruction, steps) {
  const keys = [], runs = [], cutoffs = [];
  const inherited = turn.event_id === parent.completed_event ? 2 : 1;
  await through(ctx, req => {
    if (req.method === 'POST' && req.url === '/v1/tasks') keys.push(req.headers['idempotency-key']);
    if (req.method === 'POST' && /^\/v1\/tasks\/[^/]+\/run$/.test(req.url)) runs.push(req.url);
    if (req.url.startsWith('/v1/events?')) {
      const query = new URL(req.url, ctx.env.CALA_URL).searchParams;
      if (query.get('task_id') === parent.id && query.has('before')) cutoffs.push(Number(query.get('before')));
    }
    return false;
  }, async client => {
    await native(client, [
      'until=connected:true', 'tap=Checkout', 'until=scoped:true,done_cards:1',
      'button=' + sourceRow, 'wait=400', ...steps,
      'text=' + instruction, 'until=submit:true,prompt:' + instruction.length,
      'key=cmd-enter', 'until=form:false,session:true,error:false',
      'until=status:completed,turns:1,answered_turn:true,error:false',
      // Inspect the freshly opened child before navigating away or reopening it.
      'until=ancestor:true,parent_open:false', 'tap=' + zh.forkFrom + '~·~' + title,
      'until=parent_open:true,parent_loading:false,parent_more:false,parent_cutoff:true,parent_turns:' + inherited,
      'expect=turns:1,error:false',
    ]);
  });
  assert.equal(keys.length, 1, 'Expected exactly one task creation');
  assert.ok(keys[0], 'Missing task creation receipt key');
  const receipt = await ctx.api('operations/' + keys[0]);
  assert.equal(receipt.state, 'finished');
  assert.equal(receipt.status, 200);
  const child = receipt.result;
  assert.deepEqual(runs, ['/v1/tasks/' + child.id + '/run']);
  assert.equal(child.topic_id, parent.topic_id);
  assert.equal(child.parent_task_id, parent.id);
  assert.equal(child.fork_from, parent.id);
  assert.equal(child.fork_at, turn.event_id);
  assert.ok(cutoffs.includes(child.fork_at + 1), 'Missing bounded parent history read: ' + cutoffs);
  assert.equal(child.prompt, instruction);
  const saved = await ctx.api('tasks/' + child.id);
  assert.equal(saved.status, 'completed');
  assert.equal(saved.fork_at, turn.event_id);
  assert.equal(saved.session.agent, 'codex');
  assert.notEqual(fs.realpathSync(saved.worktree), fs.realpathSync(parent.worktree));
  assert.equal(fs.readFileSync(path.join(saved.worktree, 'totals.txt'), 'utf8'), title);
  console.log('PASS', instruction, 'fork_at', saved.fork_at);
}

async function runCase(ctx) {
  const {parent, earlier, latest} = await twoTurns(ctx);
  // conversation.rs exposes the second control in each assistant action strip
  // as Fork. AccessKit resolves the real upper/lower button even if text reflows.
  const fork = zh.forkSession;
  const blank = 'until=form_kind:Task,fork:false,prompt:0,submit:false';
  const selected = 'until=form_kind:Task,fork:true,prompt:0,submit:false';
  await createFork(ctx, parent, earlier, prompt, [
    'click=1357,205', blank, 'button=' + zh.blankSession, 'key=escape', 'until=form:false',
    'tap=' + sourceRow, 'until=task_id:' + parent.id + ',turns:2,status:completed',
    'wait=720', 'tap=' + fork + '|bottom', selected, 'button=' + latest.text,
    'key=escape', 'until=form:false,turns:2',
    'hover_button=' + fork + '|top', 'wait=220', 'fork-turn-before',
    'tap=' + fork + '|top', selected, 'button=' + earlier.text,
    'move=5,3', 'wait=650', 'fork-turn-dialog',
  ]);

  // Reopen the same board and use the ordinary task context menu. It must
  // still show the source title and fork at the latest completed event.
  await createFork(ctx, parent, latest, '复查最新进展', [
    'right_button=' + sourceRow, 'until=git_menu:true', 'tap=' + fork,
    selected, 'button=' + title,
  ]);
  assert.equal((await ctx.api('tasks/' + parent.id)).completed_event, latest.event_id);
}

async function reference(ctx) {
  const {parent, earlier, latest} = await twoTurns(ctx);
  const {electron} = require('./electron.cjs');
  await electron(ctx, async ({page, open, one, shot}) => {
    await open();
    await page.locator('.project-name').filter({hasText: /^Checkout$/}).first().click();
    await one('.board-task-link[data-board-task="' + parent.id + '"]').click();
    const fork = page.locator('.chat-assistant .message-actions')
      .getByRole('button', {name: zh.forkSession, exact: true});
    await fork.nth(1).waitFor();
    assert.equal(await fork.count(), 2);
    const dialog = one('.topic-create-dialog');
    const preview = text => dialog.locator('.fork-source button').getByText(text, {exact: true}).waitFor();
    await fork.last().click();
    await preview(latest.text);
    await dialog.locator('.sheet-dismiss').click();
    await dialog.waitFor({state: 'hidden'});
    await fork.first().hover();
    await shot('fork-turn-before', true, 220);
    await fork.first().click();
    await preview(earlier.text);
    assert.equal(await dialog.locator('textarea').first().inputValue(), '');
    await shot('fork-turn-dialog');
  });
}

const mode = process.argv[2] || 'case';
if (mode !== 'case' && mode !== 'reference') throw Error('Expected case or reference');
if (mode === 'case' && process.platform !== 'darwin') throw Error('The native case requires macOS AccessKit');
if (mode === 'case') process.env.CALA_TEST_AX = '1';
withCore(mode === 'case' ? runCase : reference).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
