// Check how much of the board footprint survives removal of both UI drivers.
// The HTTP observer uses the same private Core and does not synthesize replies.
const {withCore, scrollbarArgs} = require('./core.cjs');
const {proxyFor} = require('./stream.cjs');
const {longSession, sample} = require('./performance.cjs');
const {electron} = require('./electron.cjs');
const assert = require('node:assert/strict');
const {execFileSync, spawn} = require('node:child_process');
const {once} = require('node:events');
const {setTimeout: wait} = require('node:timers/promises');
const {createHash} = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const modes = ['package', 'stock', 'capture', 'scaled', 'playwright', 'reload'];
const holdMs = 4600;
const trials = Number(process.env.TRIALS || 3);

function tree(root, client) {
  const pids = new Map([[root, client]]);
  const rows = execFileSync('/bin/ps', ['-axo', 'pid=,ppid='], {encoding:'utf8'})
    .trim().split('\n').map(row => row.trim().split(/\s+/).map(Number));
  let size;
  do {
    size = pids.size;
    for (const [pid, parent] of rows) {
      if (pids.has(parent)) pids.set(pid, 'helper');
    }
  } while (pids.size !== size);
  return [...pids];
}

async function run(c, trial, mode, files, observe) {
  const client = ['package','capture'].includes(mode) ? 'GPUI' : 'Electron';
  const dir = fs.mkdtempSync(path.join(c.dir, 'run-'));
  const {server} = proxyFor(c);
  let snapshot = 0, responses = 0;
  server.on('request', (req, res) => {
    const url = new URL(req.url, c.env.CALA_URL);
    if (url.pathname.endsWith('/snapshot') && url.searchParams.get('cards') === 'true') {
      res.on('finish', () => {
        if (res.statusCode === 200) {
          if (!snapshot) snapshot = performance.now();
          responses++;
        }
      });
    }
  });
  server.listen(0,'127.0.0.1');
  await once(server, 'listening');
  const env = {...c.env, CALA_URL:'http://127.0.0.1:'+server.address().port};
  const ctx = {...c, client, dir, env, trial};
  const read = (pid, phase) => {
    const list = tree(pid,client);
    assert(!list.some(([id]) => id === c.corePid));
    if (client === 'Electron') assert(list.length >= 3);
    const elapsed = Math.round(performance.now()-snapshot);
    const result = sample(ctx, mode+'-'+phase, list);
    return {...result, elapsed};
  };
  const board = async pid => {
    await c.until(async () => snapshot > 0);
    await wait(holdMs);
    return read(pid, 'board');
  };
  try {
    if (mode === 'playwright' || mode === 'reload') {
      const rows = [];
      await electron(ctx, async ({app, page, one, open}) => {
        if (mode === 'reload') await open();
        else await one('.board-new-topic').waitFor();
        assert.equal(await page.evaluate(() => devicePixelRatio), 2);
        const pid = app.process().pid;
        rows.push(await board(pid));
        await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
        await wait(400);
        await one('[data-stage=SHIPPED] .board-task-link').click();
        await page.getByText('核对退款记录 #120', {exact:true}).last().waitFor();
        await wait(holdMs);
        rows.push(read(pid, 'session'));
      });
      return rows;
    }
    const args = scrollbarArgs();
    let bin = files[mode];
    if (client === 'Electron') {
      bin = files.electron;
      const profile = path.join(dir,'electron');
      fs.mkdirSync(profile);
      fs.writeFileSync(path.join(profile, 'setup-complete-v1'),'');
      args.unshift(path.join(c.root, 'desktop'));
      args.push('--user-data-dir='+profile);
      if (mode === 'scaled') args.push('--force-device-scale-factor=2');
    } else {
      fs.writeFileSync(path.join(env.CALA_DATA_DIR, 'desktop.json'),
        JSON.stringify({installed:true,theme:'light',locale:'zh-CN'}));
      if (mode === 'capture') args.push('wait=24000');
    }
    const proc = spawn(bin,args,{env,cwd:dir,stdio:'ignore',timeout:observe?1200000:30000});
    const done = once(proc,'close');
    try {
      if (observe) {
        await c.until(async () => snapshot > 0);
        await wait(holdMs);
        return await observe(() => {
          assert.equal(proc.exitCode,null);
          return {pids:tree(proc.pid,client).map(([pid])=>pid),responses};
        });
      }
      return [await board(proc.pid)];
    } finally {
      if (proc.exitCode === null && proc.signalCode === null) proc.kill();
      await done;
    }
  } finally {
    server.close();
    server.closeAllConnections();
  }
}

function binaries(c) {
  return {
    package: process.env.CALA_TEST_DESKTOP_BIN || path.join(c.root, '.cala/delivery/Cala GPUI.app/Contents/MacOS/cala-desktop'),
    capture: path.join(c.root,'target/release/examples/capture'),
    'cala-core': path.join(c.root,'target/release/cala-core'),
    electron: require('../../desktop/node_modules/electron'),
    index: path.join(c.root,'desktop/dist/index.html')
  };
}

function hashes(files) {
  return Object.fromEntries(Object.entries(files).map(([k,v]) =>
    [k, createHash('sha256').update(fs.readFileSync(v)).digest('hex')]));
}

// agents-memory.py owns this Core and samples the two process trees together.
// stdout is a private pipe. Only the counts and byte totals enter the report.
async function serveBoard(mode) {
  const {createInterface}=require('node:readline');
  const {until}=require('../readme/workspace.cjs');
  assert(['package','stock'].includes(mode));
  const c={root:path.resolve(__dirname,'../..'),dir:process.cwd(),env:process.env,until};
  const files=binaries(c);
  const sha256=hashes(files);
  await run(c,1,mode,files,async snapshot=>{
    console.log(JSON.stringify({sha256,...snapshot()}));
    for await (const line of createInterface({input:process.stdin})) {
      assert.equal(line,'read');
      console.log(JSON.stringify(snapshot()));
    }
  });
  assert.deepEqual(hashes(files),sha256);
}

async function check(c) {
  const files=binaries(c);
  const result = {sha256:hashes(files), holdMs, trials, rows:[]};
  await longSession(c,120);
  for (let trial=1; trial<=trials; trial++) {
    for (const mode of (trial % 2 ? modes : [...modes].reverse())) {
      result.rows.push(...await run(c,trial,mode,files));
    }
  }
  assert.deepEqual(hashes(files),result.sha256);
  fs.writeFileSync(path.join(c.out,'runtime.json'), JSON.stringify(result,null,2)+'\n');
}

if (process.argv[2]==='--observe') {
  serveBoard(process.argv[3]).catch(error=>{console.error(error);process.exitCode=1});
} else {
  process.env.PROFILE='release';
  process.env.CALA_DESKTOP_BENCH='1';
  withCore(check).catch(error=>{console.error(error);process.exitCode=1});
}
