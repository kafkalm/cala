const {test}=require('node:test');
const assert=require('node:assert/strict');
const {buildSync}=require('esbuild');
const code=buildSync({entryPoints:[require('node:path').join(__dirname,'../src/shared/topics/raceBoard.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};
new Function('module','exports',code)(loaded,loaded.exports);
const {pendingRaces,pickTopicSession,siblingRailStatus,raceBoard,sessionDeletion,sessionTree,orderSessions,nodeKey,complete,raceAttention,racePreview,raceStatus,rosterLayout}=loaded.exports;
const task=(id,parent,status='completed')=>({title:id,id:JSON.stringify(['host',id]),orchestration_id:parent,status});
const main={id:'race',kind:'team',roots:['a','b','c'],decision:null};
const worker={id:'sub',kind:'worker',roots:['x','y'],commander:'b',decision:null};

test('compact entries keep touch targets and reserve the last cell only on overflow',()=>{
  for(const count of [4,5,6,20]){
    assert.deepEqual(rosterLayout(count,322),{columns:Math.min(5,count),visible:count,more:0});
  }
  assert.deepEqual(rosterLayout(21,220),{columns:5,visible:19,more:2});
  assert.deepEqual(rosterLayout(27,322),{columns:5,visible:19,more:8});
  assert.deepEqual(rosterLayout(20,219),{columns:4,visible:15,more:5});
  assert.deepEqual(rosterLayout(20,175),{columns:3,visible:11,more:9});
});

test('compact entries prioritize a delegated request over a failure and running work',()=>{
  const group=[task('a'),task('b','a','running')];
  const status=()=>raceStatus(group,raceAttention(group));
  assert.equal(status(),'running');
  group.push(task('c','a','failed'));
  assert.equal(status(),'failed');
  group.push(task('d','a','waiting_for_approval'));
  assert.equal(status(),'waiting_for_approval');
  assert.equal(raceAttention(group),group[3]);
  group.forEach(t=>t.status='completed');
  assert.equal(status(),'completed');
});

test('collapsed race follows visible output, including a worker, without losing the oldest request',()=>{
  const groups=Array.from({length:20},(_,index)=>[{
    ...task(String(index),null,'running'),preview:{kind:'text',text:'output',event_id:index+1},
  }]);
  const child={...task('worker','10','running'),preview:{kind:'text',text:'test',event_id:21}};
  groups[10].push(child);
  const pending=(since)=>({...task('ask'+since,null,'needs_input'),attention:{since},preview:{event_id:26}});
  const earlier=pending(100),later=pending(200);
  groups[2].push(later);
  groups[16].push(earlier);
  assert.deepEqual(racePreview(groups),{task:child,index:10});
  assert.equal(racePreview(groups,3).task,groups[3][0]);
  assert.equal(raceAttention(groups.flat()),earlier);
  earlier.status='running';
  earlier.preview.event_id=28;
  assert.equal(raceAttention(groups.flat()),later);
  assert.equal(racePreview(groups).task,earlier);
  assert.equal(racePreview(groups,10).task,child);
});

test('group by ordered race roots without folding unrelated sessions or counting delegated tasks as entries',()=>{
  const tasks=[task('old'),task('child','b','running'),task('b'),task('a'),task('c')];
  const {current,ordinary}=raceBoard(tasks,[main]);
  assert.deepEqual(ordinary,[tasks[0]]);
  assert.equal(current[0].groups.length,3);
  assert.deepEqual(current[0].groups.map(g=>g[0].id),[tasks[3].id,tasks[2].id,tasks[4].id]);
  assert.equal(current[0].groups[1][1].raceChild,true);
  assert.deepEqual(current[0].groups.map(complete),[true,false,true]);
  assert.equal(current[0].pending,true);
});

test('a Worker race stays separate and blocks parent selection until it is decided',()=>{
  const tasks=[task('a'),task('b'),task('c'),task('x','b'),task('y','b')];
  const {current}=raceBoard(tasks,[main,worker]);
  assert.equal(current[0].groups.flat().length,3);
  assert.equal(current[0].pending,true);
  assert.equal(current[1].pending,false);
  const decided=raceBoard(tasks,[main,{...worker,decision:'x'}]);
  assert.equal(decided.current[0].pending,false);
  assert.equal(decided.history[0].groups.length,2);
  assert.equal(decided.history[0].continuation,undefined);
  assert.deepEqual(decided.ordinary,[]);
});

test('adoption retains sessions in history while only the winner continues alongside ordinary tasks',()=>{
  const tasks=[task('a'),task('b'),task('c'),task('child','b'),task('other')];
  const {history,current,ordinary}=raceBoard(tasks,[{...main,decision:'b'}]);
  assert.equal(current.length,0);
  assert.equal(history[0].groups.flat().length,4);
  assert.equal(history[0].continuation,1);
  assert.deepEqual(ordinary.map(t=>t.id),[tasks[4].id,tasks[1].id,tasks[3].id]);
  assert.deepEqual(raceBoard(tasks,[{...main,decision:'original'}]).ordinary,[tasks[4]]);
});

test('only the current adoption stays on the card across repeated rounds, unless earlier work needs attention',()=>{
  const tasks=[task('a'),task('b'),task('c'),task('d'),task('e'),task('f'),task('g')];
  const rounds=[{...main,decision:'b'},
    {id:'two',kind:'individual',roots:['d','e'],decision:'e'},
    {id:'three',kind:'individual',roots:['f','g'],decision:'original'}];
  const visible=()=>raceBoard(tasks,rounds).ordinary.map(t=>t.id);
  assert.deepEqual(visible(),[tasks[4].id]);
  assert.deepEqual(raceBoard(tasks,rounds).history.map(r=>r.continuation),[undefined,1,undefined]);
  tasks[1].status='needs_input';
  assert.deepEqual(visible(),[tasks[1].id,tasks[4].id]);
});

test('mixed sessions preserve creation order and attach delegates and worker races only to their commander',()=>{
  const solo={id:'solo',kind:'individual',roots:['i','j'],decision:'i'};
  const lead=id=>({...task(id,id),orchestrate:true});
  const tasks=[task('first'),lead('team'),task('i'),task('j'),lead('a'),lead('b'),lead('c'),
    task('1','team'),task('2','a'),task('x','b'),task('3','b'),task('y','b')];
  const {current,history}=raceBoard(tasks,[solo,main,worker]);
  const {top,branches}=sessionTree(tasks,[...current,...history]);
  const names=list=>list.map(item=>item.round?.race.id??item.task.title);
  assert.deepEqual(names(top),['first','team','solo','race']);
  assert.deepEqual(names(branches.get('team')),['1']);
  assert.deepEqual(names(branches.get('a')),['2']);
  assert.deepEqual(names(branches.get('b')),['sub','3']);
  assert.deepEqual(names(branches.get('c')),[]);
});

test('a large card promotes delegated requests and live sessions without hiding the active race',()=>{
  const lead={...task('team','team'),orchestrate:true};
  const tasks=[lead,task('running',null,'running'),task('a'),task('b'),task('c'),
    task('queued',null,'queued'),task('recent'),task('request','team','waiting_for_approval')];
  const {top,branches}=sessionTree(tasks,raceBoard(tasks,[main]).current);
  assert.deepEqual(orderSessions(top,branches).map(nodeKey),['race',lead.id,tasks[1].id,tasks[5].id,tasks[6].id]);
  assert.deepEqual(orderSessions(top.slice(0,4),branches).map(nodeKey),['race',lead.id,tasks[1].id,tasks[5].id]);
});

test('global race decisions keep executor identity and wait for nested rounds only',()=>{
  const topic={id:'topic',title:'Design',status:'needs_you',project_id:'p',races:[main,worker]};
  const tasks=[task('a'),task('b'),task('c'),task('x','b'),task('y','b'),task('other',null,'running')];
  const index={cards:[topic],topicsById:new Map([[topic.id,topic]]),tasksByTopic:new Map([[topic.id,tasks]]),projectsById:new Map()};
  const decisions=()=>pendingRaces(index).map(item=>item.id);
  assert.deepEqual(decisions(),[tasks[3].id]);
  topic.races=[main,{...worker,automatic:true}];
  assert.deepEqual(decisions(),[]);
  topic.races=[main,{...worker,decision:'y'}];
  assert.deepEqual(decisions(),[tasks[0].id]);
  tasks[0].status='needs_input';
  assert.deepEqual(decisions(),[]);
  tasks[0].status='failed';
  assert.deepEqual(decisions(),[tasks[1].id]);
  topic.races=[{...main,decision:'b'}];
  assert.deepEqual(decisions(),[]);
});

test('board and fullscreen rail preview parents and forks but retain single-session deletion for peers',()=>{
 const parent=task('parent',null,'failed'),peer=task('next'),child={...task('child',null,'interrupted'),parent_task_id:'parent'};
 const tasks=[parent,peer,child];
 assert.equal(sessionDeletion(parent,tasks,[]),'tree');
 assert.equal(sessionDeletion(peer,tasks,[]),'single');
 assert.equal(sessionDeletion(child,tasks,[]),'single');
 assert.equal(sessionDeletion(parent,[parent,{...peer,fork_from:'parent'}],[]),'tree');
 for(const status of ['running','needs_input','waiting_for_approval']){
   assert.equal(sessionDeletion({...parent,status},tasks,[]),false);
 }
 assert.equal(sessionDeletion(task('worker','parent'),tasks,[]),false);
 assert.equal(sessionDeletion(task('a'),tasks,[{race:main}]),false);
});

test('ordinary session children nest under their creator, independent sessions stay on top',()=>{
 const parent=task('p'),child={...task('c'),parent_task_id:'p'},other=task('other');
 const {top,branches}=sessionTree([parent,child,other],[]);
 assert.deepEqual(top.map(nodeKey),[parent.id,other.id]);
 assert.deepEqual(branches.get('p').map(nodeKey),[child.id]);
});

test('missing timestamps retain the prior status priority and stable creation order',()=>{
 const tasks=[task('old'),task('working',null,'running'),task('read'),{...task('unread'),unread_event:12},
   {...task('later'),attention:{kind:'reply',manual:true}},task('approval',null,'waiting_for_approval'),
   {...task('dismissed'),attention:{kind:'reply',dismissed:true}}, {...task('second'),unread_event:18}];
 const {top,branches}=sessionTree(tasks,[]);
 const order=()=>orderSessions(top,branches).map(n=>n.task.title);
 assert.deepEqual(order(),['later','approval','unread','second','working','old','read','dismissed']);
 tasks[3].unread_event=undefined;
 assert.deepEqual(order(),['later','approval','second','working','old','read','unread','dismissed']);
});

test('a collapsed parent inherits a nested request ahead of unread and running sessions',()=>{
 const tasks=[{...task('news'),unread_event:12},task('work',null,'running'),task('parent'),
   {...task('child',null,'needs_input'),parent_task_id:'parent'}];
 const {top,branches}=sessionTree(tasks,[]);
 assert.deepEqual(orderSessions(top,branches).map(n=>n.task.title),['parent','news','work']);
});

test('topic fullscreen picks highest-priority session and tracks collapsed sibling rail badge',()=>{
 const doneOld={...task('old'),timing:{finished_at:10}};
 const doneNew={...task('latest'),timing:{finished_at:20}};
 const running=task('work',null,'running');
 const unread={...task('news'),unread_event:5};
 const approvalLate={...task('late',null,'waiting_for_approval'),attention:{since:50}};
 const approvalEarly={...task('early',null,'waiting_for_approval'),attention:{since:10}};
 const inactive={...task('eliminated',null,'waiting_for_approval'),race_state:'inactive'};
 assert.equal(pickTopicSession([doneOld,doneNew,running,unread,approvalLate,approvalEarly,inactive])?.title,'early');
 assert.equal(pickTopicSession([doneOld,doneNew,running,unread])?.title,'news');
 assert.equal(pickTopicSession([doneOld,doneNew,running])?.title,'work');
 assert.equal(pickTopicSession([doneOld,doneNew],'old')?.title,'old');
 assert.equal(pickTopicSession([doneOld,doneNew])?.title,'latest');
 assert.equal(pickTopicSession([]),undefined);

 assert.equal(siblingRailStatus([approvalEarly,unread,doneOld],unread.id),'attention');
 assert.equal(siblingRailStatus([approvalEarly,unread,doneOld],approvalEarly.id),'unread');
 assert.equal(siblingRailStatus([unread,doneOld],unread.id),undefined);
 assert.equal(siblingRailStatus([inactive,doneOld],doneOld.id),undefined);
});

test('recent replies lead at any list size, without jumping on read or tool progress',()=>{
 const older={...task('older'),unread_event:6,timing:{finished_at:500}};
 const latest={...task('latest'),timing:{finished_at:900}};
 const running={...task('running',null,'running'),timing:{started_at:100,last_response_at:700}};
 const {top,branches}=sessionTree([older,latest,running],[]);
 const names=()=>orderSessions(top,branches).map(n=>n.task.title);
 assert.deepEqual(names(),['latest','running','older']);
 older.unread_event=undefined;
 running.preview={kind:'tool',at:1100,event_id:999};
 assert.deepEqual(names(),['latest','running','older']);
 running.status='completed';
 running.timing.finished_at=1200;
 assert.deepEqual(names(),['running','latest','older']);
 assert.deepEqual(top.map(n=>n.task.title),['older','latest','running']);
});

test('a new child response moves the whole family and never buries a pending question',()=>{
 const parent={...task('parent'),timing:{finished_at:100}};
 const child=(name,at)=>({...task(name),parent_task_id:'parent',timing:{finished_at:at}});
 const peer={...task('peer'),timing:{finished_at:300}};
 const {top,branches}=sessionTree([peer,parent,child('c1',200),child('c2',400),task('question',null,'needs_input')],[]);
 const names=nodes=>orderSessions(nodes,branches).map(n=>n.task.title);
 assert.deepEqual(names(top),['question','parent','peer']);
 assert.deepEqual(names(branches.get('parent')),['c2','c1']);
});
