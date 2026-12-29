// Sample the client process tree independently of the input probe and Core.
const {execFileSync}=require('node:child_process');
const {readFileSync}=require('node:fs');
const {setTimeout:delay}=require('node:timers/promises');
const assert=require('node:assert/strict');
const tickMs=1000/Number(execFileSync('getconf',['CLK_TCK']));
function sample(root,core){
  const list=execFileSync('ps',['-e','-o','pid=,ppid='],{encoding:'utf8'})
    .trim().split('\n').map(line=>line.trim().split(/\s+/).map(Number));
  const pids=new Set([root]);
  for(const id of pids)for(const [child,parent] of list)if(parent===id&&child!==core)pids.add(child);
  const ticks=pid=>{
    const fields=readFileSync('/proc/'+pid+'/stat','utf8').split(') ').at(-1).split(' ');
    return Number(fields[11])+Number(fields[12]);
  };
  const pss=pid=>{
    try {
      return Number(readFileSync('/proc/'+pid+'/smaps_rollup','utf8').match(/^Pss:\s+(\d+)/m)[1]);
    }catch{return null}
  };
  const processes=Array.from(pids);
  let memory=processes.map(pss);
  // In a disposable VM Chromium's sandbox may restrict smaps_rollup even for
  // the parent process. Record nothing for a partial process tree. An
  // explicit VM-only opt-in reads just the PSS totals for those child PIDs.
  if(memory.includes(null)&&process.env.CALA_X11_VM_PSS==='1'){
    const files=processes.map(pid=>'/proc/'+pid+'/smaps_rollup');
    const output=execFileSync('sudo',['-n','awk','$1=="Pss:" {print $2}',...files],{encoding:'utf8'});
    memory=output.trim().split(/\s+/).map(Number);
    assert.equal(memory.length,files.length);
    assert(memory.every(Number.isFinite));
  }
  const corePssKiB=pss(core);
  const ticksByPid=processes.map(pid=>[pid,ticks(pid)]);
  return {ticksByPid,coreTicks:ticks(core),corePssKiB,clientPssKiB:memory.includes(null)?null:memory.reduce((a,b)=>a+b,0)};
}
async function measure({win,menu,pid,core},action){
  assert(['idle','scroll','type','rise','fall'].includes(action));
  const before=sample(pid,core), start=performance.now();
  const samples=[];
  let trace;
  if(action==='idle')await delay(15000);
  else {
    const bin=process.env.CALA_X11_PROBE||'/tmp/cala-x11-probe';
    const run=JSON.parse(execFileSync(bin,[win,String(menu),action],{encoding:'utf8',timeout:65000}));
    if(action==='rise'||action==='fall'){
      trace=run;
      const {inputs,changes}=trace;
      assert.equal(inputs.length,120);
      assert(changes.length>1 && changes.at(-1)>inputs.at(-1)-200, 'No visible sustained scroll');
      for(let i=1;i<changes.length;i++)samples.push(changes[i]-changes[i-1]);
    }else{
      samples.push(...run);
      assert.equal(samples.length,action==='scroll'?30:54);
    }
  }
  const elapsedMs=performance.now()-start;
  const after=sample(pid,core);
  const end=new Map(after.ticksByPid);
  const stable=before.ticksByPid.length===end.size&&before.ticksByPid.every(([id])=>end.has(id));
  const clientMs=stable?before.ticksByPid.reduce((sum,[pid,ticks])=>sum+tickMs*(end.get(pid)-ticks),0):null;
  const coreMs=(after.coreTicks-before.coreTicks)*tickMs;
  const ordered=samples.slice().sort((a,b)=>a-b);
  const p=fraction=>ordered[Math.ceil(ordered.length*fraction)-1]??null;
  return {elapsedMs,clientMs,coreMs,stable,before,after,trace,samples,p50:p(.50),p95:p(.95),max:p(1)};
}
module.exports={measure};

