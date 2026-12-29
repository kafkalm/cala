import {test} from 'node:test';
import {currentLocale,selectLocale} from '../src/i18n/catalog.cjs';
import assert from 'node:assert/strict';
import {workspaceRevision,activitySummary,conversationTurns,approvalActions,responseReceipt,needsReplyStart,transcript,type SessionEvent} from '../src/shared/session/transcript.ts';
const task={id:'task',topic_id:'topic',title:'Fix login',prompt:'Fix login',status:'running',session:{agent:'codex'}};
const events=(frames:any[]):SessionEvent[]=>frames.map((payload,id)=>({id,task_id:'task',kind:'agent.frame',payload}));
const timed=(seconds:number,kind:string,payload={}):SessionEvent=>({
 id:seconds,task_id:task.id,kind,payload,created_at:new Date(seconds*1000).toISOString(),
});
test('only the final reply gets active time, excluding overlapping approvals and retaining work before steering',()=>{
 const rows=transcript([
   timed(0,'started',{prompt:'Fix login'}),timed(1,'turn.started'),
   timed(2,'agent.frame',{method:'item/completed',params:{item:{type:'agentMessage',text:'Checking…'}}}),
   timed(3,'request.pending',{id:'a'}),timed(5,'request.pending',{id:'b'}),
   timed(10,'request.answered',{id:'a'}),timed(21,'request.expired',{id:'b'}),
   timed(22,'request.pending',{id:'c',interaction:{blocking:false}}),
   timed(36,'message.steered',{prompt:'Check logout too'}),
   timed(119,'agent.frame',{method:'item/completed',params:{item:{type:'agentMessage',text:'Done'}}}),
   timed(120,'completed',{summary:'Done'}),
   timed(150,'started',{prompt:'Retry'}),timed(151,'completed',{summary:'Done'}),
 ],task).filter(row=>row.kind==='assistant');
 assert.deepEqual(rows.map(row=>row.execution?.workedMs),[102000,1000]);
 assert.deepEqual(rows.map(row=>row.completionEvent),[120,151]);
 assert.equal(rows[0].sourceEvent,119);
 assert.equal(rows[0].sentAt,new Date(119000).toISOString());
 assert.deepEqual(rows[0].execution?.steps.map(s=>s.kind),['assistant','receipt']);
 assert.deepEqual(rows[1].execution?.steps,[]);
});
test('the disclosure folds one completed turn in order and keeps its files in the chat',()=>{
 const item=(time:number,id:string,type:string,fields:object)=>timed(time,'agent.frame',{
   method:'item/completed',params:{turnId:'t',item:{id,type,...fields}},
 });
 const live=[
   timed(0,'started',{prompt:'Check login'}),
   item(1,'progress','agentMessage',{text:'Reading tests'}),
   timed(2,'agent.frame',{method:'item/started',params:{turnId:'t',item:{id:'a',type:'commandExecution',command:'npm test'}}}),
   timed(3,'message.steered',{prompt:'Also check logout'}),
   item(4,'a','commandExecution',{command:'npm test',aggregatedOutput:'FAIL',exitCode:1}),
   timed(5,'file.opened',{path:'report.md'}),
   item(6,'b','commandExecution',{command:'npm test',aggregatedOutput:'PASS'}),
   item(7,'answer','agentMessage',{text:'Done'}),
 ];
 assert.equal(transcript(live,task).filter(r=>r.kind==='activity').length,2);
 const rows=transcript([...live,timed(8,'completed',{summary:'Done'})],task);
 assert.deepEqual(rows.map(r=>r.kind),['user','user','file','assistant']);
 const execution=rows.at(-1)!.execution!;
 assert.equal(execution.startedAt,live[0].created_at);
 assert.equal(execution.finishedAt,new Date(8000).toISOString());
 assert.deepEqual(execution.steps.map(s=>s.text),['Reading tests','FAIL','','PASS']);
 assert.equal(execution.steps[1].status,'failed');
 assert.equal(execution.steps[1].sourceEvent,4);
 assert.deepEqual(conversationTurns(rows).map(t=>t.answer),['','Done']);
});
test('a completed turn stays folded from the summary through every earlier page',()=>{
 const message=(id:number,text:string)=>timed(id,'agent.frame',{
   method:'item/completed',params:{turnId:'t',item:{type:'agentMessage',id:String(id),text}},
 });
 const events=[
   timed(1,'started',{prompt:'Check login'}),
   message(2,'Reading tests'),
   timed(3,'agent.frame',{method:'item/completed',params:{item:{type:'commandExecution',command:'npm test'}}}),
   message(4,'Done'),
   timed(5,'completed',{summary:'Done'}),
 ];
 const summary=transcript(events.slice(-1),task,true);
 const partial=transcript(events.slice(1),task,true);
 const full=transcript(events,task);
 const answer=full.at(-1)!;
 for(const rows of [summary,partial]){
   assert.deepEqual(rows.map(row=>[row.id,row.text]),[[answer.id,'Done']]);
   assert.ok(rows[0].execution);
   assert.equal(rows[0].execution.workedMs,undefined);
 }
 assert.deepEqual(partial[0].execution?.steps.map(step=>step.kind),['assistant','activity']);
 assert.equal(answer.execution?.workedMs,4000);
 assert.deepEqual(transcript(events.slice(1,3),task,true).map(row=>row.kind),['assistant','activity']);
});

