// macOS end-to-end measurement. All activity stays within the private Core created by core.cjs.
const assert=require('node:assert/strict');
const {withCore,scrollbarArgs} = require('./core.cjs');
const {electron} = require('./electron.cjs');
const {displaySteps} = require('./native.cjs');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {once}=require('node:events');
const {setTimeout:wait}=require('node:timers/promises');
const {createInterface}=require('node:readline');
const output=[];
// Optional fifth sample. Order out only the test window, after all interactive
// measurements. Keep the chat loaded and let both renderers idle for five seconds.
const hidden=process.env.CALA_TEST_HIDDEN==='1';
// Group only aggregate category totals. Never keep VM mappings or file names.
function categories(output){
  const totals={graphics:0,surface:0,malloc:0};
  for(const line of output.split('\n')){
    const match=line.match(/^\s*(\d+) B\s+\d+ B\s+\d+ B\s+\d+\s+(.+?)\s*$/);
    if(!match)continue;
    const [,bytes,kind]=match;
    if(kind==='TOTAL')totals.dirty=Number(bytes);
    else if(kind==='IOSurface')totals.surface+=Number(bytes);
    else if(kind.endsWith('(graphics)'))totals.graphics+=Number(bytes);
    else if(kind.startsWith('Malloc '))totals.malloc+=Number(bytes);
  }
  assert.ok(totals.dirty>0,'Missing footprint category totals');
  return totals;
}
function memory(pid,details=false){
  const p=String(pid);
  const sample=execFileSync('/usr/bin/footprint',['-f','bytes',...(details?[]:['--noCategories']),p],{encoding:'utf8',timeout:4500});
  const measure=key=>Number(sample.match(new RegExp('\\b'+key+':\\s*([0-9]+) B'))?.[1]);
  const rss=Number(execFileSync('/bin/ps',['-o','rss=','-p',p],{encoding:'utf8'}))*1024;
  const result={rss,current:measure('phys_footprint'),peak:measure('phys_footprint_peak')};
  if(!Number.isFinite(rss+result.current+result.peak))throw Error('Unavailable footprint for PID '+p);
  if(details)result.categories=categories(sample);
  return result;
}
function sample(ctx,phase,processes,window){
  const rows=processes.map(([pid,type])=>({type,...memory(pid,window!==undefined)}));
  const sum=k=>rows.reduce((a,v)=>a+v[k],0);
  const result={trial:ctx.trial,client:ctx.client,phase,window,rows,current:sum('current'),rss:sum('rss'),core:memory(ctx.corePid).current};
  console.log(ctx.trial,ctx.client,phase,(result.current/1048576).toFixed(1),'MiB',rows.length,'processes');
  output.push(result);
  fs.writeFileSync(path.join(ctx.out,'performance.json'),JSON.stringify(output,null,2));
  return result;
}
async function nativeRun(ctx){
  const env={...ctx.env};
  fs.writeFileSync(path.join(env.CALA_DATA_DIR,'desktop.json'),JSON.stringify({installed:true,theme:'light',locale:'zh-CN'}));
  const steps=[...displaySteps(env),'wait=650','wait=1450','probe=board','click=68,350','wait=400','click=1152,300','wait=420','wait=1680','anchor=end','probe=session',
    'scroll=75','wait=350','scroll=-75','wait=500','anchor=end','probe=scroll','click=995,86','wait=900','wait=2100','anchor=closed','probe=closed'];
  // Match Electron's 1100 ms open + 650 ms after the pointer leaves.
  // Drive layout during the wait even if the host display link is paused.
  if(ctx.trial===1 || hidden)steps.push('click=1152,300','wait=420','wait=680','move=5,3',
    'wait=325','wait=325','anchor=end');
  if(ctx.trial===1)steps.push(path.join(ctx.out,'native-long.png'));
  if(hidden)steps.push('native=hide','idle=5000','probe=hidden');
  const app=spawn(path.join(ctx.root,'target/release/examples/capture'),[...scrollbarArgs(),...steps.flatMap(s=>s.startsWith('probe=')?['window=state',s]:[s])],{cwd:ctx.dir,env,stdio:['ignore','pipe','inherit'],timeout:65000});
  const done=once(app,'close');
  const probes=[];const times=[];
  let window;
  try{
    for await(const line of createInterface({input:app.stdout})){
      if(line.startsWith('active '))window={active:line.includes('active true'),visible:line.includes('visible true')};
      if(line.startsWith('probe ')){
        assert.ok(window);
        probes.push(sample(ctx,line.slice(6),[[app.pid,'GPUI']],window));
        window=undefined;
      }
      if(line.startsWith('draw '))times.push(...JSON.parse(line.slice(5)));
    }
    const [code]=await done;
    if(code!==0||probes.length!==(hidden?5:4)||times.length!==150)throw Error('Incomplete GPUI measurement');
    probes[2].dispatchDrawUs=times;
  }finally{if(app.exitCode===null&&app.signalCode===null){app.kill();await done}}
}
async function sampleElectron(ctx,app,page,phase){
  const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
  const window=await page.evaluate(()=>({active:document.hasFocus(),visible:document.visibilityState==='visible'}));
  return sample(ctx,phase,ids.filter(([p])=>p!==ctx.corePid),window);
}
async function electronRun(ctx){
  await electron(ctx,async({app,page,open,one,shot})=>{
    const take=phase=>sampleElectron(ctx,app,page,phase);
    await open();
    await page.waitForTimeout(2100);
    const board=await take('board');
    board.gpu=await app.evaluate(({app})=>app.getGPUFeatureStatus());
    await page.waitForTimeout(1450);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await page.waitForTimeout(400);
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-scroll').waitFor();
    await page.waitForTimeout(2100);
    await page.getByText('核对退款记录 #'+Number(process.env.TURNS||120),{exact:true}).last().waitFor();
    await take('session');
    await page.waitForTimeout(1450);
    await page.mouse.move(1180,436);
    await page.evaluate(()=>{window.intervals=[];window.measuring=true;let last;function frame(t){if(last)window.intervals.push(t-last);last=t;if(window.measuring)requestAnimationFrame(frame)}requestAnimationFrame(frame)});
    for(let d of [-86,86]){
      for(let i=0;i<75;i++){await page.mouse.wheel(0,d);await page.waitForTimeout(18)}
      await page.waitForTimeout(d<0?350:500);
    }
    const trace=await page.evaluate(()=>{window.measuring=false;return window.intervals});
    const scroll=await take('scroll');scroll.rafMs=trace;
    await page.waitForTimeout(1450);
    await one('.session-back').click();
    await page.waitForTimeout(3000);
    await take('closed');
    if(ctx.trial===1 || hidden){
      await one('[data-stage=SHIPPED] .board-task-link').click();
      await one('.session-scroll').waitFor();
      await page.waitForTimeout(1100);
      if(ctx.trial===1)await shot('long');
      else await page.waitForTimeout(650);
    }
    if(hidden){
      await app.evaluate(({BrowserWindow})=>BrowserWindow.getAllWindows()[0].hide());
      await wait(5000);
      await take('hidden');
    }
  });
}
async function longSession(ctx,turns,prefix='核对退款记录 #',first=1){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const t=board.tasks.find(s=>s.title==='核对退款金额');
  if(!t)throw Error('Missing checkout session');

  for(let i=first;i<=turns;i++){
    await ctx.api('tasks/'+t.id+'/reply',{prompt:prefix+i,expected_idle:true});
    for(let poll=0;poll<=500;poll++){
      const task=await ctx.api('tasks/'+t.id);
      if(task.status==='completed')break;
      if(task.status==='failed'||poll===500)throw Error('Failed turn '+i+' '+task.status);
      await wait(20);
    }
    if(i%20===0)console.log(i,'replies recorded');
  }
  // A post-turn review may still place the finished session in Working.
  await ctx.until(async()=>{
    const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
    return board.topics.some(topic=>topic.id===t.topic_id&&topic.status==='done')
  });
  const events=await ctx.api('events?task_id='+t.id+'&tail=true');
  console.log('Controlled conversation cursor',events.next_cursor);
  return t;
}
async function run(ctx){
  await longSession(ctx,Number(process.env.TURNS||120));
  for(let i=1;i<=Number(process.env.TRIALS||3);i++){
    ctx.trial=i;
    for(const kind of i%2?['GPUI','Electron']:['Electron','GPUI']){
      ctx.client=kind;
      if(kind==='GPUI')await nativeRun(ctx);
      else await electronRun({...ctx,dir:fs.mkdtempSync(path.join(ctx.dir,'repeat-'))});
    }
  }
  fs.writeFileSync(path.join(ctx.out,'performance.json'),JSON.stringify(output,null,2));
}
// No screenshots in this interval. Both apps mark the same phases while
// a separate sampler observes the entire client tree and the private Core.
async function footprintSeries(c, client, run) {
  const markers = {};
  let probe, done, raw = '';
  function stamp(name, pid) {
    markers[name] = Date.now();
    if (name === 'board') {
      probe = spawn('python3', [
        path.join(__dirname,'webkit-processes.py'), String(pid), '--series', client, String(c.corePid),
      ], {stdio:['pipe','pipe','inherit']});
      done = once(probe, 'close');
      probe.stdout.on('data', chunk => { raw += chunk; });
    }
    if (name === 'end') probe.stdin.end();
  }
  try {
    await run(stamp);
  } finally {
    if (probe) {
      if (!probe.stdin.writableEnded) probe.stdin.end();
      const [code] = await done;
      assert.equal(code,0,'Footprint sampler failed');
    }
  }
  const { epoch, samples } = JSON.parse(raw);
  for (const key in markers) markers[key] -= epoch;
  assert(samples.length >= 3 && samples.every(s => s.current > 0 && s.core > 0));
  assert(samples.every(s => client === 'GPUI' ? s.processes === 1 : s.processes >= 3));
  assert(samples.at(-1).ms >= markers.end - 1700);
  return {markers, samples};
}

module.exports={longSession,memory,sample,sampleElectron,footprintSeries};
if(require.main===module){
process.env.PROFILE='release';
process.env.CALA_DESKTOP_BENCH='1';
withCore(run).catch(e=>{console.error(e);process.exitCode=1});

}
