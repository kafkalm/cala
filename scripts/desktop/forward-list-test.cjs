// Large destination picker against the same private Core in each client.
// Keep memory trials free of screenshot and resize allocations.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {directorySeed} = require('./topic-test.cjs');
const zh = require('../../desktop/src/i18n/locales/zh-CN.json');

const mode = process.argv[2] || 'many';
const query = '验收会话 11';
const phases = ['source', 'many', 'matches', 'closed'];
const settle = 2100;

async function gpui(ctx, source, targets, total, firstOverall) {
  const seen = [];
  const take = phase => ctx.trial
    ? ['move=5,3', 'wait=' + settle, 'window=state', 'probe=' + phase, 'wait=750']
    : (['source', 'closed'].includes(phase) ? ['wait=450'] : ['move=5,3', 'wait=520', 'forward-' + phase]);
  const last = targets.at(-1);
  const first = targets[0];
  const visible = t => 'until=forward_target:' + t.id + ',forward_visible:true';
  await native(ctx, [
    'until=connected:true', 'tap=Checkout', 'until=scoped:true', 'wait=450',
    'tap=' + source.title + '~·~' + zh.boardDone, 'until=task_id:' + source.id + ',answered_turn:true',
    ...take('source'), 'tap=' + zh.forward + '|bottom', 'until=forward:true,forward_count:' + total,
    ...take('many'), 'text=' + query, 'until=forward_count:10,forward_target:' + first.id, ...take('matches'),
    ...(ctx.trial ? [] : [
      'key=up', 'until=forward_target:' + last.id, ...take('last-ten'), 'expect=forward_visible:true',
      'key=down', visible(first),
      'key=cmd-a', 'text=无此目标', 'until=forward_count:0', 'key=cmd-enter', 'expect=forward:true,busy:false',
      'key=cmd-a', 'text=验收会话', 'until=forward_count:119',
      'key=up', visible(last), ...take('last'), 'key=down', visible(firstOverall),
    ]),
    'key=escape', 'until=forward:false,task_id:' + source.id + ',error:false', ...take('closed'),
  ], (phase, pid, view) => {
    assert.ok(view);
    require('./performance.cjs').sample(ctx, phase, [[pid, 'GPUI']], view);
    seen.push(phase);
  });
  if (ctx.trial) assert.deepEqual(seen, phases);
}

async function electron(ctx, source, targets) {
  await require('./electron.cjs').electron(ctx, async ({app, page, open, one, shot}) => {
    const take = async phase => {
      if (!ctx.trial) {
        if (['many', 'matches'].includes(phase)) await shot('forward-' + phase);
        return;
      }
      await page.mouse.move(5, 3);
      await page.waitForTimeout(settle);
      await require('./performance.cjs').sampleElectron(ctx, app, page, phase);
      await page.waitForTimeout(750);
    };
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('.board-task-link[data-board-task="' + source.id + '"]').click();
    const answer = page.locator('.chat-assistant').filter({hasText:'退款金额已核对'}).first();
    await answer.waitFor();
    await take('source');
    await answer.hover();
    await answer.locator('.message-forward-btn').click();
    const search = one('.forward-search-field input');
    await search.waitFor();
    await one('.forward-target-row[aria-selected=true]').waitFor();
    await take('many');
    await search.fill(query);
    const rows = page.locator('.forward-target-row');
    await page.locator('.forward-target-row[aria-selected=true]').filter({hasText:targets[0].title}).waitFor();
    assert.equal(await rows.count(), targets.length);
    await take('matches');
    await search.press('Escape');
    await search.waitFor({state:'hidden'});
    await take('closed');
  });
}

async function run(ctx) {
  const tasks = await directorySeed(ctx);
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const source = board.tasks.find(t => t.title === '核对退款金额');
  const total = board.tasks.filter(t => t.id !== source.id && t.race_state !== 'inactive' &&
    board.topics.some(topic => topic.id === t.topic_id && topic.status !== 'archived')).length;
  const targets = tasks.filter(t => t.title.startsWith(query));
  assert.equal(targets.length, 10);
  console.log('Forward destinations', total, 'matches', targets.length);
  if (mode === 'reference') return electron(ctx, source, targets);
  if (mode === 'many') return gpui(ctx, source, targets, total, tasks[0]);
  assert.equal(mode, 'memory');
  for (let trial = 1; trial <= Number(process.env.TRIALS || 3); trial++) {
    for (const client of trial % 2 ? ['GPUI', 'Electron'] : ['Electron', 'GPUI']) {
      const dir = fs.mkdtempSync(path.join(ctx.dir, 'picker-'));
      await (client === 'GPUI' ? gpui : electron)({...ctx, trial, client, dir}, source, targets, total);
    }
  }
}

if (mode === 'memory') process.env.PROFILE = 'release';
process.env.CALA_TEST_AX = '1';
withCore(run).catch(error => { console.error(error); process.exitCode = 1; });