test('incomplete history and interrupted runs do not lend timestamps to another reply',()=>{
 const rows=transcript([
   timed(1,'completed',{summary:'Partial history'}),
   timed(2,'started',{prompt:'Fix login'}),timed(4,'request.pending',{id:'a'}),timed(10,'interrupted'),
   timed(11,'turn.started'),timed(15,'completed',{summary:'Fixed'}),
   timed(16,'started',{prompt:'Verify'}),timed(18,'failed'),
   timed(20,'completed',{summary:'No start'}),
 ],task);
 assert.equal(rows.find(row=>row.status==='interrupted'&&row.interruptedMs!==undefined)?.interruptedMs,2000);
 assert.deepEqual(rows.filter(row=>row.kind==='assistant').map(row=>row.execution?.workedMs),[undefined,4000,undefined]);
});
test('user messages retain their individual Core send times and original Markdown',()=>{
 const times=['2026-12-16T13:07:00.230Z','2026-12-16T13:08:20.401Z'];
 const prompt='**Fix**\n\n`login`';
 const rows=transcript(['started','message.steered'].map((kind,id)=>({id,task_id:task.id,kind,payload:{prompt},created_at:times[id]})),task);
 assert.deepEqual(rows.map(row=>row.sentAt),times);
 assert.deepEqual(rows.map(row=>row.text),[prompt,prompt]);
 assert.equal(transcript([],task)[0].sentAt,undefined);
});
test('turn navigation pairs each prompt with its last reply, including partial history and steering',()=>{
 const items=conversationTurns([
   {id:'0',kind:'assistant',text:'End of an earlier turn'},
   {id:'1',kind:'user',text:'Check this'},
   {id:'2',kind:'assistant',text:'Looking'},
   {id:'3',kind:'activity',text:'Tool output'},
   {id:'4',kind:'assistant',text:'Done'},
   {id:'5',kind:'user',text:'Check this'},
   {id:'6',kind:'user',text:'',attachments:[{name:'log.txt',path:'/tmp/log.txt'}]},
   {id:'7',kind:'assistant',text:'Reading…'},
 ]);
 assert.deepEqual(items,[
   {id:'1',question:'Check this',answer:'Done'},
   {id:'5',question:'Check this',answer:''},
   {id:'6',question:'log.txt',answer:'Reading…'},
 ]);
});
test('only trailing Core attachment references become filenames in user messages',()=>{
 const first='/Cala data/attachments/'+'a'.repeat(64)+'/简报 [1].txt';
 const second='D:\\data\\attachments\\'+'b'.repeat(64)+'\\final #2.pdf';
 const text='Review this example:\nCala attachment: '+first+'\nend of example';
 const prompt=text+'\nCala attachment: '+first+'\nCala attachment: '+second;
 const files=[{path:first,name:'简报 [1].txt'},{path:second,name:'final #2.pdf'}];
 for(const caption of ['','  \n ']){
   const [row]=transcript([],{...task,prompt:caption+'\nCala attachment: '+first+'\nCala attachment: '+second});
   assert.equal(row.text,'');
   assert.deepEqual(row.attachments,files);
 }
 for(const kind of ['started','message.steered','fallback']){
   const [row]=transcript(kind==='fallback'?[]:[{id:1,kind,task_id:task.id,payload:{prompt}}],{...task,prompt});
   assert.equal(row.text,text);
   assert.deepEqual(row.attachments,files);
 }
 const literal='Example\nCala attachment: /data/attachments/hash/report.md';
 assert.equal(transcript([],{...task,prompt:literal})[0].text,literal);
 const [_,answer]=transcript(events([{method:'item/completed',params:{item:{type:'agentMessage',text:prompt}}}]),task);
 assert.equal(answer.text,prompt);
});
test('approval choices and receipts keep rule scopes and localize standard actions',()=>{
 const locale=currentLocale();
 try{
  selectLocale('zh-CN');
  const request={kind:'approval' as const,detail:{},actions:[
   {id:'accept',label:'Allow once'},{id:'acceptForSession',label:'Allow for session'},
   {id:'decision:2',label:'Always allow · git status'},{id:'decline',label:'Decline'},
   {id:'cancel',label:'Cancel'},
  ]};
  assert.deepEqual(approvalActions(request,true).map(a=>a.label),['允许一次','本次会话允许','始终允许 · git status','拒绝']);
  assert.equal(responseReceipt(request,{kind:'approval',action_id:'accept'}).text,'允许一次');
 }finally{selectLocale(locale)}
});

