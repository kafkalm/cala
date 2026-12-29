// The same 120-session topic for native checks, Electron reference and
// Release measurements. Keep screenshot allocations out of memory runs.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {electron} = require('./electron.cjs');
const {native} = require('./native.cjs');
const {sample, sampleElectron} = require('./performance.cjs');
const {directorySeed} = require('./topic-test.cjs');

const query = '验收会话 11';
const phases = ['board', 'rail', 'filtered', 'closed'];
const scenes = {rail: 'rail-directory', filtered: 'rail-filtered'};
const settle = 2100;

async function gpui(ctx, task, match) {
  const seen = [];
  const take = phase => ctx.trial
    ? ['move=5,3', 'wait=' + settle, 'window=state', 'probe=' + phase, 'wait=750']
    : (scenes[phase] ? ['move=5,3', 'wait=650', scenes[phase]] : ['wait=600']);
  const first = match.title;
  const last = '验收会话 119';
  await native(ctx, [
    'until=connected:true', 'wait=1600', 'tap=Checkout', 'until=scoped:true', ...take('board'),
    'tap=' + task.title + '~·~工作中', 'until=task_id:' + task.id, 'wait=680', 'tap=展开会话',
    'until=rail_results:120,rail_done:1,tools:true,files:true', ...take('rail'),
    'native=ax:focus:全部', 'key=shift-tab', 'wait=250', 'text=' + query,
    'until=rail_results:10,rail_done:0', ...take('filtered'),
    ...(ctx.trial ? [] : [
      'native=ax:focus:' + first, 'key=up', 'wait=250', 'native=ax:focused:' + last,
      'key=down', 'wait=250', 'native=ax:focused:' + first, 'key=enter',
      'until=task_id:' + match.id + ',rail_results:10,session_full:true',
    ]),
    'tap=返回看板', 'until=session:false,rail_width:0', ...take('closed'),
  ], (phase, pid, view) => {
    assert.ok(view);
    sample(ctx, phase, [[pid, 'GPUI']], view);
    seen.push(phase);
  });
  if (ctx.trial) assert.deepEqual(seen, phases);
}

async function reference(ctx, task) {
  await electron(ctx, async ({app, page, open, one, shot}) => {
    async function take(phase) {
      if (!ctx.trial) {
        if (scenes[phase]) await shot(scenes[phase]);
        return;
      }
      await page.mouse.move(5, 3);
      await page.waitForTimeout(settle);
      await sampleElectron(ctx, app, page, phase);
      await page.waitForTimeout(750);
    }
    await open();
    await page.waitForTimeout(1600);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    const row = one('.board-task-link[data-board-task="' + task.id + '"]');
    await row.waitFor();
    await take('board');
    await row.click();
    await page.waitForTimeout(680);
    await one('.session-expand').click();
    await one('.files-heading').waitFor();
    const counts = page.locator('.topic-rail-filters button span');
    assert.deepEqual(await counts.allTextContents(), ['120', '0', '119', '1']);
    await take('rail');
    await one('.topic-rail-search input').fill(query);
    await page.waitForFunction(() => document.querySelectorAll('[data-rail-task]').length === 10);
    assert.deepEqual(await counts.allTextContents(), ['10', '0', '10', '0']);
    await take('filtered');
    await one('.topic-rail-back').click();
    await one('.topic-fullscreen-rail').waitFor({state:'hidden'});
    await row.waitFor();
    await take('closed');
  });
}

async function terminal(ctx) {
  const [first, second] = await directorySeed(ctx, 2);
  const file = path.join(ctx.env.HOME, 'shell-check');
  let pid;
  await native(ctx, [
    'until=connected:true', 'tap=Checkout', 'until=scoped:true',
    'tap=验收会话~001~·~已完成', 'until=task_id:' + first.id, 'wait=500',
    'tap=展开会话', 'until=rail_results:3,tools:true', 'wait=450',
    'key=cmd-t', 'until=tab:terminal,term_ready:true', 'wait=550',
    'text=echo $$ > ~/shell-check; sleep 2; echo DONE >> ~/shell-check', 'key=enter',
    'wait=400', 'mark=start', 'tap=验收会话~002', 'until=task_id:' + second.id,
    'wait=600', 'mark=away', 'tap=验收会话~001',
    'until=task_id:' + first.id + ',tab:terminal,term_ready:true', 'wait=1500',
    'mark=back', 'key=cmd-w', 'until=tabs:0', 'wait=500', 'mark=closed',
  ], step => {
    const lines = fs.readFileSync(file, 'utf8').trim().split('\n');
    if (step === 'start') {
      pid = Number(lines[0]);
      assert.ok(pid > 1);
    }
    if (step === 'closed') {
      assert.throws(() => process.kill(pid, 0), {code:'ESRCH'});
    } else {
      process.kill(pid, 0);
      if (step === 'back') assert.deepEqual(lines, [String(pid), 'DONE']);
    }
  });
}

async function run(ctx) {
  if (process.argv[2] === 'terminal') return terminal(ctx);
  const tasks = await directorySeed(ctx);
  const task = (await ctx.api('snapshot')).tasks.find(t =>
    t.topic_id === tasks[0].topic_id && t.status === 'running');
  assert.ok(task);
  const match = tasks.find(t => t.title.startsWith(query));
  if (process.argv[2] === 'reference') return reference(ctx, task);
  if (process.argv[2] !== 'memory') return gpui(ctx, task, match);
  for (let trial = 1; trial <= Number(process.env.TRIALS || 3); trial++) {
    const order = trial % 2 ? ['GPUI', 'Electron'] : ['Electron', 'GPUI'];
    for (const client of order) {
      const dir = fs.mkdtempSync(path.join(ctx.dir, 'directory-'));
      await (client === 'GPUI' ? gpui : reference)({...ctx, trial, client, dir}, task, match);
    }
  }
}

if (process.argv[2] === 'memory') process.env.PROFILE = 'release';
process.env.CALA_TEST_AX = '1';
withCore(run).catch(error => { console.error(error); process.exitCode = 1; });
