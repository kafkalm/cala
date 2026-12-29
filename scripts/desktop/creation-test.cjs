// Drive real GPUI views against a throwaway workspace. Only the Codex fixture runs.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const {execFileSync} = require('node:child_process');
const {once} = require('node:events');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const snapshot = c=>c.api('workspace/spaces/personal/snapshot?cards=true');
const mac = process.platform==='darwin';
const primary = mac ? 'cmd' : 'ctrl';
const start = 'until=connected:true key='+primary+'-n until=form_kind:Topic';
function select(board) {
  // Checkout also names the sidebar button. Select its row with the keyboard
  // in the focused project picker, following the current board ordering.
  const index=board.projects.filter(p=>!p.hostId).findIndex(p=>p.name==='Checkout');
  assert.ok(index>=0);
  return start+(mac?' tap=项目':' click=850,300')+' until=config:true '+
    'key=down '.repeat(index+1)+'key=enter until=config:false';
}
const branch = (mac ? 'tap=选择分支 until=config:true tap=origin/main' :
  'click=517,649 until=config:true text=origin wait=260 key=enter')+' until=branch:true,config:false';
const form = 'until=connected:true,done_cards:2 click=1357,205 until=form_kind:Task wait=300 topic-task '+
  (mac ? 'tap=空白会话 until=config:true topic-forks tap=恢复流程 until=fork:true,config:false topic-forked tap=竞赛'
       : 'click=680,315 until=config:true topic-forks click=710,398 until=fork:true,config:false topic-forked click=938,516')+
  ' until=racing:true move=5,3 wait=330 topic-fork-race';
const first='保留原来的标签顺序',second='先显示最近打开的标签';
const longDraft = Array.from({length:24}, (_, i) =>
  String(i+1).padStart(2, '0')+' · 核对订单 checkout/'+(i+1)+' 的退款记录'
).join('\n');
async function draft(c) {
  const before = await snapshot(c);
  const file = path.join(c.env.CALA_DATA_DIR, 'draft.txt');
  fs.writeFileSync(file, longDraft);
  const intact = 'expect=prompt:'+Array.from(longDraft).length+',submit:true';
  const unsent = 'expect=form:true,busy:false,submit:true,prompt:'+Array.from(longDraft+'。').length;
  const samples = await native(c, [...select(before).split(' '), 'key=tab', 'wait=180', 'textfile='+file, 'move=5,3',
    'wait=760', intact, 'topic-draft-end', 'probe=end', 'key=cmd-up', 'wait=730', intact,
    'topic-draft-start', 'probe=expanded', 'resize=392,550', 'wait=680', 'key=cmd-down',
    'wait=360', intact, 'probe=compact', 'topic-draft-narrow', 'resize=660,614', 'wait=640', 'probe=partial', 'text=。', 'wait=460',
    'resize=1440,868','wait=710','probe=restored',
    'key=cmd-shift-enter',unsent,'key=cmd-alt-enter',unsent]);
  for(const [name,sample] of Object.entries(samples)){
    const [top,bottom]=sample.draftCaret;
    assert(top>=0 && bottom>=0,name+' caret is clipped');
    assert((name==='expanded'?top:bottom)<=2,name+' caret not at expected edge');
  }
  // Measure the real text viewport, separately from the outer focus ring
  // checked in ui-report.py. Every row must fit, including the last one.
  for(const [name,budget] of [['expanded',14*19.5],['partial',614*.4],['compact',550*.4]]){
    const {draftHeight,draftLine}=samples[name];
    const lines=Math.floor(budget/19.5);
    assert.equal(draftLine,19.5);
    assert.equal(Math.floor(draftHeight/draftLine), lines, name+' visible rows');
    assert(Math.abs(draftHeight-budget)<0.6,name+' complete viewport');
  }
  assert.equal(samples.restored.draftHeight,samples.expanded.draftHeight);
  const saved = JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
  assert.equal(Object.values(saved.creations)[0].text, longDraft+'。');
  assert.equal((await snapshot(c)).tasks.length, before.tasks.length);
  console.log('24 lines survived navigation, edit and draft save.', samples);
}
// The two native text areas have the same placeholder. At the driver's
// fixed 1440 × 868 viewport, click the center of each row's prompt.
const branchPrompts = (a,b) => [
  'until=racing:true,roster:2', 'click=600,506', 'text='+a, 'expect=submit:false',
  'click=600,590', 'text='+b, 'until=submit:true,prompt:0',
];

