// Alternate the allowed CAMetalLayer pool sizes on the same release binary.
// Keep all samples, including background windows. The report tests focus.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const assert = require('node:assert/strict');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {memory, longSession} = require('./performance.cjs');
const {baseline} = require('./baseline.cjs');
process.env.CALA_DESKTOP_BENCH = '1';
process.env.PROFILE = 'release';
const hash = () => crypto.createHash('sha256')
  .update(fs.readFileSync(path.resolve(__dirname, '../../target/release/examples/capture'))).digest('hex');

async function run(ctx) {
  const turns = 120;
  const result = {source:baseline(),capture:hash(),turns,rows:[]};
  await longSession(ctx, turns);
  for(let trial = 1; trial <= Number(process.env.TRIALS || 4); trial++) {
    for (const count of trial % 2 ? [3, 2] : [2, 3]) {
      const row = {trial, count, phases:{}, windows:{}, intervals:{}};
      const samples = await native(ctx, [
        'native=drawables:'+count,
        'pace=board,1 wait=1920 click=65,354 wait=450 click=1150,302 wait=680 wait=1510',
        'anchor=end expect=draft:0,session:true probe=session',
        'move=1180,436 pace=idle,60 pace=up,90 wait=370 probe=up',
        'pace=down,90 wait=620 anchor=end probe=down',
        'click=1367,773 wait=320 expect=draft:0 pace=typing,90 wait=410 expect=draft:90',
        'key=cmd-a key=backspace wait=480 expect=draft:0',
        'resize=1040,680 wait=640 resize=1440,868 wait=1120 anchor=end probe=restored',
      ].join(' ').split(' '), (phase, pid) => {
        row.phases[phase] = memory(pid, true);
      }, {}, line => {
        const [,key,raw] = line.match(/^pace (\w+) (.+)$/);
        const {active, visible, intervals} = JSON.parse(raw);
        row.windows[key] = {active,visible};
        if(key !== 'board') {
          assert.equal(intervals.length, key === 'idle' ? 60 : 90);
          row.intervals[key] = intervals;
        }
      });
      assert.ok(!samples.up.anchor[2] && samples.down.anchor[2] && samples.restored.anchor[2]);
      assert.notEqual(samples.up.anchor[0],samples.down.anchor[0]);
      assert.equal(Object.keys(row.intervals).length,4);
      row.anchors = Object.fromEntries(['session','up','down','restored'].map(k=>[k,samples[k].anchor]));
      const p95 = list=>list.slice().sort((a,b)=>a-b)[Math.ceil(list.length*.95)-1].toFixed(2);
      console.log('pool', trial, count, Object.values(row.windows).every(w=>w.active&&w.visible),
        ...['session','down','restored'].map(k=>(row.phases[k].current/1048576).toFixed(1)),
        ...Object.values(row.intervals).map(p95));
      result.rows.push(row);
      fs.writeFileSync(path.join(ctx.out,'drawables.json'),JSON.stringify(result,null,2));
    }
  }
  assert.equal(hash(), result.capture);
  assert.deepEqual(baseline(), result.source);
}
withCore(run).catch(e=>{console.error(e);process.exitCode=1});

