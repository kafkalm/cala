// Same local HTTP boundary in both clients. Time is measured until the relay
// finishes writing a response, before the client's event reducer and paint.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {once}=require('node:events');
const path=require('node:path');
const fs=require('node:fs');
const zlib=require('node:zlib');
const http=require('node:http');
const assert=require('node:assert/strict');

function proxyFor(c,id) {
  const arrivals=new Map();
  const polls=[];
  let error;
  const server=http.createServer((req,res)=>{
    const url=new URL(req.url,c.env.CALA_URL);
    const events=url.pathname.endsWith('/events')&&url.searchParams.get('task_id')===id;
    if(events)polls.push(Date.now());
    const upstream=http.request(url,{method:req.method,headers:req.headers},response=>{
      if(events){
        const pieces=[];
        response.on('data',chunk=>pieces.push(chunk));
        res.once('finish',()=>{
          const arrived=Date.now();
          try {
            let data=Buffer.concat(pieces);
            if(response.headers['content-encoding']==='gzip')data=zlib.gunzipSync(data);
            const page=JSON.parse(data.toString('utf8'));
            for(const e of page.events||[]){
              if(e.payload?.method!=='item/agentMessage/delta')continue;
              if(!/^单\d\d，$/.test(e.payload.params.delta))continue;
              if(!arrivals.has(e.id))arrivals.set(e.id,{seq:Number(e.payload.params.delta.slice(1,3)),written:Date.parse(e.created_at),arrived});
            }
          }catch(e){error=e}
        });
      }
      res.writeHead(response.statusCode,response.headers);
      response.pipe(res);
    });
    upstream.on('error',()=>res.destroy());
    req.pipe(upstream);
  });
  return {server,result(){
    if(error)throw error;
    const batch=Array.from(arrivals.values()).sort((a,b)=>a.seq-b.seq);
    assert.deepEqual(batch.map(e=>e.seq),Array.from({length:72},(_,i)=>i+1));
    const start=batch[0].written;
    const ms=batch.map(e=>e.arrived-e.written);
    assert(ms.every(d=>d>=0));
    const sorted=[...ms].sort((a,b)=>a-b);
    return {p50:sorted[35],p95:sorted[Math.ceil(72*.95)-1],max:sorted[71],
      resume:ms[36],elapsed:batch.at(-1).written-start,ms,
      batches:new Set(batch.map(e=>e.arrived)).size,
      requests:polls.filter(t=>t>=start&&t<=batch.at(-1).arrived).map(t=>t-start)};
  }};
}
async function measure(c,client,trial) {
  const task=(await c.api('workspace/spaces/personal/snapshot?cards=true')).tasks.find(t=>t.title==='核对退款金额');
  const {server,result}=proxyFor(c,task.id);
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  const ctx={...c,env:{...c.env,CALA_URL:'http://127.0.0.1:'+server.address().port}};
  const prompt='逐笔核对回调';
  let focus=[];
  try{
    if(client==='Electron'){
      const {electron}=require('./electron.cjs');
      await electron(ctx,async({open,one,page})=>{
        await open();
        await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
        await one('[data-stage=SHIPPED] .board-task-link').click();
        await one('.session-compose textarea').fill(prompt);
        focus.push(await page.evaluate(()=>document.hasFocus()));
        await page.keyboard.press('Enter');
        await page.locator('.session-scroll').getByText('已核对 72 笔。',{exact:false}).last().waitFor({timeout:30000});
        focus.push(await page.evaluate(()=>document.hasFocus()));
      });
    }else{
      if(process.env.CAPTURE_BINARY)ctx.captureBinary=path.resolve(process.env.CAPTURE_BINARY);
      const r=await native(ctx,('wait=620 wait=1450 click=65,354 wait=360 click=1150,302 until=session:true,turns:1 wait=650 '+
        'window=state text='+prompt+' key=enter wait=5300 until=turns:2,status:completed window=state anchor=end').split(' '));
      focus=r.focus;
    }
    const record={trial,client,focus,...result()};
    console.log(trial,client,'p50',record.p50,'p95',record.p95,'ms; resumed',record.resume,'batches',record.batches,'polls',record.requests.length);
    return record;
  }finally{server.close();server.closeAllConnections()}
}
module.exports={proxyFor};
if(require.main===module)(async()=>{
  process.env.PROFILE=process.env.PROFILE||'release';
  process.env.CALA_DESKTOP_BENCH='1';
  const results=[];
  for(let n=1;n<=Number(process.env.TRIALS||3);n++){
    const clients=process.env.CLIENT?[process.env.CLIENT]:n%2===1?['GPUI','Electron']:['Electron','GPUI'];
    for(const client of clients)await withCore(async c=>{
      results.push(await measure(c,client,n));
      fs.writeFileSync(path.join(c.out,'stream.json'),JSON.stringify(results,null,2)+'\n');
    });
  }
})().catch(e=>{console.error(e);process.exitCode=1});

