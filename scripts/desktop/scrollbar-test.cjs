// Compare two native scroll tracks in the same window and real Core task.
// Sample geometry separately from latency and memory measurements.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {electron} = require('./electron.cjs');
const {longSession} = require('./performance.cjs');
process.env.CALA_DESKTOP_BENCH = '1';
process.env.CALA_TEST_SCROLLBARS = 'Always';

async function chromium(c) {
  const frames = {};
  await electron(c, async ({page, open, one}) => {
    await open();
    await page.waitForTimeout(1450);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    const pane = one('.session-scroll');
    await pane.locator('.chat-message').last().waitFor();
    await page.waitForTimeout(1380);
    for (const [name,pos] of [['initial',0],['middle',463],['tail',-1],['earlier',145],['wheel',1]]) {
      if (pos > 1) {
        await page.mouse.move(1426,714);
        await page.mouse.down();
        await page.mouse.move(1426,pos,{steps:13});
        await page.mouse.up();
      } else if (pos) {
        await page.mouse.move(1190,422);
        await page.mouse.wheel(0,pos < 0 ? 4480 : -42);
      }
      await page.mouse.move(5,3);
      await page.waitForTimeout(name === 'earlier' ? 1390 : 690);
      frames[name] = await pane.evaluate(el => {
        const {y,height} = el.getBoundingClientRect();
        const rows = Array.from(el.querySelectorAll('.chat-message'));
        const visible = rows.filter(n => {
          const rect = n.getBoundingClientRect();
          return rect.bottom > y && rect.top < y + height;
        }).map(n => [
          Number(n.closest('[data-reading-event]').dataset.readingEvent),
          n.getBoundingClientRect().y,
        ]);
        return {scroll:[height,el.scrollTop,el.scrollHeight-height], rows:rows.length, visible};
      });
    }
  });
  return frames;
}

async function gpui(c) {
  return native({...c,env:{...c.env,CALA_TRACE_PAGES:'1'}}, [
    'wait=2100 click=65,354 wait=420 click=1150,302 wait=2000 anchor=end move=5,3 wait=620 spot=initial',
    'drag=1426,714,1426,463 wait=690 spot=middle',
    'scroll=-8,1190,422,560,14 wait=690 spot=tail',
    'drag=1426,714,1426,145 wait=1390 spot=earlier',
    'scroll=1,1190,422,42,4 wait=690 spot=wheel',
  ].join(' ').split(' '));
}

function check({e,g}) {
  const [height,,max] = e.initial.scroll;
  assert.equal(g.initial.scroll[0],height);
  assert.ok(max > height);
  assert.ok(Math.abs(g.initial.scroll[2]/max-1) <= 0.05, 'initial scroll extent');
  assert.ok(Math.abs(g.middle.scroll[1]-e.middle.scroll[1]) <= height/8, 'midpoint');
  assert.ok(e.middle.scroll[1] > max * 0.4 && e.middle.scroll[1] < max * 0.6);
  assert.ok(e.middle.visible.some(([src]) => g.middle.visible.some(([id,source]) => src===id || src===source)), 'same reading area');
  assert.equal(g.middle.anchor[2],false);
  assert.ok(g.tail.anchor[2] && g.tail.anchor[0]===g.initial.anchor[0]);
  assert.ok(Math.abs(e.tail.scroll[1]-e.tail.scroll[2]) <= 1);
  assert.ok(e.earlier.rows > e.initial.rows);
  const held = g.held[1];
  assert.ok(g.earlier.first < held.first && held.visible.length);
  for (const [event,,y] of held.visible) {
    const same = g.earlier.visible.filter(([row]) => row === event);
    assert.equal(same.length,1);
    assert.ok(Math.abs(same[0][2]-y) <= 1, 'anchor drift after release');
  }
  for (const client of [e,g]) {
    assert.ok(Math.abs(client.earlier.scroll[1]-client.wheel.scroll[1]-42) <= 1, 'wheel after release');
  }
}

withCore(async c => {
  const turns = 120;
  await longSession(c, turns);
  const runs = [];
  for (let trial=1;trial<=Number(process.env.TRIALS || 3);trial++) {
    const e = await chromium(c);
    const g = await gpui(c);
    runs.push({trial,e,g});
    fs.writeFileSync(path.join(c.out,'scrollbar.json'),JSON.stringify({turns,runs},null,2));
    check({e,g});
    console.log('Passed scroll track',trial,e.initial.scroll,g.initial.scroll);
  }
}).catch(e => {console.error(e);process.exitCode=1});

