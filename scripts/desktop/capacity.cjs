// macOS. Measure the same private Core on both clients. Only protocol events
// are generated; the normal desktop window handles every open and close.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { withCore } = require('./core.cjs');
const { electron } = require('./electron.cjs');
const { native } = require('./native.cjs');
const { longSession, footprintSeries } = require('./performance.cjs');

const trials = Number(process.env.TRIALS || 5);
const cycles = Number(process.env.REOPENS || 20);
const settle = Number(process.env.CLOSE_MS || 60000);
const goals = (process.env.EVENT_COUNTS || '0,100,10000').split(',').map(Number);
const prefix = '核对退款记录 #';
const output = { trials, cycles, settle, runs: [] };
process.env.PROFILE = 'release';
process.env.CALA_DESKTOP_BENCH = '1';

// Cursor IDs are global. Count actual task events, including the initial turn.
async function countEvents(c, task, after = 0) {
  let count = 0;
  for (;;) {
    const page = await c.api('events?task_id=' + task + '&after=' + after);
    assert(page.events.every(e => e.task_id === task && e.id > after));
    count += page.events.length;
    after = page.next_cursor;
    if (page.events.length < 100) return { count, after };
  }
}

async function populate(c, target) {
  if (!target) return { target, count: 0, turns: 0 };
  let count = 0, after = 0, turns = 0, perTurn = 12, task;
  while (count < target) {
    const extra = Math.max(1, Math.ceil((target - count) / perTurn));
    task = await longSession(c, turns + extra, prefix, turns + 1);
    const added = await countEvents(c, task.id, after);
    assert(added.count > 0);
    turns += extra;
    count += added.count;
    after = added.after;
    perTurn = added.count / extra;
  }
  console.log('Built', count, 'events with', turns, 'additional turns');
  return { target, count, turns, after, task: task.id };
}

function scenario(size) {
  const steps = [];
  const mark = key => steps.push(['mark', key]);
  const wait = ms => steps.push(['wait', ms]);
  const open = () => steps.push(['open'], ['wait', 1080], ['verify']);
  const close = () => steps.push(['close']);
  wait(2350);
  if (size.count) steps.push(['checkout'], ['wait', 760]);
  mark('board');
  wait(4100);
  if (size.count) {
    mark('first');
    open();
    mark('reading');
    wait(4100);
    mark('back');
    close();
    wait(900);
    mark('warm');
    wait(4100);
    mark('repeat');
    for (let i = 0; i < cycles; i++) {
      if (i) wait(680);
      open();
      close();
    }
    mark('closed');
    wait(settle);
  }
  mark('end');
  return steps;
}

async function gpui(c, size, steps, stamp) {
  const commands = [];
  for (const [kind, v] of steps) {
    if (kind === 'mark' || kind === 'wait') commands.push(kind + '=' + v);
    if (kind === 'checkout') commands.push('click=65,354', 'move=5,3');
    if (kind === 'open') commands.push('click=1150,302', 'move=5,3');
    if (kind === 'verify') commands.push('until=task_id:' + size.task + ',cursor:' + size.after,
      'expect=later:false,error:false', 'anchor=end');
    if (kind === 'close') commands.push('click=995,86','move=5,3','until=session:false','anchor=closed');
  }
  await native({ ...c, timeout: 350000 }, commands, stamp);
}

async function chromium(c, size, steps, stamp) {
  const dir = fs.mkdtempSync(path.join(c.dir, 'repeat-'));
  await electron({ ...c, dir }, async ({ app, page, one, open }) => {
    await open();
    const chat = page.locator('.session-scroll:visible').first();
    for (const [kind, v] of steps) {
      if (kind === 'mark') stamp(v, app.process().pid);
      if (kind === 'wait') await page.waitForTimeout(v);
      if (kind === 'checkout') await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
      if (kind === 'open') await one('[data-stage=SHIPPED] .board-task-link').click();
      if (kind === 'verify') {
        await chat.getByText(prefix + size.turns, { exact: true }).last().waitFor();
        assert(await chat.evaluate(node => node.scrollHeight-node.clientHeight-node.scrollTop < 3),
          'Electron did not return to latest message');
      }
      if (kind === 'close') {
        await one('.session-back').click();
        await chat.waitFor({state:'hidden'});
      }
      if (['checkout','open','close'].includes(kind)) await page.mouse.move(5,3);
    }
  });
}

async function measure(c, size, client, trial) {
  const driver = client === 'GPUI' ? gpui : chromium;
  const {markers, samples} = await footprintSeries(c, client, stamp => driver(c, size, scenario(size), stamp));
  const {target,count,turns} = size;
  output.runs.push({target,count,turns,trial,client,markers,samples});
  fs.writeFileSync(path.join(c.out,'capacity.json'),JSON.stringify(output));
  console.log('Measured',client,trial,count,'events,',samples.length,'samples, last',
    Math.round(samples.at(-1).current / 1048576),'MiB');
}

(async () => {
  for (const target of goals) {
    if (target === 0) process.env.EMPTY = '1';
    else delete process.env.EMPTY;
    await withCore(async c => {
      const size = await populate(c, target);
      for (let trial=1; trial<=trials; trial++) {
        const order = trial % 2 ? ['GPUI','Electron'] : ['Electron','GPUI'];
        for (const client of order) await measure(c, size, client, trial);
      }
      if (size.task) assert.equal((await countEvents(c, size.task)).count, size.count);
    });
  }
})().catch(e=>{console.error(e);process.exitCode=1});