test('approval keeps an exit when Stop or an explicit refusal is missing',()=>{
 const request={kind:'approval' as const,detail:{},actions:['accept','decline','cancel'].map(id=>({id,label:id}))};
 assert.deepEqual(approvalActions(request,true).map(a=>a.id),['accept','decline']);
 assert.deepEqual(approvalActions(request,false).map(a=>a.id),['accept','decline','cancel']);
 const limited={...request,actions:request.actions.filter(a=>a.id!=='decline')};
 assert.deepEqual(approvalActions(limited,true).map(a=>a.id),['accept','cancel']);
});
test('mobile ACP decisions preserve the original option IDs and provider order',()=>{
 const options=[{optionId:'a',kind:'reject_once'},{optionId:'b',kind:'allow_once'}];
 const actions=['option:a','option:b','cancel'].map(id=>({id,label:id}));
 const buttons=approvalActions({kind:'approval',detail:{options},actions},true);
 assert.deepEqual(buttons.map(a=>[a.id,a.decision]),[['option:a','decline'],['option:b','accept']]);
});
test('explicit decisions stay in order on mobile, including provider Cancel',()=>{
 const availableDecisions=['cancel','acceptForSession','accept','decline'];
 const request={kind:'approval' as const,detail:{availableDecisions},actions:availableDecisions.map(id=>({id,label:id}))};
 assert.deepEqual(approvalActions(request,true).map(a=>a.id),availableDecisions);
 assert.equal(responseReceipt(request,{kind:'approval',action_id:'cancel'}).status,'cancelled');
 assert.equal(responseReceipt(request,{kind:'approval',action_id:'decline'}).status,'declined');
});
test('remembered ACP decisions retain the scope and result in the receipt',()=>{
 const options=[{optionId:'a',kind:'allow_always'},{optionId:'b',kind:'reject_always'}];
 const actions=[{id:'option:a',label:'Always allow builds'},{id:'option:b',label:'Never allow builds'}];
 const request={kind:'approval' as const,detail:{options},actions};
 assert.deepEqual(approvalActions(request,true).map(a=>a.id),['option:a','option:b']);
 assert.deepEqual(responseReceipt(request,{kind:'approval',action_id:'option:a'}),{status:'allowed',text:'Always allow builds'});
 assert.deepEqual(responseReceipt(request,{kind:'approval',action_id:'option:b'}),{status:'declined',text:'Never allow builds'});
});
test('Codex streaming updates the same message/tool and preserves output',()=>{
 const rows=transcript(events([
  {method:'item/started',params:{turnId:'t',item:{id:'cmd',type:'commandExecution',command:'pnpm test'}}},
  {method:'item/commandExecution/outputDelta',params:{turnId:'t',itemId:'cmd',delta:'PASS'}},
  {method:'item/completed',params:{turnId:'t',item:{id:'cmd',type:'commandExecution',command:'pnpm test',exitCode:0}}},
  {method:'item/agentMessage/delta',params:{turnId:'t',itemId:'a',delta:'Fixed'}},
  {method:'item/completed',params:{turnId:'t',item:{id:'a',type:'agentMessage',text:'Fixed login.'}}},
 ]),task);
 assert.equal(rows.filter(r=>r.kind==='activity').length,1);assert.equal(rows.find(r=>r.kind==='activity')?.text,'PASS');
 assert.equal(rows.find(r=>r.kind==='activity')?.status,'completed');assert.deepEqual(rows.filter(r=>r.kind==='assistant').map(r=>r.text),['Fixed login.']);
});
test('Structured plans, patches, MCP images and approval receipts survive history replay',()=>{
 const list=events([
  {method:'turn/plan/updated',params:{turnId:'t',plan:[{step:'Test',status:'in_progress'}]}},
  {method:'turn/diff/updated',params:{turnId:'t',diff:'diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-old\n+new'}},
  {method:'item/completed',params:{turnId:'t',item:{id:'shot',type:'mcpToolCall',tool:'screenshot',result:{content:[{type:'image',mimeType:'image/png',data:'abc'}]}}}},
 ]);
 list.push({id:4,task_id:'task',kind:'request.pending',payload:{id:'r',interaction:{kind:'approval',actions:[{id:'a0',label:'Allow once'}]}}},{id:5,task_id:'task',kind:'request.answered',payload:{id:'r',reply:{kind:'approval',action_id:'a0'}}});
 const rows=transcript(list,task);assert.equal(rows.find(r=>r.kind==='plan')?.steps?.[0].step,'Test');assert.equal(rows.find(r=>r.kind==='diff')?.files?.[0].path,'a.ts');assert.equal(rows.find(r=>r.kind==='image')?.src,'data:image/png;base64,abc');assert.equal(rows.find(r=>r.kind==='receipt')?.text,'Allow Once');
});
test('Claude renders tool output, edits and final message without duplicate streamed text',()=>{
 const wrap=(event:any)=>({method:'claude/event',params:{turnId:'t',event}});
 const rows=transcript(events([
  wrap({type:'stream_event',event:{delta:{type:'text_delta',text:'Checking'}}}),
  wrap({type:'assistant',message:{id:'a',content:[{type:'text',text:'Checking login.'},{type:'tool_use',id:'bash',name:'Bash',input:{command:'pnpm test'}},{type:'tool_use',id:'edit',name:'Edit',input:{file_path:'a.ts',old_string:'old',new_string:'new'}}]}}),
  wrap({type:'user',message:{content:[{type:'tool_result',tool_use_id:'bash',content:'PASS',is_error:false}]}}),
 ]),task);
 assert.equal(rows.filter(r=>r.kind==='assistant').length,1);assert.equal(rows.find(r=>r.id==='bash')?.text,'PASS');assert.equal(rows.find(r=>r.kind==='diff')?.files?.[0].diff,'-old\n+new');
});
test('ACP updates a tool in place and failure ends live indicators',()=>{
 const rows=transcript([...events([{method:'acp/event',params:{event:{params:{update:{sessionUpdate:'tool_call',toolCallId:'a',title:'Search',status:'in_progress'}}}}}]),{id:2,task_id:'task',kind:'failed',payload:{error:'Offline'}}],task);
 assert.equal(rows.at(-1)?.status,'failed');assert.equal(rows.find(r=>r.id==='a')?.status,'failed');
});
test('Turn patch replaces per-item patches without duplicate changes',()=>{
 const rows=transcript(events([
  {method:'item/completed',params:{turnId:'t',item:{id:'edit',type:'fileChange',changes:[{path:'a.ts',diff:'-old\n+new'}]}}},
  {method:'turn/diff/updated',params:{turnId:'t',diff:'diff --git a/a.ts b/a.ts\n-old\n+new'}},
  {method:'item/completed',params:{turnId:'t',item:{id:'edit',type:'fileChange',changes:[{path:'a.ts',diff:'-old\n+new'}]}}}
 ]),task);assert.equal(rows.filter(r=>r.kind==='diff').length,1);assert.equal(rows.filter(r=>r.kind==='activity').length,0);
});
test('Normalized question replies replay option labels and custom text without agent branching',()=>{
 const list:SessionEvent[]=[{id:1,task_id:'task',kind:'request.pending',payload:{id:'r',interaction:{kind:'question',questions:[{id:'q0',options:[{id:'o0',label:'Desktop'},{id:'o1',label:'Web'}]}]}}},{id:2,task_id:'task',kind:'request.answered',payload:{id:'r',reply:{kind:'question',answers:[{question_id:'q0',option_ids:['o0','o1'],text:'Mobile too'}]}}}];
 const receipt=transcript(list,task).find(r=>r.kind==='receipt');assert.equal(receipt?.text,'Desktop, Web, Mobile too');assert.equal(receipt?.status,'answered');
});

test('Private answers produce a receipt without displaying answer data',()=>{
 const receipt=transcript([{id:1,task_id:'task',kind:'request.answered',payload:{id:'r',reply:null}}],task).find(entry=>entry.kind==='receipt')!;
 assert.equal(receipt.text,'');assert.equal(receipt.status,'answered');
});

test('browser and PDF events retain executable URL and original file path',()=>{const rows=transcript([{id:101,task_id:'task',kind:'browser.opened',payload:{url:'http://localhost:3000/report',title:'Report'}},{id:102,task_id:'task',kind:'file.opened',payload:{path:'report.pdf',mime_type:'application/pdf'}}],task);assert.equal(rows.find(r=>r.kind==='browser')?.text,'http://localhost:3000/report');assert.equal(rows.find(r=>r.kind==='file')?.path,'report.pdf')});

