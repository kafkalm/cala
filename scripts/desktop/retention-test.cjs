// Full traversal through a chat whose collapsed logs are larger than the
// visible text by several orders of magnitude. Use a separate trial from UI QA.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {native}=require('./native.cjs');
const {withCore}=require('./core.cjs');
const {longSession,memory}=require('./performance.cjs');
process.env.CALA_DESKTOP_BENCH='1';
process.env.PROFILE=process.env.PROFILE||'release';
const unique=!!process.env.CALA_TEST_UNIQUE_LOGS;
const turns=Number(process.env.TURNS||160);
withCore(async c=>{
  await longSession(c,turns,'核算历史 #');
  const batches=Math.ceil(turns/30)+1;
  if (process.env.CLIENT==='electron') return compareElectron(c,batches);
  const steps=('wait=650 wait=1550 probe=board click=65,354 wait=410 click=1150,302 wait=680 wait=800 expect=session:true probe=start').split(' ');
  for(const direction of ['up','down']){
    for(let i=1;i<=batches;i++){
      steps.push('scroll='+(direction==='up'?72:-72),'wait=360');
      if(i%2===0||i===batches)steps.push('probe='+direction+i);
    }
  }
  steps.push('click=999,87','wait=740','wait=2400','expect=session:false','probe=closed');
  const records={};
  const samples=await native({...c,timeout:300000},steps,async(name,pid)=>{
    const client=memory(pid),core=memory(c.corePid);
    console.log(name,'client',Math.round(client.current/1048576),'Core',Math.round(core.current/1048576),'MiB');
    records[name]={client,core};
    if(process.env.BREAKDOWN){
      const output=require("node:child_process").execFileSync('/usr/bin/footprint',['-f','bytes',String(pid)],{encoding:'utf8'});
      fs.writeFileSync(path.join(c.out,'footprint-'+name+'.txt'),output);
    }
  });
  for(const [key,sample] of Object.entries(samples))Object.assign(records[key],sample);
  const file=path.join(c.out,'retention.json');
  const result={profile:process.env.PROFILE,turns,linesPerTurn:6000,unique,records};
  fs.writeFileSync(file,JSON.stringify(result,null,2));
  const start=records.start,top=records['up'+batches],bottom=records['down'+batches];
  assert.equal(top.older,false,'did not reach first page');
  if (unique&&turns>=100){
    assert.equal(top.later,true);
    assert.equal(bottom.older,true);
    assert(Math.max(...Object.values(samples).map(row=>row.loaded))<17*1048576);
  }
  assert.equal(bottom.last,start.last);
  assert.deepEqual(bottom.anchor.slice(0,2),start.anchor.slice(0,2));
  assert.equal(bottom.later,false);
  assert.equal(records.closed.anchor,null);
  console.log('Verified complete round trip',turns);
}).catch(e=>{ console.error(e);process.exitCode=1 });


// Match distances and endpoints. CDP wheel dispatch and native window
// dispatch are different clocks, so these runs compare memory, not FPS.
async function compareElectron(c,batches){
  const {electron}=require('./electron.cjs');
  const records={};
  await electron(c,async({app,page,one,open})=>{
    async function take(name){
      const processes=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
      const rows=processes.filter(([pid])=>pid!==c.corePid).map(([pid,type])=>({type,...memory(pid)}));
      const core=memory(c.corePid);
      const client={current:rows.reduce((tot,p)=>tot+p.current,0),rows};
      const view=await page.evaluate(()=>{
        const s=document.querySelector(".session-scroll");
        if(!s)return null;
        const indices=[...s.innerText.matchAll(/核算历史 #(\d+)/g)].map(m=>Number(m[1]));
        return {top:s.scrollTop,bottom:s.scrollHeight-s.scrollTop-s.clientHeight,first:indices[0],last:indices.at(-1)};
      });
      records[name]={client,core,view};
      console.log(name,'client',Math.round(client.current/1048576),'Core',Math.round(core.current/1048576),'MiB',JSON.stringify(view));
      fs.writeFileSync(path.join(c.out,'retention-electron.json'),JSON.stringify({turns,linesPerTurn:6000,unique,records},null,2));
      await page.waitForTimeout(1400);
    }
    await open();
    await page.waitForTimeout(2200);
    await take('board');
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await page.waitForTimeout(410);
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-scroll').waitFor();
    await page.getByText('核算历史 #'+turns,{exact:true}).last().waitFor();
    await page.waitForTimeout(1480);
    await take('start');
    await page.mouse.move(1180,436);
    for(const direction of ['up','down']){
      for(let i=1;i<=batches;i++){
        for(let k=0;k<72;k++){
          await page.mouse.wheel(0,direction==='up'?-86:86);
          await page.waitForTimeout(18);
        }
        await page.waitForTimeout(360);
        if(i%2===0||i===batches)await take(direction+i);
      }
    }
    await one('.session-back').click();
    await page.waitForTimeout(3140);
    await take('closed');
  });
  assert.equal(records['up'+batches].view.first,1);
  assert.equal(records['down'+batches].view.last,turns);
  assert(Math.abs(records['down'+batches].view.bottom)<=1);
  assert.equal(records.closed.view,null);
  console.log('Verified Electron round trip',turns);
}
