const path = require('node:path');
const fs = require('node:fs');
const {spawn} = require('node:child_process');
const {createInterface}=require('node:readline');
const {once} = require('node:events');
const {withCore,scrollbarArgs} = require('./core.cjs');
// Only the capture process receives these lifecycle events. A locked host
// can otherwise skip the foreground polls exercised by the scenario.
function displaySteps(env) {
  return process.platform === 'darwin' && env.CALA_TEST_DISPLAY === 'active'
    ? ['wait=120','display=wake','display=unlock','expect=display_paused:false'] : [];
}
async function native({dir,env,out,root,captureBinary,timeout=120000},steps,onProbe,preferences={},onTrace){
  const file=path.join(env.CALA_DATA_DIR,'desktop.json');
  if(preferences)fs.writeFileSync(file,JSON.stringify({installed:!process.env.SETUP,theme:process.env.THEME||'light',locale:'zh-CN',...preferences}));
  if(process.platform==='darwin' && env.CALA_TEST_BACKGROUND!=='0' && !steps.includes('interactive=1')){
    env={...env,CALA_TEST_BACKGROUND:'1'};
    steps=steps.filter(step=>step!=='native=activate');
  }
  const args=steps.map(s=>s.includes('=')?s:path.join(out,'native-'+s+'.png'));
  args.unshift(...displaySteps(env));
  if(process.env.CALA_TEST_AX==='1'&&process.platform==='darwin')args.unshift('native=accessibility');
  args.unshift(...scrollbarArgs());
  const interactive=steps.includes('interactive=1');
  if(interactive)args[args.indexOf('interactive=1')]='interactive='+path.join(out,'native-');
  const child=spawn(captureBinary||path.join(root,'target',process.env.PROFILE||'debug','examples/capture'),args,{cwd:dir,env,stdio:[interactive?'inherit':'ignore','pipe','inherit'],timeout:interactive?300000:timeout});
  let failure,windowState;
  const samples={};
  const done=once(child,'close');
  try{
    for await(const line of createInterface({input:child.stdout})){
      if(onTrace&&line.startsWith('pace '))onTrace(line,child.pid);
      else console.log(line);
      if(line.startsWith('ASSERT FAILED'))failure=line;
      if(line.startsWith('held '))(samples.held??=[]).push(JSON.parse(line.slice(5)));
      if(line.startsWith('paging '))(samples.pages??=[]).push(JSON.parse(line.slice(7)));
      if(line.startsWith('active ')){
        windowState={active:line.includes('active true'),visible:line.includes('visible true')};
        (samples.focus||=[]).push(windowState.active&&windowState.visible);
      }
      if(onProbe&&line.startsWith('probe '))await onProbe(line.slice(6),child.pid,windowState);
      if(line.startsWith('AppKit underline '))(samples.underlines??=[]).push(line.split(' ').slice(2).map(Number));
      if(line.startsWith('AppKit composition at ')){
        const info=line.split('bounds ')[1].split(' ').map(Number);
        (samples.composition??=[]).push(info);
      }
      if(line.startsWith('sample ')){
        const [,name,json]=line.match(/^sample (\S+) (.*)$/);
        samples[name]=JSON.parse(json);
      }
    }
  }finally{
    if(child.exitCode===null&&child.signalCode===null&&!child.stdout.readableEnded)child.kill();
  }
  const [code,signal]=await done;
  if(failure)throw Error(failure);
  if(code!==0)throw Error('GPUI exit '+(signal||code));
  return samples;
}
module.exports={native,displaySteps};
if(require.main===module)withCore(opts=>native(opts,process.argv.slice(2))).catch(e=>{console.error(e);process.exitCode=1});