test('transcript rows retain the Core event id used to restore a reading position',()=>{
  const entries=transcript([{id:73,task_id:task.id,kind:'started',payload:{prompt:'hello'}}],task);
  assert.equal(entries.find(row=>row.text==='hello')?.sourceEvent,73);
});
test('Provider quota wait resolves without replaying or replacing agent output',()=>{
 const rows=transcript([
  {id:1,task_id:'task',kind:'provider.quota_wait',payload:{retry_at:1800000000}},
  {id:2,task_id:'task',kind:'provider.quota_resumed',payload:{resumed:true}},
  {id:3,task_id:'task',kind:'provider.account_switched',payload:{account:'work',account_name:'Work'}},
 ],task);
 const waits=rows.filter(r=>r.text.startsWith('Waiting for quota'));
 assert.equal(waits.length,1);
 assert.equal(waits[0].status,'completed');
 assert.ok(rows.some(r=>r.text==='Account switched: Work'));
 assert.equal(rows.filter(r=>r.kind==='assistant').length,0);
});

test('a local image uses the complete agent reply even when the last delta has identical Markdown',()=>{
 const text='![result](/tmp/result.png)';
 const frames=events([
   {method:'item/agentMessage/delta',params:{turnId:'t',itemId:'a',delta:text}},
   {method:'item/completed',params:{turnId:'t',item:{id:'a',type:'agentMessage',text}}},
 ]);
 assert.equal(transcript(frames.slice(0,1),task).at(-1)?.imageEvent,null);
 assert.equal(transcript(frames,task).at(-1)?.imageEvent,frames[1].id);
});

test('a streamed image uses the same completed reply before and after history backfill',()=>{
 const text='![gv](sandbox:/tmp/gv.png)';
 const chunks=events([text.slice(0,10),text.slice(10)].map(part=>({
   method:'acp/event',params:{turnId:'t',event:{params:{update:{sessionUpdate:'agent_message_chunk',content:{text:part}}}}}
 })));
 const done=timed(3,'completed',{summary:text});
 const pi={...task,status:'completed',session:{agent:'pi'}};
 assert.equal(transcript(chunks,pi).at(-1)?.imageEvent,null);
 for(const page of [[done],[...chunks,done]]){
   const rows=transcript(page,pi,page.length===1).filter(row=>row.kind==='assistant');
   assert.equal(rows.length,1);
   assert.equal(rows[0].text,text);
   assert.equal(rows[0].imageEvent,done.id);
 }
});

test('a steer that overtakes a final answer keeps the cut-off text before its echo, even after folding',()=>{
 const frame=(at:number,method:string,params:object)=>timed(at,'agent.frame',{method,params:{turnId:'t',...params}});
 const item={type:'agentMessage',id:'first',phase:'final_answer',text:''};
 const echo={type:'userMessage',id:'follow',content:[{type:'text',text:'Why?'}]};
 const chunks=Array.from({length:174},(_,i)=>frame(4+i,'item/agentMessage/delta',{itemId:'first',delta:String(i)}));
 const history=[
   timed(0,'started',{prompt:'When?'}),
   timed(1,'message.steered',{turn_id:'t',prompt:'Why?'}),
   frame(2,'item/started',{item}),...chunks,
   frame(180,'item/started',{item:echo}),frame(181,'item/completed',{item:echo}),
   frame(182,'item/completed',{item:{...item,id:'next',text:'Because…'}}),
 ];
 const text=chunks.map(row=>row.payload.params.delta).join('');
 const tail=history.slice(-100);
 assert.ok(needsReplyStart(tail));
 assert.ok(!needsReplyStart(history.slice(2)));
 assert.ok(!needsReplyStart([...chunks,frame(178,'item/completed',{item:{...item,text}}),...history.slice(-3)]));
 for(const page of [history,[...history,timed(183,'completed',{summary:'Because…'})]]){
   const rows=transcript(page,task,true);
   assert.deepEqual(rows.map(row=>row.text),['When?',text,'Why?','Because…']);
   assert.equal(rows[2].sourceEvent,1);
   assert.deepEqual(conversationTurns(rows).map(t=>t.answer),[text,'Because…']);
   assert.deepEqual(rows.at(-1)?.execution?.steps??[],[]);
 }
});

test('a page inside a Codex visualization never renders its HTML tail as prose',()=>{
 const start={method:'item/started',params:{turnId:'t',item:{type:'agentMessage',id:'a',text:''}}};
 const opening='```visualize Card\n<style>\n';
 const tail='#tg .menu {display:none}\n</style>\n```';
 const delta=(delta:string)=>({method:'item/agentMessage/delta',params:{turnId:'t',itemId:'a',delta}});
 const history=events([start,delta(opening),delta(tail),
   {method:'item/completed',params:{turnId:'t',item:{...start.params.item,text:opening+tail}}}]);
 const replies=(page:SessionEvent[])=>transcript(page,task,true).filter(row=>row.kind==='assistant').map(row=>row.text);
 assert.deepEqual(replies(history.slice(2,3)),[]);
 assert.deepEqual(replies(history.slice(2)),[opening+tail]);
 assert.deepEqual(replies(history.slice(0,2)),[opening]);
 assert.deepEqual(replies(history.slice(0,3)),[opening+tail]);
});

test('interleaved streams update in place and keep the latest event for scroll restoration',()=>{
 const delta=(itemId:string,delta:string)=>({method:'item/agentMessage/delta',params:{turnId:'t',itemId,delta}});
 const list=events([delta('first','A'),delta('second','B'),delta('first','C')]);
 list.push({...list[0],id:3,task_id:'other'});
 const rows=transcript(list,task).filter(row=>row.kind==='assistant');
 assert.deepEqual(rows.map(row=>[row.text,row.sourceEvent]),[['AC',2],['B',1]]);
});

