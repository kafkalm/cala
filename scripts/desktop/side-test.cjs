// Drive the GPUI composer against a private Core and the offline Codex fixture.
const assert=require('node:assert/strict');
const {createHash}=require('node:crypto');
const {once}=require('node:events');
const fs=require('node:fs');
const http=require('node:http');
const path=require('node:path');
const {withCore}=require('./core.cjs');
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
  const open=[...session,'text=/side','key=enter','until=tab:side,tools:true,side_pending:false'];
  const history=Array.from({length:22},(_,i)=>['第'+(i+1)+'问','文'.repeat(2000)]);
  const read=()=>JSON.parse(fs.readFileSync(path.join(ctx.env.CALA_DATA_DIR,'desktop.json')));
  const historyFile=path.join(ctx.env.CALA_DATA_DIR,'desktop-side',createHash('sha256').update(id).digest('hex')+'.json');
  const turns=()=>JSON.parse(fs.readFileSync(historyFile));
  const draft=()=>read().drafts?.['side:'+id]??'';
  const sequence='甲乙丙丁戊己庚辛壬癸';
  const samples=[];
  const type=Array.from(sequence,(c,i)=>['text='+c,'wait=45','mark='+i]).flat();
  const last=sequence+'追加🦀';
  await native(ctx,[...open,'expect=questions:21',...type,'wait=550','mark=settled','wait=120',
    'text=追加🦀','expect=side_draft:13',primary('q')],()=>samples.push(draft()),
    {...scope,side_history:{[id]:history.slice(0,21)}});
  assert.deepEqual(samples,[...Array(10).fill(''),sequence]);
  assert.equal(draft(),last);
  assert.equal(read().side_history,undefined);
  assert.equal(turns().length,21);
  await native(ctx,[...open,'expect=side_draft:13','key=enter','until=questions:22,side_pending:false,side_draft:0',
    'text=hold','key=enter',
    'until=side_pending:true,side_draft:0','text=新追问','expect=side_draft:3'],null,null);
  assert.equal(turns()[21].question,last);
  assert.equal(draft(),'hold\n\n新追问');
  console.log('PASS one settled draft, immediate quit, restart and quit with an in-flight question');

  // Observe the actual POST bytes and Core status. Forward every request unchanged.
  const sent=[];
  const proxy=http.createServer((req,res)=>{
    const watch=req.method==='POST'&&req.url.startsWith('/v1/tasks/'+id+'/session/side/');
    const chunks=[];
    if(watch)req.on('data',chunk=>chunks.push(chunk));
    const forward=http.request(new URL(req.url,ctx.env.CALA_URL),{method:req.method,headers:req.headers},reply=>{
      if(watch)sent.push({status:reply.statusCode,bytes:Buffer.concat(chunks)});
      res.writeHead(reply.statusCode,reply.headers);
      reply.pipe(res);
    });
    forward.on('error',()=>res.destroy());
    req.pipe(forward);
  }).listen(0,'127.0.0.1');
  await once(proxy,'listening');
  try{
    const env={...ctx.env,CALA_URL:'http://127.0.0.1:'+proxy.address().port};
    const failure='until=side_pending:false,side_error:true,questions:22,side_draft:4';
    const huge='问'.repeat(43683); // 131075 bytes with an empty history
    const drafts={[id]:'/side '+huge,['side:'+id]:'保留'};
    await native({...ctx,env},[...session,'key=enter',
      'until=tab:side,side_pending:false,side_error:true,questions:22,side_draft:43687','mark=oversize','wait=120',
      primary('a'),'text=fail','key=enter',failure,
      'key=enter',failure,primary('a'),'text=继续','key=enter','until=side_pending:false,side_error:false,questions:23',
      'window=state','text=关闭前','expect=side_draft:3',primary('w'),'until=tools:false,tabs:0,side_draft:3','mark=closed'],stage=>{
        if(stage==='oversize')assert.ok(draft()===huge+'\n\n保留','Oversized /side question or existing draft lost');
        if(stage==='closed')assert.equal(draft(),'关闭前');
      },{...scope,topic_explorer_open:false,drafts,side_history:{[id]:history}});
  }finally{
    proxy.close();
    proxy.closeAllConnections();
  }
  assert.deepEqual(sent.map(r=>r.status),[200,200,200]);
  for(const [i,{bytes}] of sent.entries()){
    assert.ok(bytes.length<=128*1024);
    assert.deepEqual(JSON.parse(bytes),{prompt:i===2?'继续':'fail',history:history.slice(1)});
  }
  assert.equal(sent[2].bytes.length,126359);
  const saved=turns();
  assert.deepEqual(saved.slice(0,22).map(t=>[t.question,t.answer]),history);
  assert.equal(saved[22].answer,'Side: 继续');
  console.log('PASS 22 complete local turns, 21 sent on retry, 126359-byte follow-up and tab close');
}

withCore(side).catch(error=>{console.error(error);process.exitCode=1});
