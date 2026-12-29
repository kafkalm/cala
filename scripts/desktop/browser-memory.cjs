// Capture every rendering process for a local task preview, including WebKit
// XPC services (which do not appear in the GPUI process tree).
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const http=require('node:http');
const {execFileSync}=require('node:child_process');
const {once}=require('node:events');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {electron}=require('./electron.cjs');
const {memory}=require('./performance.cjs');
const records=[];
const probe=(...args)=>JSON.parse(execFileSync('python3',[path.join(__dirname,'webkit-processes.py'),...args.map(String)],{encoding:'utf8'}));
function take(c,client,phase,ids,observed){
  const rows=observed?.rows??ids.map(([pid,type])=>({type,...memory(pid)}));
  const current=rows.reduce((a,p)=>a+p.current,0);
  records.push({client,trial:c.trial,phase,rows,current,core:memory(c.corePid).current,...observed});
  console.log(client,phase,(current/1048576).toFixed(1),'MiB',rows.map(r=>r.type+'='+Math.round(r.current/1048576)).join(' '));
  fs.writeFileSync(path.join(c.out,'browser-memory-'+(process.env.PROFILE||'debug')+'.json'),JSON.stringify(records,null,2))
}
async function gpui(c,url){
  const before=probe(0);
  const add=(name)=>['key=cmd-b','wait=420','text='+url+'/'+name+'?lang=zh#preview','key=enter','until=web_title:'+name,'wait=1700','probe='+name];
  await native(c,['wait=650','wait=1550','click=65,354','wait=420','click=1150,302','wait=870','anchor=end','click=1403,87','wait=1000','probe=session',
    ...add('Checkout'),...add('Review'),'key=ctrl-tab','until=web_title:Checkout','wait=500','probe=return',
    'key=cmd-w','wait=2000','until=web_title:Review','probe=one','key=cmd-w','wait=3200','expect=tools:false','probe=closed','wait=5400','probe=idle'],
    (name,pid)=>{
      const {app,workers}=probe(pid,...before);
      const ours=workers.filter(([,type,group])=>group?.[0]&&app?.[0]===group[0]);
      console.log('processes',name,app,workers);
      if(!['closed','idle','session'].includes(name))assert(ours.some(([,type])=>type.startsWith('WebContent')),'no matched WebKit child');
      take(c,'GPUI',name,[[pid,'GPUI'],...ours]);
    });
}
async function chromium(c,url){
  await electron(c,async({app,page,open,one})=>{
    const wait=ms=>page.waitForTimeout(ms);
    const sample=async name=>{
      const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
      take(c,'Electron',name,ids.filter(([p])=>p!==c.corePid));
      await wait(1600);
    };
    const add=async name=>{
      await one('.session-tool-strip .tool-add').click();
      await page.locator('.tool-add-menu button').nth(1).click();
      await wait(550);
      const input=one('.tool-address input:visible');
      await input.fill(url+'/'+name+'?lang=zh#preview');
      await input.press('Enter');
      await page.locator('.tool-tab').filter({hasText:name}).first().waitFor({timeout:12000});
      await wait(1700);await sample(name)
    };
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-expand').click();await wait(1000);await sample('session');
    await one('.session-tools-toggle').click();
    await add('Checkout');await add('Review');
    await page.locator('.tool-tab').filter({hasText:'Checkout'}).getByRole('tab').first().click();await wait(500);await sample('return');
    await one('.tool-tab-close').click();await wait(2000);await sample('one');
    await one('.tool-tab-close').click();await wait(3200);await sample('closed');await wait(5400);await sample('idle');
  })
}
async function run(c,test){
  const hits=[];
  const server=http.createServer((req,res)=>{
    hits.push(req.url);
    const name=req.url.split('?')[0].slice(1);
    res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
    res.end('<!doctype html><meta charset=utf-8><title>'+name+'</title><style>body{font:14px system-ui}li{padding:4px}</style><h1>'+name+'</h1><ol>'+
      Array.from({length:400},(_,i)=>'<li>核对退款记录 '+(i+1)+'</li>').join('')+'</ol>');
  }).listen(0,'127.0.0.1');
  await once(server,'listening');
  try{
    await test(c,'http://127.0.0.1:'+server.address().port);
    for(const route of ['/Checkout?lang=zh','/Review?lang=zh'])assert(hits.includes(route),'did not load '+route);
  }finally{server.closeAllConnections();server.close()}
}
module.exports={probe,take};
if(require.main===module)(async()=>{
  for(let trial=1;trial<=Number(process.env.TRIALS||1);trial++)for(const test of trial%2?[gpui,chromium]:[chromium,gpui]){
    if(process.argv.length>2&&!process.argv.includes(test.name))continue;
    await withCore(async c=>{c.trial=trial;await run(c,test)});
  }
})().catch(e=>{console.error(e);process.exitCode=1})