test('a page starting inside a long ACP reply contains one final answer and no unrelated prompt',()=>{
  const chunks = Array.from({length:150},(_,i)=>timed(10+i,'agent.frame',{
    method:'acp/event',params:{turnId:'second',event:{params:{update:{sessionUpdate:'agent_message_chunk',content:{text:'x'}}}}},
  }));
  const answer='x'.repeat(150);
  const history=[
    timed(1,'started',{prompt:'Original question'}),timed(2,'completed',{summary:'First answer'}),
    timed(3,'started',{prompt:'New question'}), ...chunks,
    timed(170,'agent.frame',{method:'item/completed',params:{turnId:'second',item:{type:'agentMessage',text:answer}}}),
    timed(171,'agent.frame',{method:'turn/completed',params:{turn:{id:'second'}}}),
    timed(172,'completed',{summary:answer}),
  ];
  const tail=transcript(history.slice(-100),task,true);
  assert.deepEqual(tail.map(row=>row.text),[answer]);
  assert.deepEqual(conversationTurns(tail),[]);
  assert.deepEqual(conversationTurns(transcript(history,task)).map(t=>[t.question,t.answer]),[
    ['Original question','First answer'],['New question',answer],
  ]);
});

test('live tool time excludes approval waits and stops on completion',()=>{
 const history=[
   timed(1,'started',{prompt:'Check'}),
   timed(2,'request.pending',{id:'r'}),
   timed(7,'request.answered',{id:'r'}),
   timed(8,'agent.frame',{method:'item/started',params:{item:{id:'cmd',type:'commandExecution',command:'npm test'}}}),
 ];
 assert.equal(transcript(history,task).at(-1)?.workingSince,6000);
 assert.equal(transcript(history,{...task,status:'needs_input'}).at(-1)?.workingSince,undefined);
 const reply=transcript([...history,timed(10,'completed',{summary:'Done'})],task).at(-1);
 assert.equal(reply?.execution?.workedMs,4000);
 assert.equal(reply?.execution?.steps.at(-1)?.workingSince,undefined);
});

test('only applied configuration changes appear, including on a partial history page',()=>{
 const first={agent:'codex',model:'first',reasoning_effort:'high',permission_mode:'ask_for_approval'};
 const second={...first,model:'second'};
 const selected=timed(1,'session.config_selected',second);
 const ready=timed(2,'session.ready',{previous_configuration:first,configuration:second});
 const changes=(events:SessionEvent[])=>transcript(events,task,true).filter(row=>row.kind==='change');
 assert.deepEqual(changes([selected]),[]);
 assert.deepEqual(changes([ready]).map(row=>row.change),[{from:first,to:second}]);
 assert.deepEqual(changes([timed(0,'session.ready',{configuration:first}),selected,
   timed(2,'session.ready',{configuration:first})]),[]);
 const history=[selected,ready,timed(3,'started',{prompt:'test'}),timed(4,'completed',{summary:'ok'})];
 assert.deepEqual(transcript(history,task).map(row=>row.kind),['change','user','assistant']);
});

test('only the in-progress turn hides the assistant footer, including while awaiting input',()=>{
 const history=[timed(1,'started',{prompt:'Q'}),timed(2,'completed',{summary:'First'}),
  timed(3,'started',{prompt:'Next'}),timed(4,'agent.frame',{method:'item/agentMessage/delta',
    params:{turnId:'turn2',itemId:'msg',delta:'Second'}})];
 for(const status of ['running','waiting_for_approval','needs_input']){
   const replies=transcript(history,{...task,status}).filter(row=>row.kind==='assistant');
   assert.deepEqual(replies.map(row=>!!row.pendingReply),[false,true]);
 }
 for(const kind of ['completed','failed','interrupted']){
   const rows=transcript([...history,timed(5,kind)],task);
   assert.ok(!rows.some(row=>row.pendingReply));
 }
});

test('a command keeps full output behind a short action label',()=>{
 const command='/bin/zsh -lc "cat /src/component.tsx"';
 const item={id:'read',type:'commandExecution',command,commandActions:[{type:'read',name:'component.tsx'}]};
 const tool=transcript(events([
   {method:'item/started',params:{item}},
   {method:'item/completed',params:{item:{...item,aggregatedOutput:'file contents'}}},
 ]),task).find(row=>row.kind==='activity')!;
 assert.equal(tool.title,'Read component.tsx');
 assert.equal(tool.command,command);
 assert.equal(tool.text,'file contents');
});

test('Pi keeps tool order and removes recovered retries, including on legacy completion',()=>{
  const frame=(update:object)=>({method:'acp/event',params:{turnId:'pi',event:{params:{update}}}});
  const message=(text:string,pi={})=>frame({sessionUpdate:'agent_message_chunk',content:{text},_meta:{pi}});
  const retry=(phase:string,attempt:number)=>frame({sessionUpdate:'session_info_update',_meta:{pi:{
    event:'auto_retry',phase,attempt,maxAttempts:3,error:'429',success:phase==='end',
  }}});
  const piTask={...task,session:{agent:'pi'}};
  const list=events([message('Checking'),retry('start',1),message('429',{notice:'auto_retry'}),retry('start',2)]);
  assert.deepEqual(transcript(list,piTask).slice(1).map(r=>[r.kind,r.text]),[['assistant','Checking'],['activity','429']]);
  list.push(...events([retry('end',2),frame({sessionUpdate:'tool_call',toolCallId:'read',title:'Read'}),
    message('Do'),message('ne')]).map(e=>({...e,id:e.id+4})));
  assert.deepEqual(transcript(list,piTask).slice(1).map(r=>r.text),['Checking','','Done']);
  for(const summary of ['Checking429Done','Done']){
    const rows=transcript([timed(0,'started',{prompt:'Check'}),...list,timed(10,'agent.frame',{
      method:'item/completed',params:{turnId:'pi',item:{type:'agentMessage',text:summary}},
    }),timed(11,'completed',{summary})],{...piTask,status:'completed'});
    assert.deepEqual(rows.map(r=>r.text),['Check','Done']);
    assert.deepEqual(rows.at(-1)?.execution?.steps.map(r=>r.text),['Checking','']);
  }
});
test('ACP edits merge adjacent matching snapshots and count only net changes',()=>{
 const edit=(toolCallId:string,oldText:string,newText:string)=>['in_progress','completed'].map((status,i)=>({
   method:'acp/event',params:{event:{params:{update:{sessionUpdate:i?'tool_call_update':'tool_call',toolCallId,status,title:'File a.ts',
     content:i?[{type:'diff',path:'a.ts',oldText,newText}]:[]}}}}
 }));
 const rows=transcript(events([...edit('a','same\na\n','same\nb\n'),...edit('b','same\nb\n','same\nc\n'),...edit('c','other\n','new\n')]),task);
 assert.deepEqual(rows.map(r=>r.kind),['user','diff','diff']);
 assert.match(rows[1].files![0].diff,/@@ -1,2 \+1,2 @@\n same\n-a\n\+c\n/);
});

