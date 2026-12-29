// Launch just the packaged binary against a private Core, then stop only that instance.
const {withCore} = require('./core.cjs');
const fs = require('node:fs');
const path = require('node:path');
const {spawn,execFileSync} = require('node:child_process');
const {once} = require('node:events');
const {setTimeout:wait} = require('node:timers/promises');
process.env.PROFILE='release';
withCore(async({root,dir,env,out})=>{
  fs.writeFileSync(path.join(env.CALA_DATA_DIR,'desktop.json'),JSON.stringify({installed:true,theme:'light',locale:'zh-CN'}));
  const bin=process.env.CALA_TEST_DESKTOP_BIN||path.join(root,'.cala/delivery/Cala GPUI.app/Contents/MacOS/cala-desktop');
  const data=[];
  for(let i=0;i<3;i++){
    const proc=spawn(bin,[],{env,cwd:dir,stdio:['ignore','ignore','inherit'],timeout:15000});
    const done=once(proc,'close');
    try{
      await wait(3200);
      if(proc.exitCode!==null||proc.signalCode!==null)throw Error('Exited during startup');
      const line=execFileSync('/usr/bin/footprint',['-f','bytes','--noCategories',String(proc.pid)],{encoding:'utf8'});
      const bytes=Number(line.match(/phys_footprint:\s*(\d+) B/)[1]);
      data.push(bytes);
      console.log('Package is running, footprint',bytes,'B');
    }finally{
      if(proc.exitCode===null&&proc.signalCode===null)proc.kill();
      await done;
    }
  }
  fs.writeFileSync(path.join(out,'package-smoke.json'),JSON.stringify(data)+'\n');
}).catch(e=>{console.error(e);process.exitCode=1});