async function fork(c){
  const board=await snapshot(c);
  const from=board.tasks.find(t=>t.title==='恢复流程');
  await native(c, [...form.split(' '), 'expect=fork:true,racing:true,submit:false',
    ...branchPrompts(first,second), 'wait=290', 'topic-pairs', 'key=cmd-enter',
    'until=form:false,session:false,error:false,working_cards:1', 'wait=500', 'topic-fork-result',
    'button=A~·~'+first+'~·~Codex~·~超高', 'button=B~·~'+second+'~·~Codex~·~超高']);
  const after=await snapshot(c);
  const round=after.topics.find(t=>t.id===from.topic_id).races.at(-1);
  assert.equal(round.kind,'individual');
  const tasks=await Promise.all(round.roots.map(id=>c.api('tasks/'+id)));
  assert.deepEqual(tasks.map(t=>t.prompt),[first,second]);
  assert.ok(tasks.every(t=>t.fork_from===from.id));
  console.log('Both fork prompts reached the correct branches.');
}
async function twenty(c){
  const initial=await snapshot(c);
  const checkout=initial.projects.find(p=>p.name==='Checkout');
  const addEntry=count=>[
    mac?'tap=添加~'+String.fromCharCode(64+count):'click=512,701',
    'until=roster:'+count,
  ];
  await native(c,[
    ...select(initial).split(' '),'key=tab','text=保存草稿','until=prompt:4,submit:true',
    mac?'tap=协作':'click=758,515','until=teams:true',mac?'tap=竞赛':'click=947,486',
    'until=teams:true,racing:true,roster:2',
    ...Array.from({length:18},(_,i)=>addEntry(i+3)).flat(),
    'move=407,174','wait=350','topic-twenty','expect=roster:20,prompt:4,submit:true',
  ]);
  const [draft]=drafts(c);
  assert.equal(draft.project,checkout.id);
  assert.equal(draft.choices.length,40);
  assert.equal(draft.choices[3].agent,'claude');
  await native(c,[
    ...start.split(' '),'until=racing:true,teams:true,roster:20,prompt:4,submit:true',
    'wait=300','topic-interrupted','tap=移除~A','until=roster:19','key=enter',
    'until=race_picker:1','wait=360','topic-focus-after-removal','key=escape','until=config:false',
    mac?'tap=独立':'click=552,391','until=teams:false,roster:2',
    mac?'tap=协作':'click=763,459','until=teams:true,roster:19',
    ...addEntry(20),'key=escape','until=form:false',...start.split(' '),
    'expect=prompt:0,racing:false,staged:0','wait=320','topic-restore',
  ],null,null);
  assert.equal((await snapshot(c)).topics.length,initial.topics.length);
  assert.equal(drafts(c).length,0);
  console.log('Interrupted team draft restored, explicitly cancelled draft cleared.');
}
// Observe and delay traffic to the same isolated Core. Never manufacture a
// response. The request hook can disconnect a client while Core is working.
async function through(c, {request, reply}, run) {
  const proxy = http.createServer((req, res) => {
    request?.(req, res);
    const forward = http.request(new URL(req.url, c.env.CALA_URL),
      {method:req.method, headers:req.headers}, async incoming => {
        if (await reply?.(req, incoming.statusCode)) res.destroy();
        if (res.destroyed) return incoming.resume();
        res.writeHead(incoming.statusCode, incoming.headers);
        incoming.pipe(res);
      });
    forward.on('error', () => res.destroy());
    req.pipe(forward);
  });
  proxy.listen(0,'127.0.0.1');
  await once(proxy,'listening');
  try {
    await run({...c, env:{...c.env, CALA_URL:'http://127.0.0.1:'+proxy.address().port}});
  } finally {
    proxy.close();
    proxy.closeAllConnections();
  }
}