test('Codex async questions preserve structured options until the user steers or the turn ends',()=>{
 const item={id:'q',type:'agentMessage',delivery:'async',text:'Rename?\n- Yes\n- No',questions:[{title:'Rename?',options:['Yes','No']},{title:'Name?'}]};
 const live=[timed(0,'started'),timed(1,'agent.frame',{method:'item/completed',params:{turnId:'t',item}})];
 const ask=transcript(live,task).at(-1)!.question!;
 assert.equal(ask.turn,'t');
 assert.deepEqual(ask.interaction.questions[0].options.map(o=>o.label),['Yes','No']);
 assert.equal(ask.interaction.questions[1].mode,'text');
 for(const end of [timed(2,'message.steered',{prompt:'Yes'}),timed(2,'completed'),timed(2,'interrupted')]){
   assert.ok(!transcript([...live,end],task).some(row=>row.question));
 }
});

test('completed edits move under the final answer, preferring the whole turn patch',()=>{
 const edit=timed(1,'agent.frame',{method:'item/completed',params:{turnId:'t',item:{id:'edit',type:'fileChange',changes:[{path:'a.ts',diff:'+draft'}]}}});
 const patch=timed(2,'agent.frame',{method:'turn/diff/updated',params:{turnId:'t',diff:'diff --git a/a.ts b/a.ts\n@@ -1 +1 @@\n-old\n+new'}});
 const rows=transcript([timed(0,'started'),edit,patch,timed(3,'completed',{summary:'Done'})],task);
 assert.deepEqual(rows.map(row=>row.kind),['user','assistant']);
 assert.deepEqual(rows[1].files?.map(file=>file.path),['a.ts']);
 assert.equal(rows[1].execution?.steps.length,1);
 assert.match(rows[1].files![0].diff,/\+new$/);
});

test('generated images update in place and stop on failure or interruption',()=>{
 const task={id:'task',topic_id:'topic',title:'Image',status:'running',session:{agent:'codex'}};
 const image=(n:number,method:string,result?:string)=>timed(n,'agent.frame',{method,params:{item:{id:'i',type:'imageGeneration',result}}});
 const start=image(10,'item/started');
 const [pending]=transcript([start],task);
 assert.equal(pending.status,'running');
 const rows=transcript([start,image(12,'item/completed','png')],task);
 assert.equal(rows.length,1);
 assert.equal(rows[0].id,pending.id);
 assert.equal(rows[0].sentAt,start.created_at);
 assert.equal(rows[0].src,'data:image/png;base64,png');
 assert.equal(rows[0].status,'completed');
 assert.equal(transcript([start,image(11,'item/completed')],task)[0].status,'failed');
 assert.equal(transcript([start,timed(12,'interrupted')],task)[0].status,'interrupted');
});

test('child sessions stay grouped in the turn that created them',()=>{
 const rows=transcript([timed(1,'started',{prompt:'Review'}),timed(2,'session.child',{task_id:'a'}),
 timed(3,'session.child',{task_id:'b'}),timed(4,'completed',{summary:'Reviewed'}),
 timed(5,'started',{prompt:'Verify'}),timed(6,'session.child',{task_id:'c'})],task);
 assert.deepEqual(rows.filter(r=>r.children).map(r=>r.children),[['a','b'],['c']]);
});

test('external history precedes the pending prompt and stays out of live execution',()=>{
 const rows=transcript([
   timed(1,'started',{prompt:'Continue'}),
   timed(2,'session.external',{role:'user',text:'CLI question'}),
   timed(3,'session.external',{role:'assistant',text:'CLI answer'}),
   timed(4,'turn.started'),
 ],task);
 assert.deepEqual(rows.map(r=>r.text),['CLI question','CLI answer','Continue']);
 assert.equal(rows[1].pendingReply,undefined);
 assert.equal(rows[0].imageEvent,undefined);
 assert.equal(rows[1].imageEvent,3);
 assert.deepEqual(conversationTurns(rows).map(t=>t.answer),['CLI answer','']);
});

test('browser completion becomes a timeline headline, including after streaming and replay',()=>{
 const marker='::browser-complete{title="Checked desktop access"}';
 const delta=(delta:string)=>({method:'item/agentMessage/delta',params:{turnId:'t',itemId:'a',delta}});
 const message=(text:string,id='a')=>({method:'item/completed',params:{turnId:'t',item:{type:'agentMessage',id,text}}});
 const chunks=[{...message(''),method:'item/started'},delta('::brow'),delta(marker.slice(6))];
 for(const n of [2,3])assert.deepEqual(transcript(events(chunks.slice(0,n)),task).map(e=>e.kind),['user']);
 const live=transcript(events([...chunks,message(marker)]),{...task,prompt:marker});
 assert.deepEqual(live.map(e=>[e.kind,e.title||e.text]),[['user',marker],['activity','Checked desktop access']]);
 const final=transcript([timed(0,'started'),...events([message(marker),message('Done','b')]),timed(8,'completed',{summary:'Done'})],task).at(-1)!;
 assert.equal(final.text,'Done');
 assert.equal(final.execution?.steps[0].title,'Checked desktop access');
 for(const text of ['Example: '+marker,'```\n'+marker+'\n```','::browser-complete{invalid}']){
   assert.equal(transcript(events([message(text)]),task).at(-1)?.text,text);
 }
 assert.equal(transcript(events([message(marker+'\n\nDone')]),task).at(-1)?.text,'Done');
});

