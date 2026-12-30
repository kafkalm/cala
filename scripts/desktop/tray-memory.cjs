// Compare the same eight local HTML attachments, before sending anything.
// CSS color bands check the rendered pages at both ends of the scroller.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {electron}=require('./electron.cjs');
const {probe,take}=require('./browser-memory.cjs');
const {once}=require('node:events');
const assert=require('node:assert/strict');
const {execFileSync,spawn}=require('node:child_process');
const http=require('node:http');
const path=require('node:path');
const fs=require('node:fs');

function checkFrame(file) {
  const result=execFileSync('python3',['-B','-c',[
    'from PIL import Image',
    'import sys',
    'sys.path.insert(0,sys.argv[2])',
    'from screen_metrics import srgb',
    'im=srgb(Image.open(sys.argv[1]))',
    's=im.width/1440',
    'rect=im.crop(tuple(int(a*s) for a in (405,186,1035,614)))',
    'print(sum(n for n,(r,g,b) in rect.getcolors(1<<24) if abs(r-19)<4 and abs(g-118)<4 and abs(b-91)<4)/s**2)'
  ].join('\n'),file,__dirname],{encoding:'utf8'});
  assert(Number(result)>4800,'expected rendered HTML tiles, green area '+result);
}
// Capture transient helpers as well as the steady state, starting at the
// blank form and stopping just before the 9-second settled measurement.
function observe(c,client,pid,before=[]){
  const child=spawn('python3',[path.join(__dirname,'webkit-processes.py'),pid,'--observe',client,c.corePid,...before].map(String),
    {stdio:['pipe','pipe','inherit'],timeout:21000});
  const finished=once(child,'close');
  let output='';
  child.stdout.on('data',data=>output+=data);
  return async()=>{
    child.stdin.end();
    const [exit]=await finished;
    assert.equal(exit,0,'attachment sampler failed');
    const timeline=JSON.parse(output);
    assert(timeline.length>65&&timeline.at(-1).ms>=8800,'incomplete sampling interval');
    const peak=timeline.reduce((a,b)=>a.current+a.core>b.current+b.core?a:b);
    if(client==='GPUI')assert(timeline.some(t=>t.rows.some(row=>row.type.startsWith('WebContent'))),'WebKit not sampled');
    else assert(peak.rows.length>=4,'Chromium processes missing');
    const samples=timeline.map(t=>[t.ms,t.current,t.core,t.rows.length]);
    take(c,client,'loading',null,{...peak,samples});
  };
}
async function tray(c,client,files){
  let finish;
  const file=path.join(c.out,client+'-'+c.trial+'-tiles.png');
  if(client==='GPUI'){
    const before=probe(0);
    await native(c,['wait=800','until=connected:true','wait=1580','click=1364,87','wait=350','click=850,300','wait=310','click=810,436','move=5,3','wait=700','probe=form',
      ...files.map(p=>'drop=639,380,'+p),'move=5,3','until=staged:8,tray_end:true','wait=9000','probe=ready',
      'tiles','key=escape','wait=3100','expect=modal:false','probe=closed','wait=5500','probe=idle'],async(phase,pid)=>{
      if(phase==='ready')await finish();
      const {app,workers}=probe(pid,...before);
      const owned=workers.filter(([,type,group])=>group?.[0]&&group[0]===app?.[0]);
      take(c,client,phase,[[pid,'GPUI'],...owned]);
      if(phase==='form')finish=observe(c,client,pid,before);
    });
    fs.renameSync(path.join(c.out,'native-tiles.png'),file);
  }else{
    await electron(c,async({app,page,one,open})=>{
      const sample=async(phase,ms)=>{
        await page.waitForTimeout(ms);
        if(phase==='ready')await finish();
        const pids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
        take(c,client,phase,pids.filter(([pid])=>pid!==c.corePid));
        if(phase==='form')finish=observe(c,client,app.process().pid);
        await page.waitForTimeout(1700);
      };
      await open();
      await one('.board-new-topic').click();
      await page.waitForTimeout(350);
      await page.mouse.click(850,300);
      await page.waitForTimeout(310);
      await page.mouse.click(810,436);
      await page.mouse.move(5,3);
      await one('.topic-intent').waitFor();
      await sample('form',700);
      await one('.topic-compose-field input[type=file]').setInputFiles(files);
      await page.locator('.attachment-page').nth(7).waitFor({state:'attached'});
      await sample('ready',9000);
      await page.screenshot({path:file,scale:'device'});
      await page.keyboard.press('Escape');
      await one('.topic-intent').waitFor({state:'hidden'});
      await sample('closed',3100);
      await sample('idle',5500);
    });
  }
  checkFrame(file);
}
async function run(c,client){
  let requests=0;
  const server=http.createServer((_,res)=>{requests++;res.end('')}).listen(0,'127.0.0.1');
  await once(server,'listening');
  try{
    const hit='http://127.0.0.1:'+server.address().port+'/blocked';
    const files=Array.from({length:8},(_,i)=>{
      const file=path.join(c.dir,'退款单-'+i+'.html');
      fs.writeFileSync(file,'<!doctype html><meta charset=utf-8><style>body{margin:0}header{padding:32px;background:#13765b;color:white;font-size:28px}p{margin:18px}</style>'+
        '<header>退款单 '+i+'</header><img src="'+hit+'"><script>fetch("'+hit+'")</script>'+
        Array.from({length:560},(_,n)=>'<p>第 '+n+' 笔回单 · 核对到账时间和流水号。</p>').join(''));
      return file
    });
    await tray(c,client,files);
    assert.equal(requests,0,'attachment must stay offline');
    console.log('PASS rendered CSS, no external page requests',client,c.trial);
  }finally{server.closeAllConnections();server.close()}
}
(async()=>{
  for(let trial=1;trial<=Number(process.env.TRIALS||1);trial++){
    for(const name of trial%2?['GPUI','Electron']:['Electron','GPUI']){
      if(process.argv.length>2&&!process.argv.includes(name))continue;
      await withCore(c=>run({...c,trial},name));
    }
  }
})().catch(e=>{console.error(e);process.exitCode=1});