// Lose the write response and its confirmation *after* Core committed. The
// post-restart request must use the same ID and the same uploaded object.
async function delayedCreation(c, run){
  const initial=await snapshot(c);
  const ids=initial.topics.map(t=>t.id);
  const file=path.join(c.dir,'验收.md');
  fs.writeFileSync(file,'# 交付');
  let uploaded=0;
  const sent=[];
  const upload=Promise.withResolvers(),create=Promise.withResolvers();
  const reply=async (req,status)=>{
    if(req.method==='POST'&&req.url==='/v1/attachments'){
      uploaded++;
      await upload.promise;
    }
    if(req.method==='POST'&&req.url==='/v1/topics/start'&&status<300){
      sent.push(req.headers['idempotency-key']);
      if(sent.length===1){
        await create.promise;
        return true;
      }
    }
    return sent.length===1 && req.url==='/v1/operations/'+sent[0];
  };
  const getCreated=async()=>(await snapshot(c)).topics.filter(t=>!ids.includes(t.id));
  async function verifyCreated(){
    assert.equal(sent.length,1);
    assert.equal(uploaded,1);
    const made=await getCreated();
    assert.equal(made.length,1);
    const detail=await c.api('tasks/'+made[0].entry_task_id);
    assert.ok(detail.prompt.includes('🦀中文'));
    assert.equal(detail.session.model,'fixture-lead');
    assert.equal(detail.session.reasoning_effort,'high');
  }
  try{
    await through(c,{reply},context=>run({...context, gate:{upload,create,file,verifyCreated}}));
    assert.equal(sent.length,2);
    assert.ok(sent[0]&&sent[0]===sent[1]);
    assert.equal(uploaded,1);
    assert.equal((await getCreated()).length,1);
  }finally{upload.resolve();create.resolve()}
}
async function destination(c) {
  const before = await snapshot(c);
  const project = before.projects.find(p => p.name === 'Checkout').id;
  const file = path.join(c.dir, 'notes.md');
  fs.writeFileSync(file, 'notes');
  const quit = 'key=' + primary + '-q';
  await native(c, [...start.split(' '), 'text=保留原项目', 'until=submit:true', quit], null, {project});
  const location = path.join(c.env.CALA_DATA_DIR, 'desktop.json');
  const prefs = JSON.parse(fs.readFileSync(location));
  // An interrupted launch selected a peer that's absent from this snapshot.
  const draft = Object.values(prefs.creations)[0];
  draft.host = 'offline';
  draft.project = JSON.stringify([draft.host, 'checkout']);
  draft.files = [file];
  fs.writeFileSync(location, JSON.stringify(prefs));
  const retained = 'form:true,prompt:5,staged:1,submit:false,busy:false';
  await native(c, [...start.split(' '), 'until=' + retained, 'key=' + primary + '-enter',
    'wait=400', 'expect=' + retained, quit], null, null);
  const [saved] = drafts(c);
  for (const key of ['host', 'project', 'files', 'text']) assert.deepEqual(saved[key], draft[key]);
  assert.equal((await snapshot(c)).topics.length, before.topics.length);
}

async function storage(c) {
  const before = await snapshot(c);
  const project = before.projects.find(p => p.name === 'Checkout').id;
  const writes = [];
  const request = req => {
    if (req.method === 'POST' && req.url === '/v1/topics/start') {
      const saved = drafts(c)[0]?.receipt?.key;
      writes.push([req.headers['idempotency-key'], saved]);
    }
  };
  await through(c, {request}, ctx => native(ctx, [
    ...start.split(' '), 'text=核对保存失败', 'until=submit:true', 'wait=500',
    'mark=block', 'wait=200', 'key=' + primary + '-enter',
    'until=form:true,error:true,busy:false,prompt:6', 'mark=unblock', 'wait=200',
    'key=' + primary + '-enter', 'until=session:true,form:false,error:false',
  ], (step, pid) => {
    const temp = path.join(c.env.CALA_DATA_DIR, 'desktop-' + pid + '.tmp');
    if (step === 'block') fs.mkdirSync(temp);
    if (step === 'unblock') {
      assert.deepEqual(writes, []);
      fs.rmdirSync(temp);
    }
  }, {project}));
  assert.equal(writes.length, 1);
  assert.ok(writes[0][0]);
  assert.equal(writes[0][0], writes[0][1]);
  assert.equal((await snapshot(c)).topics.length, before.topics.length + 1);
}