test('collapsed tool runs describe their actions and mixed runs fall back to the latest step',()=>{
 const command=(id:string,type:string)=>({method:'item/completed',params:{item:{id,type:'commandExecution',command:'cat '+id,commandActions:[{type,name:id}]}}});
 const group=(types:string[])=>transcript(events(types.map((type,i)=>command(String(i),type))),task).slice(1);
 assert.equal(activitySummary(group(['read','read'])),'Read 2 files');
 assert.equal(activitySummary(group(['search','search'])),'Ran 2 searches');
 assert.equal(activitySummary(group(Array(17).fill('unknown'))),'Ran 17 commands');
 assert.equal(activitySummary(group(['read','search'])),undefined);
 assert.equal(activitySummary(group(['read','unknown'])),undefined);
 assert.equal(group(['unknown'])[0].title,'Run cat 0');
 assert.equal(activitySummary([...group(['read']),{kind:'activity',text:'',id:'browser'}]),undefined);
});

test('preview revisions survive turn folding and ignore command output and reads',()=>{
 const frames=[
   timed(1,'started',{prompt:'Edit'}),timed(2,'turn.started'),
   timed(3,'agent.frame',{method:'item/completed',params:{item:{id:'shell',type:'commandExecution',command:'touch a.ts'}}}),
   timed(4,'agent.frame',{method:'turn/diff/updated',params:{turnId:'t',diff:'diff --git a/a.ts b/a.ts\n-old\n+new'}}),
   timed(5,'agent.frame',{method:'item/completed',params:{item:{id:'cat',type:'commandExecution',command:'cat a.ts',commandActions:[{type:'read'}]}}}),
   timed(6,'agent.frame',{method:'item/started',params:{item:{id:'build',type:'commandExecution',command:'build'}}}),
   timed(7,'agent.frame',{method:'item/completed',params:{item:{id:'reply',type:'agentMessage',text:'Done'}}}),
 ];
 assert.deepEqual(workspaceRevision(transcript(frames,task)),{edit:4,command:3});
 assert.deepEqual(workspaceRevision(transcript([...frames,timed(8,'completed',{summary:'Done'})],task)),{edit:4,command:6});
});

test('history keeps each reply’s agent across switches, including a partial first turn',()=>{
 const history=[
   timed(1,'completed',{summary:'First'}),
   timed(2,'session.agent_switched',{from:'pi',to:'claude',prompt:'Continue'}),
   timed(3,'session.external',{role:'assistant',text:'Imported'}),
   timed(4,'agent.frame',{method:'item/agentMessage/delta',params:{turnId:'b',itemId:'a',delta:'Second'}}),
   timed(5,'completed',{summary:'Second'}),
   timed(6,'session.agent_switched',{from:'claude',to:'codex'}),
   timed(7,'completed',{summary:'Third'}),
 ];
 const authors=(page:SessionEvent[])=>transcript(page,task,true).filter(row=>row.kind==='assistant').map(row=>row.agent);
 assert.deepEqual(authors(history),['pi','claude','claude','codex']);
 assert.deepEqual(authors(history.slice(2)),['claude','claude','codex']);
 assert.deepEqual(authors([timed(0,'session.ready',{configuration:{agent:'pi'}}),history[0]]),['pi']);
});

test('cancelling manual compaction updates the same row without a task failure',()=>{
  const rows=transcript([
    timed(1,'session.compact',{id:'op',status:'running'}),
    timed(2,'session.compact.turn',{id:'op',turn_id:'native'}),
    timed(3,'session.compact',{id:'op',status:'cancelled'}),
  ],task);
  assert.deepEqual(rows.map(row=>[row.kind,row.text]),[['user',task.prompt],['context','Cancelled']]);
});

test('context commands keep history and update one row per operation',()=>{
  const rows=transcript([
    timed(1,'started',{prompt:'Old'}),timed(2,'completed',{summary:'Done'}),
    timed(3,'session.compact',{id:'op',status:'running'}),
    timed(4,'session.compact',{id:'op',status:'failed',error:'Unavailable'}),
    timed(5,'session.cleared'),timed(6,'started',{prompt:'Next'}),
  ],task);
  assert.deepEqual(rows.filter(row=>row.kind==='context').map(row=>row.sourceEvent),[4,5]);
  assert.equal(rows.find(row=>row.kind==='context')?.text,'Unavailable');
  assert.deepEqual(rows.filter(row=>row.kind==='user').map(row=>row.text),['Old','Next']);
});

test('Codex automation titles come from the matching structured tool result',()=>{
 const automation={id:'Automation_a',title:'跟进店铺人群分析三组卡点'};
 const text='\uE200genui\uE202{"display_automation":{"id":"Automation_a"}}\uE201';
 const rows=transcript(events([
  {method:'item/completed',params:{item:{type:'mcpToolCall',tool:'automations.create',result:{structuredContent:{structuredContent:{automation}}}}}},
  {method:'item/completed',params:{item:{type:'agentMessage',text}}},
 ]),task);
 assert.equal(rows.at(-1)?.automationTitles?.get(automation.id),automation.title);
 assert.equal(rows.at(-1)?.text,text);
});

test('native Codex agents merge activity and wait results separately from Cala children',()=>{
 const item=(n:number,fields:object)=>timed(n,'agent.frame',{method:'item/completed',params:{item:{id:String(n),...fields}}});
 const start={type:'subAgentActivity',kind:'started',agentThreadId:'front',agentPath:'/root/sol_fe_native',model:'gpt-6.2-sol'};
 const call={type:'collabAgentToolCall',status:'completed',receiverThreadIds:['back']};
 const turns=[
  timed(1,'started',{prompt:'review'}),timed(2,'session.child',{task_id:'other'}),
  item(3,start),item(4,{...call,tool:'spawnAgent',prompt:'Review API',agentsStates:{back:{status:'pendingInit'}}}),
  item(5,{...call,tool:'wait',agentsStates:{}}),item(6,{...start,model:null,kind:'interacted'}),
 ];
 const agents=(list:SessionEvent[])=>transcript(list,task).find(row=>row.subagents)!.subagents!;
 assert.deepEqual(agents(turns).map(row=>row.status),['running','running']);
 const done=[...turns,item(7,{...start,kind:'completed',model:null}),
  item(8,{...call,tool:'wait',agentsStates:{back:{status:'errored',message:'missing test'}}}),
  timed(9,'completed',{summary:'Done'})];
 assert.deepEqual(transcript(done,task).map(row=>row.kind),['user','children','subagents','assistant']);
 const [front,back]=agents(done);
 assert.equal(front.name,'sol_fe_native');
 assert.equal(front.model,start.model);
 assert.equal(front.status,'completed');
 assert.equal(back.prompt,'Review API');
 assert.equal(back.status,'failed');
 assert.equal(back.message,'missing test');
});

