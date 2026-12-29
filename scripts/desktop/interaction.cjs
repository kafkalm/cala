// macOS window callback cadence. No screenshot, profiler, or memory probe in the timed loop.
// Both windows receive one edit or 86px scroll step per animation callback. The resulting
// intervals describe the respective UI event loops, not hardware-presented frames.
const {withCore}=require('./core.cjs');
const {electron}=require('./electron.cjs');
const {native}=require('./native.cjs');
const {longSession}=require('./performance.cjs');
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const turns=Number(process.env.TURNS||120);
const pause=Number(process.env.IDLE_MS||12000);
const trials=Number(process.env.TRIALS||3);
const results=[];
const phases={idle:60,up:90,down:90,typing:90};

function sampleCPU(pids,core){
  const output=execFileSync('/bin/ps',['-p',[...pids,core].join(','),'-o','pid=,time='],{encoding:'utf8'});
  const cpu=new Map();
  for(const line of output.trim().split('\n')){
    const [pid,stamp]=line.trim().split(/\s+/);
    const ms=stamp.split(':').reduce((base,piece)=>base*60+Number(piece),0)*1000;
    assert.ok(Number.isFinite(ms));
    cpu.set(+pid,ms);
  }
  assert.ok([core,...pids].every(id=>cpu.has(id)));
  return {at:performance.now(),client:pids.reduce((n,id)=>n+cpu.get(id),0),core:cpu.get(core)};
}
function delta(before,after){
  const elapsedMs=after.at-before.at;
  const clientMs=after.client-before.client,coreMs=after.core-before.core;
  return {elapsedMs,clientMs,coreMs,clientPct:100*clientMs/elapsedMs,corePct:100*coreMs/elapsedMs};
}
function print(t){
  const p95=list=>list.slice().sort((a,b)=>a-b)[Math.ceil(list.length*.95)-1];
  for(const [key,n] of Object.entries(phases))assert.equal(t.intervals[key].length,n);
  const active=Object.values(t.windows).every(w=>w.active&&w.visible);
  console.log(t.trial,t.client,active?'foreground':'focus changed','board ready (driver)',t.readyMs.toFixed(1),'ms. Idle CPU',t.cpu.clientPct.toFixed(2),
    '%. Callback p95 ms',...Object.values(t.intervals).map(v=>p95(v).toFixed(2)));
}
async function measureGPUI(c,t){
  let idle;
  const start=performance.now();
  const steps=[
    'pace=board,1 wait=1320 click=65,354 wait=380 click=1150,302 wait=690 wait=1320 anchor=end expect=draft:0,session:true',
    'probe=before wait='+(pause-1700)+' probe=after',
    'move=1180,436 pace=idle,60 pace=up,90 wait=370 probe=up pace=down,90 wait=620 anchor=end probe=down',
    'click=1367,773 wait=320 expect=draft:0 pace=typing,90 wait=410 expect=draft:90'
  ].join(' ').split(' ');
  const samples=await native(c,steps,(name,pid)=>{
    if(name==='before')idle=sampleCPU([pid],c.corePid);
    if(name==='after')t.cpu=delta(idle,sampleCPU([pid],c.corePid));
  },{},line=>{
    const [,name,data]=line.match(/^pace (\w+) (.+)$/);
    if(name==='board')t.readyMs=performance.now()-start;
    else{
      const {intervals,active,visible}=JSON.parse(data);
      t.intervals[name]=intervals;
      t.windows[name]={active,visible};
    }
  });
  t.anchors=Object.fromEntries(Object.entries(samples).map(([name,v])=>[name,v.anchor]));
  assert.ok(!samples.up.anchor[2]&&samples.down.anchor[2]);
  assert.notEqual(samples.up.anchor[0],samples.down.anchor[0]);
}
async function measureElectron(c,t){
  const start=performance.now();
  await electron(c,async({page,app,one})=>{
    // Use first navigation here. A reload to set the locale would bias launch observations.
    await one('.board-task-link').waitFor();
    await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
    t.readyMs=performance.now()-start;
    await page.waitForTimeout(1320);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await page.waitForTimeout(380);
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await page.getByText('核对退款记录 #'+turns,{exact:true}).last().waitFor();
    await page.waitForTimeout(2010);
    const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>p.pid));
    const startCPU=sampleCPU(ids,c.corePid);
    await page.waitForTimeout(pause);
    t.cpu=delta(startCPU,sampleCPU(ids,c.corePid));
    await page.mouse.move(1180,436);
    t.anchors={};
    for(const [mode,n] of Object.entries(phases)){
      if(mode==='typing'){
        await one('.session-compose textarea').focus();
        await page.waitForTimeout(320);
      }
      const trace=await page.evaluate(({mode,n})=>new Promise((resolve,reject)=>{
        const scroll=document.querySelector('.session-scroll');
        const edit=document.querySelector('.session-compose textarea');
        const values=[];
        let last,active=true,visible=true;
        function frame(){
          const now=performance.now();
          if(last)values.push(now-last);
          last=now;
          if(!document.hasFocus())active=false;
          if(document.visibilityState!=='visible')visible=false;
          if(values.length===n)return resolve({values,active,visible});
          if(mode==='typing'){
            if(edit!==document.activeElement||!document.execCommand('insertText',false,'核对第7行Cala'[values.length%9]))return reject(Error('Text input lost focus'));
          }else if(mode!=='idle')scroll.scrollBy(0,mode==='up'?-86:86);
          requestAnimationFrame(frame);
        }
        requestAnimationFrame(frame);
      }),{mode,n});
      t.intervals[mode]=trace.values;
      t.windows[mode]={active:trace.active,visible:trace.visible};
      if(mode==='up'||mode==='down'){
        await page.waitForTimeout(mode==='up'?370:620);
        t.anchors[mode]=await page.evaluate(()=>{
          const s=document.querySelector('.session-scroll');
          return {top:s.scrollTop,bottom:s.scrollHeight-s.scrollTop-s.clientHeight};
        });
        await page.waitForTimeout(1700);
      }
    }
    assert.ok(t.anchors.up.bottom>200&&Math.abs(t.anchors.down.bottom)<=1,JSON.stringify(t.anchors));
    assert.equal(await one('.session-compose textarea').inputValue(),'核对第7行Cala'.repeat(10));
  });
}
async function run(c){
  await longSession(c,turns);
  for(let trial=1;trial<=trials;trial++){
    for(const client of trial%2?['GPUI','Electron']:['Electron','GPUI']){
      const t={trial,client,intervals:{},windows:{}};
      const ctx={...c,dir:fs.mkdtempSync(path.join(c.dir,'pace-'))};
      if(client==='GPUI')await measureGPUI(ctx,t);
      else await measureElectron(ctx,t);
      print(t);
      results.push(t);
      fs.writeFileSync(path.join(c.out,'interaction.json'),JSON.stringify({turns,pause,results},null,2));
    }
  }
}
process.env.PROFILE=process.env.PROFILE||'release';
process.env.CALA_DESKTOP_BENCH='1';
module.exports={sampleCPU,delta};
if(require.main===module)withCore(run).catch(e=>{console.error(e);process.exitCode=1});

