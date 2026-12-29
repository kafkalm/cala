// The same 20 projects and 1,000 saved topics, with no Agent processes.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { withCore } = require('./core.cjs');
const { native } = require('./native.cjs');
const { electron } = require('./electron.cjs');
const { sample } = require('./performance.cjs');

process.env.EMPTY = '1';
const title = n => '核对订单' + String(n).padStart(4, '0') + '的退款进度';
const first = title(1);

async function populate(ctx) {
  const projects = [];
  for (let i = 1; i <= 20; i++) {
    const name = '订单服务' + i;
    const workdir = path.join(ctx.dir, name);
    fs.mkdirSync(workdir);
    const project = await ctx.api('projects', { workdir, name, space_id:'personal' });
    projects.push(project.id);
  }
  for (let i = 1; i <= 1000; i++) {
    await ctx.api('topics', { project_id: projects[(i - 1) % projects.length], title: title(i) });
  }
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  assert.equal(board.tasks.length, 0);
  assert.equal(board.topics.length, 1000);
  for (const id of projects) assert.equal(board.topics.filter(t => t.project_id === id).length, 50);
}

async function gpuiRun(ctx) {
  const phases = [];
  const script = [
    'wait=800 wait=1800 expect=scoped:false,error:false probe=board',
    'key=cmd-k wait=450 text=' + first,
    'until=goto_active:Topic wait=1100 expect=goto_error:false probe=search',
    'key=enter until=scoped:true wait=2400 expect=goto:false,error:false probe=project',
  ];
  await native(ctx, script.join(' ').split(' '), (phase, pid) => {
    phases.push(phase);
    sample(ctx, phase, [[pid, 'GPUI']]);
  });
  assert.deepEqual(phases, ['board', 'search', 'project']);
}

async function electronRun(ctx) {
  await electron(ctx, async ({ app, page, open }) => {
    const take = async (phase, delay) => {
      await page.waitForTimeout(delay);
      const ids = await app.evaluate(({app}) => app.getAppMetrics().map(p => [p.pid, p.type]));
      sample(ctx, phase, ids.filter(([pid]) => pid !== ctx.corePid));
    };
    // Both lists virtualize. Offscreen cards have no DOM nodes.
    const count = n => page.waitForFunction(n =>
      Array.from(document.querySelectorAll('.stage-count > span')).some(el => el.textContent === String(n)), n);
    const cards = page.locator('.stage-cards [data-reading-id]');
    await open();
    await count(1000);
    await take('board', 2600);
    await page.keyboard.press('Meta+k');
    await page.locator('.goto-desktop-panel').waitFor();
    await page.keyboard.insertText(first);
    await page.locator('.goto-copy strong').filter({hasText:first}).first().waitFor();
    await take('search', 1100);
    await page.keyboard.press('Enter');
    await page.locator('.goto-desktop-panel').waitFor({state:'hidden'});
    await count(50);
    await cards.filter({hasText:first}).first().waitFor();
    await take('project', 2400);
  });
}

withCore(async ctx => {
  await populate(ctx);
  for (let trial = 1; trial <= Number(process.env.TRIALS || 3); trial++) {
    for (const client of trial % 2 ? ['GPUI', 'Electron'] : ['Electron', 'GPUI']) {
      const test = client === 'GPUI' ? gpuiRun : electronRun;
      await test({ ...ctx, client, trial, dir: fs.mkdtempSync(path.join(ctx.dir, 'board-')) });
    }
  }
}).catch(e => { console.error(e); process.exitCode = 1; });

