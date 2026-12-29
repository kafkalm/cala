// Private Core, new profiles. Text ring and real Kitty direct transfers.
// No screenshots or DOM extraction between native memory samples.
const {withCore}=require('./core.cjs');
const {electron}=require('./electron.cjs');
const {native}=require('./native.cjs');
const {memory}=require('./performance.cjs');
const fs=require('node:fs');
const path=require('node:path');
const {deflateSync}=require('node:zlib');
const {execFileSync}=require('node:child_process');
const assert=require('node:assert/strict');
const records=[];
const size=Number(process.env.RASTER||1024);
function prepare(c){
  const write=(name,data)=>{
    const filename=path.join(c.dir,name+'.dat');
    fs.writeFileSync(filename,data);
    return 'cat "'+filename+'"';
  };
  const text=write('history',Array.from({length:10000},(_,i)=>'\x1b[32m✓\x1b[0m 核对总计 '+i+'  status: \x1b[34mcomplete\x1b[0m (0 warnings)\n').join(''));
  let encoded=0;
  let frames='\x1b[2J\x1b[H';
  const rgba=Buffer.alloc(size*size*4,Buffer.from([0,255,0,255]));
  for(let i=1;i<=20;i++){
    rgba[0]=i;
    const data=deflateSync(rgba).toString('base64');
    encoded+=data.length;
    frames+='\x1b['+(1+Math.floor((i-1)/5)*5)+';'+(1+(i-1)%5*9)+'H';
    for(let j=0;j<data.length;j+=4096){
      const opts=j===0?'a=T,i='+i+',C=1,f=32,o=z,s='+size+',v='+size+',c=8,r=4,':'';
      frames+='\x1b_G'+opts+'q=2,m='+(j+4096<data.length?1:0)+';'+data.slice(j,j+4096)+'\x1b\\';
    }
  }
  const images=write('images',frames+'\x1b[23;1H\n');
  return {text,images,encoded}
}
function take(c,client,phase,ids){
  if(process.env.BREAKDOWN&&client==='GPUI'){
    const data=execFileSync('/usr/bin/footprint',['-f','bytes',String(ids[0][0])],{encoding:'utf8'});
    fs.writeFileSync(path.join(c.out,'term-'+process.env.BREAKDOWN+'-'+phase+'.txt'),data);
  }
  const rows=ids.map(([pid,type])=>({type,...memory(pid)}));
  const current=rows.reduce((s,m)=>s+m.current,0);
  const rec={client,phase,trial:c.trial,size,current,rows,core:memory(c.corePid).current};
  console.log(client,phase,Math.round(current/104857.6)/10,'MiB',rows.length);
  records.push(rec);
  fs.writeFileSync(path.join(c.out,'terminal-memory-'+(process.env.PROFILE||'debug')+'.json'),JSON.stringify(records,null,2));
}
async function gpui(c,{text,images,encoded}){
  const send=cmd=>['text='+cmd,'key=enter'];
  // Fit the 8 x 4 Kitty cells using the same Mac 2x geometry as xterm.
  const bytes=4*(8*7.5*2)*(4*18*2)*20+encoded;
  await native(c,['wait=650','wait=1500','click=65,354','wait=400','click=1150,302','wait=700','anchor=end','click=1403,87','wait=440',
    'key=cmd-t','until=term_ready:true','wait=1600','probe=shell',...send(text),'wait=2900','probe=history',
    ...send(images),'wait=3700','expect=term_images:20,term_image_bytes:'+bytes,'probe=images',
    'key=cmd-k','wait=2000','expect=term_images:0,term_image_bytes:0','probe=cleared',
    'click=803,137','wait=2200','expect=tools:false','probe=closed'],(name,pid)=>take(c,'GPUI',name,[[pid,'GPUI']]));
}
async function chromium(c,{text,images}){
  await electron(c,async({app,page,open,one})=>{
    const press=k=>page.keyboard.press(k);
    const pause=ms=>page.waitForTimeout(ms);
    const send=async cmd=>{await page.keyboard.insertText(cmd);await press('Enter')};
    const sample=async name=>{
      const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
      take(c,'Electron',name,ids.filter(([p])=>p!==c.corePid));await pause(1650);
    };
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-expand').click();
    await press('Meta+t');await one('.terminal-host .xterm').waitFor();await pause(1600);await sample('shell');
    await send(text);await pause(2900);await sample('history');
    await send(images);await pause(3700);
    const pixels=await page.evaluate(()=>{
      const canvas=document.querySelector('.xterm-image-layer-top');
      if(!canvas)return 0;
      const img=canvas.getContext('2d').getImageData(0,0,canvas.width,canvas.height).data;
      let n=0;
      for(let i=1;i<img.length;i+=4)if(img[i]===255&&img[i-1]<40&&img[i+1]===0)n++;
      return n;
    });
    console.log('image pixels',pixels);
    assert(pixels>10000,'Kitty frames did not paint');
    await sample('images');await press('Meta+k');await pause(2000);await sample('cleared');
    await one('.tool-tab-close').click();await pause(2200);await one('.terminal-host .xterm').waitFor({state:'detached'});
    await sample('closed');
  });
}
(async()=>{
  for(let trial=1;trial<=Number(process.env.TRIALS||1);trial++){
    for(const client of (trial%2?[gpui,chromium]:[chromium,gpui])){
      if(process.argv.length>2&&!process.argv.includes(client.name))continue;
      await withCore(async c=>{c.trial=trial;await client(c,prepare(c))})
    }
  }
})().catch(e=>{console.error(e);process.exitCode=1});

