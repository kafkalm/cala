// Drive the GPUI composer against a private Core and the offline Codex fixture.
const assert=require('node:assert/strict');
const {createHash,randomUUID}=require('node:crypto');
const {once}=require('node:events');
const fs=require('node:fs');
const http=require('node:http');
const path=require('node:path');
const {withCore,through}=require('./core.cjs');
const {native}=require('./native.cjs');
const mac=process.platform==='darwin';
const primary=key=>'key='+(mac?'cmd':'ctrl')+'-'+key;

async function side(ctx){
  const {tasks,projects}=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const {id}=tasks.find(t=>t.title==='核对退款金额');
  // The Linux capture driver has no AppKit accessibility bridge. Scope the
  // board to Checkout's only completed card and verify its ID before typing.
  const scope=mac?{}:{project:projects.find(p=>p.name==='Checkout').id};
  const card=mac?['until=connected:true','button=核对退款金额~·~已完成','tap=核对退款金额~·~已完成']:
    ['until=connected:true,scoped:true,done_cards:1','click=1150,302'];
  const session=[...card,'until=task_id:'+id+',config_ready:true'];
  const open=[...session,'text=/side','key=enter','until=tab:side,tools:true,side_pending:false,side_ready:true'];
  const history=Array.from({length:22},(_,i)=>['第'+(i+1)+'问','文'.repeat(2000)]);
  const read=()=>JSON.parse(fs.readFileSync(path.join(ctx.env.CALA_DATA_DIR,'desktop.json')));
  const historyFile=path.join(ctx.env.CALA_DATA_DIR,'desktop-side',createHash('sha256').update(id).digest('hex')+'.json');
  const route='tasks/'+id+'/session/side/';
  const turns=async()=>(await ctx.api(route+'history')).turns;
  const draft=()=>read().drafts?.['side:'+id]??'';
  // A dropped import acknowledgement must leave the file and both drafts
  // intact. The retry starts from offset zero and must not duplicate a turn.
  let batches=0;
  await through(ctx,(req,status)=>{
    if(req.method==='POST'&&req.url==='/v1/'+route+'history'){
      assert.equal(status,200);
      return ++batches===2;
    }
  },a=>native(a,[...session,'key=enter',
    'until=tab:side,side_pending:false,side_error:true,side_draft:6,questions:0'],null,
    {...scope,drafts:{[id]:'/side 补问',['side:'+id]:'保留'},side_history:{[id]:history}}));
  assert.equal(batches,2);
  assert.equal(draft(),'补问\n\n保留');
  assert.equal(JSON.parse(fs.readFileSync(historyFile)).length,22);
  assert.equal((await turns()).length,22);

  const sequence='甲乙丙丁戊己庚辛壬癸';
  const samples=[];
  const type=Array.from(sequence,(c,i)=>['text='+c,'wait=45','mark='+i]).flat();
  const last=sequence+'追加🦀';
  await native(ctx,[...open,'expect=questions:22',...type,'wait=550','mark=settled','wait=120',
    'text=追加🦀','expect=side_draft:13',primary('q')],()=>samples.push(draft()),
    scope);
  assert.deepEqual(samples,[...Array(10).fill(''),sequence]);
  assert.equal(draft(),last);
  assert.equal(read().side_history,undefined);
  assert.equal(fs.existsSync(historyFile),false);
  assert.deepEqual((await turns()).map(t=>[t.question,t.answer]),history);
  console.log('PASS interrupted inline migration, retry from desktop-side and confirmed cleanup');
  await native(ctx,[...open,'expect=side_draft:13','key=enter','until=questions:23,side_pending:false,side_draft:0,side_ready:true',
    'text=hold','key=enter',
    'until=side_pending:true,side_draft:0','text=新追问','expect=side_draft:3'],null,null);
  assert.equal((await turns())[22].question,last);
  assert.equal(fs.existsSync(historyFile),false);
  assert.equal(draft(),'hold\n\n新追问');
  console.log('PASS one settled draft, immediate quit, restart and quit with an in-flight question');

  // Complete a question from another client while GPUI is awaiting the last
  // POST. Expire the local polling result to simulate returning from sleep.
  // Both durable turns must appear without reopening the tab or resending.
  const peer=route+randomUUID();
  const sent=[];
  let peerFailure,expired=false;
  const proxy=http.createServer((req,res)=>{
    const watch=req.method==='POST'&&req.url.startsWith('/v1/'+route);
    const chunks=[];
    if(watch)req.on('data',chunk=>chunks.push(chunk));
    const forward=http.request(new URL(req.url,ctx.env.CALA_URL),{method:req.method,headers:req.headers},async reply=>{
      if(req.method==='GET'&&req.url.startsWith('/v1/'+route)&&reply.statusCode===404)expired=true;
      if(watch){
        sent.push({status:reply.statusCode,bytes:Buffer.concat(chunks)});
        if(sent.length===3){
          try{
            await ctx.api(peer,{prompt:'另一台设备'});
            await ctx.until(async()=>(await ctx.api(peer)).text==='Side: 另一台设备');
            const current=req.url.slice('/v1/'.length);
            await ctx.until(async()=>(await ctx.api(current)).text==='Side: 继续');
            await ctx.api(current,null,'DELETE');
          }catch(error){peerFailure=error}
        }
      }
      res.writeHead(reply.statusCode,reply.headers);
      reply.pipe(res);
    });
    forward.on('error',()=>res.destroy());
    req.pipe(forward);
  }).listen(0,'127.0.0.1');
  await once(proxy,'listening');
  try{
    const env={...ctx.env,CALA_URL:'http://127.0.0.1:'+proxy.address().port};
    const failure='until=side_pending:false,side_error:true,questions:23,side_draft:4';
    const huge='问'.repeat(43683);
    const drafts={[id]:'/side '+huge,['side:'+id]:'保留'};
    await native({...ctx,env},[...session,'key=enter',
      'until=tab:side,side_pending:false,side_error:true,questions:23,side_draft:43687','mark=oversize','wait=120',
      primary('a'),'text=fail','key=enter',failure,
      'key=enter',failure,primary('a'),'text=继续','key=enter','until=side_pending:false,side_error:false,side_ready:true,side_draft:0,questions:25',
      'window=state','text=关闭前','expect=side_draft:3',primary('w'),'until=tools:false,tabs:0,side_draft:3','mark=closed'],stage=>{
        if(stage==='oversize')assert.ok(draft()===huge+'\n\n保留','Oversized /side question or existing draft lost');
        if(stage==='closed')assert.equal(draft(),'关闭前');
      },{...scope,topic_explorer_open:false,drafts});
  }finally{
    proxy.close();
    proxy.closeAllConnections();
  }
  if(peerFailure)throw peerFailure;
  assert.ok(expired,'Expected GPUI to recover the expired result from Core');
  assert.deepEqual(sent.map(r=>r.status),[200,200,200]);
  for(const [i,{bytes}] of sent.entries()){
    assert.ok(bytes.length<=128*1024);
    assert.deepEqual(JSON.parse(bytes),{prompt:i===2?'继续':'fail'});
  }
  const saved=await turns();
  assert.deepEqual(saved.slice(0,22).map(t=>[t.question,t.answer]),history);
  assert.deepEqual(saved.slice(23).map(t=>t.answer).sort(),['Side: 继续','Side: 另一台设备'].sort());
  assert.equal(fs.existsSync(historyFile),false);
  assert.equal(read().side_history,undefined);
  console.log('PASS prompt-only retries, expired poll, cross-client refresh and local draft on close');
}

withCore(side).catch(error=>{console.error(error);process.exitCode=1});