test('Claude Agent output and background notifications never become the parent answer',()=>{
 const frame=(event:object)=>({method:'claude/event',params:{turnId:'turn',event}});
 const turns=events([
  frame({type:'assistant',message:{content:[{type:'tool_use',id:'a',name:'Agent',input:{description:'Review',subagent_type:'Explore',prompt:'Check API',model:'sonnet'}}]}}),
  frame({type:'stream_event',parent_tool_use_id:'a',event:{delta:{type:'text_delta',text:'child'}}}),
  frame({type:'assistant',parent_tool_use_id:'a',message:{content:[{type:'tool_use',id:'r1',name:'Read',input:{file_path:'src/auth.ts'}}]}}),
  frame({type:'user',tool_use_result:{status:'async_launched',agentId:'claude-sub-1'},message:{content:[{type:'tool_result',tool_use_id:'a',content:'started'}]}}),
 ]);
 const child=(history:SessionEvent[])=>transcript(history,{...task,session:{agent:'claude'}});
 const running=child(turns);
 assert.deepEqual(running.map(row=>row.kind),['user','subagents']);
 assert.equal(running[1].subagents![0].status,'running');
 assert.equal(running[1].subagents![0].role,'Explore');
 assert.equal(running[1].subagents![0].liveNote,'Read auth.ts');
 assert.equal(running[1].subagents![0].message,undefined);
 // Background completion after parent turn finishes updates the original row in place.
 const done=child([
  ...turns,
  timed(5,'completed',{summary:'Launched in background'}),
  timed(6,'agent.frame',frame({type:'system',subtype:'task_notification',tool_use_id:'a',status:'completed',summary:'API OK',usage:{duration_ms:12000}})),
 ]);
 assert.deepEqual(done.map(row=>row.kind),['user','subagents','assistant']);
 assert.equal(done[1].subagentsSettled,true);
 assert.equal(done[1].subagents![0].message,'API OK');
 assert.equal(done[1].subagents![0].liveNote,undefined);
 assert.equal(done[1].subagents![0].status,'completed');
 assert.equal(done[1].subagents![0].durationMs,12000);
 // Resuming the same Claude agentId marks a cross-turn follow-up without copying old prompt/message.
 const resumed=child([
  ...turns,
  timed(5,'completed',{summary:'Done'}),
  timed(6,'agent.frame',frame({type:'system',subtype:'task_notification',tool_use_id:'a',status:'completed',summary:'API OK'})),
  timed(7,'started',{prompt:'Follow up'}),
  timed(8,'agent.frame',frame({type:'assistant',message:{content:[{type:'tool_use',id:'b',name:'Agent',input:{resume:'claude-sub-1',prompt:'Check token refresh'}}]}})),
 ]);
 const groups=resumed.filter(row=>row.kind==='subagents');
 assert.equal(groups.length,2);
 const follow=groups[1].subagents![0];
 assert.equal(follow.continued,true);
 assert.equal(follow.round,2);
 assert.equal(follow.name,'Review');
 assert.equal(follow.model,'sonnet');
 assert.equal(follow.prompt,'Check token refresh');
 assert.equal(follow.message,undefined);
 assert.equal(follow.previous?.[0]?.message,'API OK');
});

test('a native follow-up preserves the previous reply and does not inherit its prompt or result',()=>{
 const item=(id:number,tool:string,status:string,prompt?:string,message?:string)=>timed(id,'agent.frame',{
  method:'item/completed',params:{item:{type:'collabAgentToolCall',tool,status:'completed',prompt,agentsStates:{a:{status,message}}}},
 });
 const activity=(id:number,kind:string)=>timed(id,'agent.frame',{
  method:'item/completed',params:{item:{type:'subAgentActivity',kind,agentThreadId:'a',agentPath:'/root/design_review',model:'gpt-6.2-sol'}},
 });
 const history=[timed(1,'started'),activity(2,'started'),item(3,'spawnAgent','running','Review'),item(4,'wait','completed',undefined,'Approved'),
   timed(5,'completed',{summary:'Done'}),timed(6,'started'),activity(7,'interacted')];
 const children=(events:SessionEvent[])=>transcript(events,task).flatMap(r=>r.subagents??[]);
 const [first,next]=children(history);
 assert.deepEqual([first.name,first.prompt,first.message,first.status],['design_review','Review','Approved','completed']);
 assert.deepEqual([next.name,next.model,next.prompt,next.message,next.status,next.continued,next.round],['design_review','gpt-6.2-sol',undefined,undefined,'running',true,2]);
 assert.equal(next.previous?.[0]?.message,'Approved');
 assert.ok((first.sourceEvents?.length??0)>=3);
 assert.equal(children([...history,timed(8,'interrupted')])[1].status,'interrupted');
 assert.equal(children([...history,timed(8,'failed')])[1].status,'unknown');
});

test('forwarded references attach to started and steered user messages even without extra text',()=>{
  const quote={source_task_id:'src-1',source_event_id:12,source_title:'OAuth Check',text:'Token refresh race'};
  const rows=transcript([
    timed(1,'started',{prompt:'',references:[quote]}),
    timed(2,'message.steered',{turn_id:'t1',prompt:'Fix item 1',references:[quote]}),
  ],task);
  const users=rows.filter(row=>row.kind==='user');
  assert.equal(users.length,2);
  assert.equal(users[0].text,'');
  assert.deepEqual(users[0].references?.map(r=>r.source_task_id),['src-1']);
  assert.equal(users[1].text,'Fix item 1');
  assert.equal(users[1].references?.[0]?.text,'Token refresh race');
});