async function retry(c){
  await delayedCreation(c,async context=>{
    const {upload,create,file,verifyCreated}=context.gate;
    const set=select(await snapshot(c))+' '+branch+' click=600,570 until=config:true text=lead wait=210 key=down key=enter wait=240 key=down key=down key=down key=down key=enter wait=170 key=escape until=config:false';
    const input=' text=🦀 marked=zhongwen wait=150 expect-mark=8 key=cmd-enter wait=330 expect=form:true commit=中文 wait=280 expect-mark=0 expect=prompt:3,submit:true';
    await native(context,[...(set+input).split(' '),'drop=654,406,'+file,...'wait=360 expect=staged:1 topic-ready key=cmd-enter wait=290 button=上传附件… topic-uploading key=cmd-enter expect=busy:true probe=uploaded button=创建中… topic-creating key=cmd-enter expect=busy:true probe=created until=error:true topic-failed expect=uploaded:true,form:true,error:true,connection_failure:true,prompt:3'.split(' ')],async step=>{
      if(step==='uploaded')upload.resolve();
      if(step==='created')create.resolve();
    });
    await verifyCreated();
    await native(context,(start+' until=prompt:3,branch:true,staged:1,uploaded:true,submit:true topic-retry key=cmd-enter until=session:true,form:false,error:false wait=650 topic-created').split(' '),null,null);
    const prefs=JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
    assert.equal(Object.keys(prefs.creations).length,0);
    console.log('One upload, two attempts, one topic. Chinese IME and selected model verified.');
  });
}
const drafts = c => Object.values(JSON.parse(
  fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json'),'utf8')).creations || {});
const submit = 'key='+primary+'-enter';

// Hold Git, not the 202 reply. Both POSTs actually reach Core while the first
// fetch is unfinished. On restart Core either has the object or a cached 400.
async function branchRetry(c, mode) {
  const replace = mode === 'replaceFile';
  const pending = mode.startsWith('pending'), reject = mode !== 'pending';
  const before = await snapshot(c);
  const project = before.projects.find(p=>p.name==='Checkout').id;
  const gate = path.join(c.dir,'upload-pack');
  const file = path.join(c.dir,'核对.md');
  fs.writeFileSync(file,'# 核对分支');
  fs.writeFileSync(gate, [
    '#!/bin/sh',
    'printf x >> "$0.calls"',
    pending ? 'while [ ! -f "$0.release" ]; do sleep 0.05; done' : '',
    reject ? 'if [ ! -f "$0.fixed" ]; then exit 1; fi' : '',
    'exec git-upload-pack "$@"',
  ].join('\n')+'\n',{mode:0o755});
  const keys=[], lookups=[], statuses=[];
  let uploads=0;
  const request=(req,res)=>{
    if(req.method!=='POST'||req.url!=='/v1/topics/start')return;
    keys.push(req.headers['idempotency-key']);
    if(keys.length!==1)return;
    execFileSync('git',['-C',path.join(c.dir,'Checkout'),'config','--local','remote.origin.uploadpack',gate]);
    if(pending) c.until(()=>fs.existsSync(gate+'.calls')).then(()=>res.destroy(),()=>res.destroy());
  };
  const reply=(req,status)=>{
    if(req.url==='/v1/attachments')uploads++;
    if(req.url==='/v1/topics/start')statuses.push(status);
    if(req.url.startsWith('/v1/operations/'))lookups.push(req.url);
  };
  const retained='until=busy:false,error:true,form:true,branch:true,prompt:4,staged:1,uploaded:true,submit:true';
  const original=()=>c.api('operations/'+keys[0]);
  try {
    await through(c,{request,reply},async ctx=>{
      await native(ctx,[...start.split(' '),...branch.split(' '),'text=分支重试',
        'drop=654,406,'+file,'until=submit:true,staged:1',submit,retained,
        ...(pending ? [submit,retained] : [])],null,{project});
      assert.ok(keys[0]);
      const saved=drafts(c);
      assert.equal(saved.length,1);
      assert.equal(saved[0].text,'分支重试');
      assert.deepEqual(saved[0].files,[file]);
      assert.equal(saved[0].receipt.uploaded.length,1);
      if(pending){
        assert.deepEqual(keys,[keys[0],keys[0]]);
        assert.deepEqual(statuses,[202]);
        assert.equal((await original()).state,'pending');
        assert.equal(saved[0].receipt.key,keys[0]);
        assert.ok(lookups.length>=2 && lookups.every(url=>url==='/v1/operations/'+keys[0]));
        fs.writeFileSync(gate+'.release','');
      }
      const receipt = await c.until(async()=>{
        const item=await original();
        return item.state==='finished'&&item;
      });
      assert.equal(receipt.status,reject?400:200);
      if(reject){
        assert.equal((await snapshot(c)).topics.length,before.topics.length);
        fs.writeFileSync(gate+'.fixed','');
      }
      const result='until=form:false,session:true,error:false'+(reject?'':',task_id:'+receipt.result.task.id);
      if(replace)fs.writeFileSync(file,'# 更新后的分支');
      const remove=mac?['tap=移除~核对.md']:['key=shift-tab','key=space'];
      await native(ctx,[...start.split(' '),'until=submit:true,staged:1,prompt:4,uploaded:true',
        ...(replace?[...remove,'until=staged:0,uploaded:false',
          'drop=654,406,'+file,'until=staged:1,uploaded:false,submit:true']:[]),
        ...(pending && reject?[submit,retained]:[]),submit,result],null,null);
    });
    assert.equal(uploads,replace?2:1);
    assert.equal(keys.length,pending?(reject?4:3):2);
    assert.ok(keys.slice(0,-1).every(k=>k===keys[0]));
    assert.ok(keys.at(-1));
    assert.equal(keys.at(-1)!==keys[0],reject);
    assert.equal(fs.readFileSync(gate+'.calls','utf8'),reject?'xx':'x');
    const made=(await snapshot(c)).topics.filter(t=>!before.topics.some(prior=>prior.id===t.id));
    assert.equal(made.length,1);
    const {prompt}=await c.api('tasks/'+made[0].entry_task_id);
    assert.ok(prompt.includes('分支重试'));
    if(replace){
      const [,uploaded]=prompt.split('\nCala attachment: ');
      assert.equal(fs.readFileSync(uploaded,'utf8'),'# 更新后的分支');
    }
    assert.equal(drafts(c).length,0);
    console.log('PASS',mode,{statuses,lookups:lookups.length,uploads});
  } finally {
    fs.writeFileSync(gate+'.release','');
  }
}

async function singleTopic(c) {
  // A project with just one Topic makes its Add Task control unambiguous.
  const {id:project}=await c.api('projects',{name:'附件测试',space_id:'personal'});
  const {topic,task}=await c.api('topics/start',{
    project_id:project,title:'已有话题',prompt:'核对退款金额',agent:'codex',
  });
  await c.until(async()=>(await c.api('tasks/'+task.id)).status==='completed');
  return {project,topic,task};
}

async function runRetry(c) {
  const {project,topic,task}=await singleTopic(c);
  const started=Promise.withResolvers(), release=Promise.withResolvers();
  const creates=[], runs=[], lookups=[];
  const request=req=>{
    if(req.url==='/v1/tasks' && req.method==='POST')creates.push(req.headers['idempotency-key']);
  };
  const reply=async (req,status)=>{
    const key=req.headers['idempotency-key'];
    // Queued tasks also count as working. Only let the board signal a close
    // after Core has actually answered /run.
    if(creates.length && req.url.includes('/snapshot?'))await started.promise;
    if(req.url.startsWith('/v1/operations/'))lookups.push(req.url);
    if(req.method==='POST' && req.url.endsWith('/run')){
      runs.push({key,status});
      started.resolve();
      // First close with the real response still held. Lose the second
      // response as well so the client has to check the original receipt.
      if(runs.length===1)await release.promise;
      return true;
    }
  };
  const add=x=>[mac?'tap=新建会话':'click='+x+',205','until=form_kind:Task'];
  const prompt='排查重复的支付回调'; // This fixture stays running.
  try {
    await through(c,{request,reply},async ctx=>{
      await native(ctx,['until=connected:true,scoped:true,done_cards:1',...add(1357),'text='+prompt,
        'until=submit:true',submit,'until=busy:true,working_cards:1',mac?'native=close':'key=ctrl-q'],
        null,{project});
      release.resolve();
      assert.equal(runs.length,1);
      const [draft]=drafts(c);
      assert.equal(draft.text,prompt);
      assert.equal(draft.receipt.key,creates[0]);
      assert.equal(draft.receipt.run_key,runs[0].key);
      assert.ok(runs[0].key && runs[0].key!==creates[0]);
      const made=(await snapshot(c)).tasks.filter(t=>t.topic_id===topic.id && t.id!==task.id);
      assert.equal(made.length,1);
      const id=made[0].id;
      assert.equal((await c.api('tasks/'+id)).status,'running');
      await native(ctx,[...(mac?['until=connected:true,scoped:false','tap=附件测试']:[]),
        'until=connected:true,scoped:true,working_cards:1',...add(970),
        'until=submit:true,prompt:'+prompt.length,submit,'until=form:false,error:false,task_id:'+id],
        null,null);
      assert.deepEqual(creates,[creates[0],creates[0]]);
      assert.deepEqual(runs,[{key:runs[0].key,status:200},{key:runs[0].key,status:200}]);
      assert.deepEqual(lookups,['/v1/operations/'+runs[0].key]);
      const {events}=await c.api('events?task_id='+id+'&after=0');
      assert.equal(events.filter(e=>e.kind==='started').length,1);
      assert.equal(drafts(c).length,0);
    });
  } finally {
    started.resolve();
    release.resolve();
  }
  console.log('PASS runRetry: one task, one started event and the original run receipt.');
}

async function discussion(c) {
  const before=await snapshot(c);
  const prompt='为订单列表增加 CSV 导出，保留筛选条件。';
  const requests=[],cancelled=[],starts=[];
  const request=req=>{
    if(req.method==='DELETE'&&req.url.startsWith('/v1/race-criteria/'))cancelled.push(req.url.split('/').pop());
    if(req.method!=='POST'||!['/v1/race-criteria','/v1/topics/start'].includes(req.url))return;
    const chunks=[];
    req.on('data',chunk=>chunks.push(chunk));
    req.on('end',()=> (req.url.endsWith('/start')?starts:requests).push(JSON.parse(Buffer.concat(chunks))));
  };
  const feedback='全部匹配订单\n空列表仅表头';
  const saved=()=>drafts(c).find(d=>d.text===prompt).discussion;
  await through(c,{request},ctx=>native(ctx,[
    ...select(before).split(' '),'key=tab','text='+prompt,'until=submit:true',
    'tap=竞赛','until=racing:true,roster:2,submit:true','tap=先讨论验收',
    'button=发送','until=busy:false,error:false,criteria_count:0','discussion-question',
    'text=hold','key=enter','until=criteria_pending:true','button=停止','discussion-thinking',
    'tap=停止','until=busy:false,criteria_pending:false','wait=400','probe=cancelled',
    'key=cmd-a','text=全部匹配订单','key=shift-enter','text=空列表仅表头',
    'wait=550','probe=multiline','discussion-multiline','key=enter',
    'until=busy:false,criteria_count:2,error:false','discussion-standards',
    'key=enter',submit,'wait=350','expect=form:true,criteria_count:2,busy:false','probe=empty',
    'text=中文兼容','tap=编辑','button=继续讨论','tap=继续讨论','button=发送',
    'tap=发送','until=busy:false,criteria_count:3,error:false','discussion-updated',
    'tap=确认并开赛','until=form:false,busy:false,error:false','discussion-started',
  ],async step=>{
    if(step==='cancelled'){
      await c.until(()=>cancelled.length===1);
      assert.equal(cancelled[0],requests[1].request_id);
      assert.equal(saved().feedback,'hold');
    }else if(step==='multiline'){
      assert.equal(requests.length,2);
      assert.equal(saved().feedback,feedback);
    }else if(step==='empty'){
      assert.equal(requests.length,3);
      assert.equal(starts.length,0);
    }
  }));
  assert.deepEqual(requests.map(r=>r.feedback),['','hold',feedback,'中文兼容']);
  assert.deepEqual(requests.map(r=>r.history.length),[0,1,1,2]);
  assert.equal(requests[3].history[1].user,feedback);
  assert.equal(starts.length,1);
  assert.deepEqual(starts[0].race.acceptance.criteria.map(row=>row.title),['筛选范围','空列表','中文兼容']);
  const after=await c.until(async()=>{
    const b=await snapshot(c);
    return b.topics.find(t=>!before.topics.some(old=>old.id===t.id));
  });
  assert.equal(after.races[0].acceptance.total,3);
  assert.equal(after.races[0].roots.length,2);
  assert.equal(drafts(c).length,0);
}

async function duringUpload(c, mode) {
  const race = mode==='raceUpload', retry = mode==='uploadRetry';
  const {project,topic,task}=await singleTopic(c);
  const file=path.join(c.dir,'检查.md');
  fs.writeFileSync(file,'# 验证上传');
  const release=Promise.withResolvers(), writes=[];
  let uploads=0;
  const reply=async (req,status)=>{
    if(req.method!=='POST')return;
    if(req.url==='/v1/attachments'){
      uploads++;
      if(retry && uploads===1)return true;
      await release.promise;
    } else if(req.url==='/v1/tasks'||req.url.endsWith('/run')||req.url.endsWith('/races')){
      writes.push([req.url,status]);
    }
  };
  const locked='expect=busy:true,form:true,teams:false,racing:'+race+',staged:1,prompt:4';
  // The centered Linux dialog moves when attachments or race participants appear.
  const toggle=y=>mac?'tap=竞赛':'click=944,'+y;
  const empty=toggle(517), attached=toggle(579), attachedRace=toggle(530);
  const steps=[
    'until=connected:true,scoped:true,done_cards:1',mac?'tap=新建会话':'click=1357,205',
    'until=form_kind:Task','text=并发回归',...(race?[empty,'until=racing:true']:[]),
    ...(race ? ['wait=280','race-upload-ready'] : []),
    'drop=654,'+(race ? 323 : 406)+','+file,'until=staged:1,submit:true',submit,
    ...(retry ? ['until=busy:false,error:true,staged:1,uploaded:false,submit:true',
      attached,'until=racing:true',attachedRace,'until=racing:false,submit:true',submit]:[]),
    'until=busy:true',...(mac?['button=上传附件…','native=ax:focus:竞赛','native=ax:focused:竞赛',
      'key=space',locked,'tap=协作',locked]:[]),race?attachedRace:attached,locked,submit,locked,'mark=release',
    'until=busy:false,error:false,form:false,session:'+(!race),
  ];
  try {
    await through(c,{reply},ctx=>native(ctx,steps,step=>{
      if(step==='release')release.resolve();
    },{project}));
  } finally {
    release.resolve();
  }
  assert.equal(uploads,retry?2:1);
  const after=await snapshot(c);
  const made=after.tasks.filter(t=>t.topic_id===topic.id && t.id!==task.id);
  assert.equal(made.length,race?2:1);
  assert.deepEqual(writes,race ? [['/v1/topics/'+topic.id+'/races',200]] :
    [['/v1/tasks',200],['/v1/tasks/'+made[0].id+'/run',200]]);
  for(const row of made){
    const detail=await c.api('tasks/'+row.id);
    assert.notEqual(detail.status,'queued');
    assert.ok(detail.prompt.includes('并发回归'));
  }
  assert.equal(drafts(c).length,0);
  console.log('PASS',mode,{uploads,tasks:made.length,runs:writes.filter(([url])=>url.endsWith('/run')).length});
}

function trayFiles(c){
  const make=(name,value)=>{
    const file=path.join(c.dir,name);
    fs.writeFileSync(file,value);
    return file;
  };
  return [
    path.join(c.root,'assets/desktop/cala.png'),
    make('退款流程设计稿_01.md','# 退款流程\n\n1. 核对金额\n2. 确认退款'),
    make('退款流程设计稿_02.md','# 退款流程\n\n1. 核对订单\n2. 联系商家'),
    make('订单预览.html','<!doctype html><style>body{margin:0}h1{margin:0;padding:24px;color:white;background:#314d80}p{padding:20px;color:#1d6e4f;font-size:22px}</style><h1>订单详情</h1><p>退款已完成</p>'),
    path.join(c.root,'README.md'),
    make('订单.csv','编号,金额\n011,10.99\n012,12.99'),
    make('金额.rs','const TOTAL: u32 = 240;\n'),
    path.join(c.root,'assets/desktop/setup/cove-day.png')
  ];
}
async function files(c){
  const paths=trayFiles(c);
  const add=(f)=>'drop=638,394,'+f;
  const ninth=path.join(c.root,'Cargo.toml');
  const before=await snapshot(c);
  const samples = await native(c,[...select(before).split(' '),'key=tab','wait=180','text=整理退款',...paths.slice(0,3).map(add),'wait=90',
    'move=5,3','wait=680','expect=staged:3,tray_x:0,submit:true','topic-attachments',
    ...paths.slice(3).map(add),'wait=90','move=5,3','wait=800','expect=staged:8,tray_end:true,error:false',
    'topic-tray',add(ninth),'wait=370','expect=staged:8,error:true','tap=移除~金额.rs',
    'move=5,3','wait=410','wait=440','expect=staged:7,error:false','topic-tray-next',
    'key=space','wait=390','expect=staged:6,error:false,tray_x:-256','probe=wide','resize=320,650','wait=740','probe=small','expect=tray_x:-256','topic-tray-narrow',
    'scroll-x=-5,180,250,45','wait=450','expect=tray_end:true','move=5,3','wait=230','topic-tray-narrow-end',
    'resize=1440,868','wait=600']);
  assert.deepEqual(samples.wide.traySize,[456,112]);
  const [width,tile] = samples.small.traySize;
  assert(tile>0 && tile<112);
  assert(Math.abs(2*tile+8-width)<1, 'two tiles and their gap must fit');
  console.log('Tile sizes',samples.wide.traySize,samples.small.traySize);
  fs.unlinkSync(paths[2]);
  await native(c,[...start.split(' '),'wait=420','expect=staged:6,staged_missing:1,submit:false',
    'topic-file-missing','probe=restore',add(paths[2]),'wait=560','expect=staged:6,staged_missing:0,submit:true','key=escape'],
    async()=>fs.writeFileSync(paths[2],'# 更新退款流程'),null);
  await native(c,[...start.split(' '),'wait=410','expect=prompt:0,staged:0,submit:false','topic-files-cancelled','key=escape']);
  assert.equal((await snapshot(c)).tasks.length,before.tasks.length);
  console.log('Verified eight files, overflow, limit, focused removal and restoring a missing file without creating a task.');
}
module.exports={branchPrompts,trayFiles, longDraft, delayedCreation,first,second};
if(require.main===module)(async()=>{
  const tests={fork,twenty,retry,files,draft,runRetry,storage,destination};
  if(mac)tests.discussion=discussion;
  for(const name of ['pending','pendingRejected','rejected','replaceFile'])tests[name]=c=>branchRetry(c,name);
  for(const name of ['taskUpload','raceUpload','uploadRetry'])tests[name]=c=>duringUpload(c,name);
  for(const key of process.argv.length>2?process.argv.slice(2):Object.keys(tests)){
    await withCore(tests[key]);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

