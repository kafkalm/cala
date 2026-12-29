// Stress the start of each loaded page. No time or memory numbers from
// this run are reused in other tests, since it forces an additional layout.
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {longSession} = require('./performance.cjs');
process.env.CALA_DESKTOP_BENCH = '1';
process.env.CALA_TEST_UNIQUE_LOGS = '1';

withCore(async c => {
  const turns = 120;
  await longSession(c, turns, '核算历史 #');
  const runs = [];
  for (let trial = 1; trial <= Number(process.env.TRIALS || 3); trial++) {
    const {pages, head, start} = await native({...c, env: {...c.env, CALA_TRACE_PAGES:'1'}}, [
      'wait=2100 click=65,354 wait=380 click=1150,302 wait=1500 anchor=end probe=start',
      'scroll=72,1180,436,2700,380 wait=420 probe=head expect=older:false',
    ].join(' ').split(' '));
    assert.equal(head.first, 1);
    assert.equal(pages[0].before[0][0], start.first);
    let previous = start.first, max = 0, matched = 0;
    for (const {before:[from, visible], after:[to, next]} of pages) {
      assert.equal(from[0], previous, 'unobserved page transition');
      assert.ok(to[0] < previous);
      previous = to[0];
      for (const [event,,y] of visible) {
        // Replaying a completed answer can recover its original source ID.
        // Its completion event ID remains stable.
        const same = next.filter(row => row[0] === event);
        assert.equal(same.length, 1, 'lost or duplicated event '+event);
        max = Math.max(max, Math.abs(y - same[0][2]));
        matched++;
      }
    }
    assert.equal(previous, 1);
    assert.ok(matched >= pages.length);
    runs.push({trial, pages, matched, max});
    fs.writeFileSync(path.join(c.out,'paging.json'),JSON.stringify({turns,runs},null,2));
    console.log('paging trial',trial,'transitions',pages.length,'matched',matched,'max drift',max);
    assert.ok(max <= 2, 'visible content moved during page prepend');
  }
}).catch(e=>{console.error(e);process.exitCode=1});

