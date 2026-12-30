// Eight ordinary file references in one assistant message in a disposable checkout.
// Keep screenshot buffers out of both clients while sampling.
const {withCore}=require('./core.cjs');
const {prepareStory}=require('./story-test.cjs');
const {native}=require('./native.cjs');
const {electron}=require('./electron.cjs');
const {memory}=require('./performance.cjs');
const path=require('node:path');
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const records=[];
const expand=process.env.EXPAND_PHOTOS==='1';
const repeats=Array.from({length:1+Number(process.env.REPEAT||0)},(_,i)=>i?String(i):'');

function take(c,client,phase,ids){
  if(process.env.BREAKDOWN&&client==='GPUI'){
    const data=execFileSync('/usr/bin/footprint',['-f','bytes',String(ids[0][0])],{encoding:'utf8'});
    fs.writeFileSync(path.join(c.out,'photo-'+process.env.BREAKDOWN+'-'+phase+'.txt'),data);
  }
  const rows=ids.filter(([pid])=>pid!==c.corePid).map(([pid,type])=>({type,...memory(pid)}));
  const current=rows.reduce((s,row)=>s+row.current,0);
  const rec={client,phase,trial:c.trial,current,rows,core:memory(c.corePid).current};
  if(client==='GPUI'){
    const {sampleCPU}=require('./interaction.cjs');
    rec.clientCPUms=sampleCPU(ids.map(([id])=>id),c.corePid).client;
  }
  console.log(client,phase,(current/1048576).toFixed(1),'MiB',rows.length);
  records.push(rec);
  fs.writeFileSync(path.join(c.out,'photo-memory-'+(process.env.TAG||process.env.PROFILE||'debug')+'.json'),JSON.stringify(records,null,2));
}
async function gpui(c){
  const samples=await native({...c,captureBinary:process.env.CAPTURE_BINARY,timeout:120000+30000*(repeats.length-1)},[
    'wait=600','wait=2000','click=65,354','wait=520','probe=board',
    ...repeats.flatMap(i=>[
    'click=1150,302','wait=1250','wait=890','wait=950','wait=1240','probe=inline'+i,
    'click=1132,572','wait=490','expect=lightbox:true','key==','key==','key==','key==','wait=1350','expect=zoom:200,photo_width:3000','probe=detail'+i,
    'key=escape','wait=2000','expect=lightbox:false','probe=returned'+i,
    ...(expand?['click=1403,87','wait=2100','probe=expanded'+i,'click=1403,87','wait=2100','probe=collapsed'+i]:[]),
    'click=999,86','wait=2010','expect=session:false','probe=closed'+i,
    ]),
  ],(name,pid)=>take(c,'GPUI',name,[[pid,'GPUI']]));
  if(expand) for (const i of repeats) {
    const left=phase=>samples[phase+i].sessionLeft;
    if (!(left('expanded')<left('returned') && left('collapsed')===left('returned')))
      throw new Error('Session expansion did not round-trip');
  }
}
async function chromium(c){
  await electron(c,async({app,page,open,one})=>{
    const pause=ms=>page.waitForTimeout(ms);
    const sample=async name=>{
      const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
      take(c,'Electron',name,ids);
      await pause(1650);
    };
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await pause(520);await sample('board');
    for(const i of repeats){
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await pause(4330);
    await page.waitForFunction(()=>{
      const imgs=[...document.querySelectorAll('.markdown-image img')];
      return imgs.length===8&&imgs.every(img=>img.complete&&img.naturalWidth===3000);
    });
    await sample('inline'+i);
    await page.locator('.markdown-image').last().click();
    await page.waitForFunction(()=>document.querySelector('.session-picture .picture-viewport img')?.naturalWidth===3000);
    await pause(490);
    const buttons=page.locator('.session-picture header button');
    for(let i=0;i<4;i++)await buttons.nth(2).click();
    if(await buttons.nth(1).innerText()!=='200%')throw Error('Expected 200% zoom');
    await pause(1350);await sample('detail'+i);
    await page.keyboard.press('Escape');await pause(2000);
    await one('.session-picture').waitFor({state:'detached'});
    await sample('returned'+i);
    if(expand) for (const [phase,width] of [['expanded',660],['collapsed',399]]) {
      await one('.session-expand').click();
      await pause(2100);
      const actual=await page.locator('.markdown-image img').last().evaluate(el=>el.clientWidth);
      if(actual!==width)throw new Error('Expected '+width+'px image, got '+actual);
      await sample(phase+i);
    }
    await one('.session-back').click();await pause(2010);
    await one('.markdown-image').waitFor({state:'detached'});await sample('closed'+i);
    }
  });
}
(async()=>{
  for(let trial=1;trial<=Number(process.env.TRIALS||1);trial++){
    await withCore(async c=>{
      c.trial=trial;
      await prepareStory(c,'核对 8 张大图');
      for(const client of trial%2?[gpui,chromium]:[chromium,gpui]){
        if(process.argv.length>2&&!process.argv.includes(client.name))continue;
        await client(c);
      }
    });
  }
})().catch(e=>{console.error(e);process.exitCode=1});
