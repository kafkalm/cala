import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {openState} from './state.js';
import {events,dispatch} from './events.js';
import {userAuth} from './user-auth.js';
import {Channel} from '../shared/channel.js';
import {Personal} from './personal.js';
import {ProjectBot} from './project.js';
import {Chat} from './chat.js';
import {messageInput} from './message-input.js';

const env={FEISHU_APP_ID:'app',FEISHU_TENANT_KEY:'tenant',FEISHU_OWNER_OPEN_ID:'owner',FEISHU_APP_SECRET:'fixture'};
const owner=env.FEISHU_OWNER_OPEN_ID;
const route={role:'personal',visibility:'original'};
const source=(id,chat='group')=>({message_id:id,chat_id:chat});
function harness(){
  const state=openState(':memory:'),out=[],sent=[],results=new Map();
  const api=async(path,body)=>{
    if(path==='/v1/bot/agent')return {selection:{agent:'codex',model:'selected'}};
    if(path==='/v1/bot/send'){sent.push(body);return {flow:'home'}}
    return results.get(path.split('/').at(-1))||{pending:true};
  };
  const feishu=async(path,body)=>{out.push({path,body});return {message_id:'reply'+out.length}};
  const bot=new Personal(api,feishu,state,env);
  const confirm=(id,open_id=owner)=>bot.confirm({operator:{open_id},context:{open_message_id:state.command(id).preview},
    action:{value:{op:'publish',id}}},route);
  return {bot,api,state,feishu,confirm,out,sent,results};
}

test('transport, per-chat permissions and complete interaction handlers are independent',()=>{
  class Notice extends Channel {send(){} update(){}}
  class Chat extends Notice {
    receive(){}
    questions={text:{show(){},decode(){}},single:{show(){}}};
    approval={decode(){}};
  }
  const channel=new Chat(null,null,'test','a');
  assert.deepEqual(new Notice().describe('room').methods,['send','update']);
  assert.deepEqual(channel.describe('room'),{
    address:{platform:'test',account:'a',conversation:'room'},
    methods:['send','receive','update'],questions:['text'],approval:false});
  assert.deepEqual(channel.describe('room',k=>k!=='receive').methods,['send','update']);
});

test('team mentions require a project on a home bot and never authorize approval',async()=>{
  const state=openState(':memory:');
  const config={role:'personal'};
  const dispatcher=events(env,owner,{id:'bot'},state,()=>config);
  const sender={sender_id:{open_id:'other'},sender_type:'user',tenant_key:'tenant'};
  const header={app_id:'app',tenant_key:'tenant',event_id:'event',event_type:'im.message.receive_v1'};
  const message={...source('m'),message_type:'text',chat_type:'group',mentions:[{id:{open_id:'bot'}}]};
  const deliver=()=>dispatcher.invoke({schema:'2.0',header,event:{message,sender}},{needCheck:false});
  await deliver();assert.equal(state.next(),undefined);
  config.project_ids=['p'];
  sender.tenant_key='outside';
  await deliver();assert.equal(state.next(),undefined);
  sender.tenant_key='tenant';
  await deliver();header.event_id='again';await deliver();
  assert.equal(state.next().id,'message:m');
  state.mark('message:m','done');
  header.event_type='card.action.trigger';
  await dispatcher.invoke({schema:'2.0',header,event:{operator:{open_id:'other'}}},{needCheck:false});
  assert.equal(state.next(),undefined);
});

test('only the owner can DM a personal bot, with no mention, profile lookup or user grant',async()=>{
  const {bot,state,sent,results,out}=harness();
  const config={role:'project',visibility:'original'};
  const dispatcher=events(env,owner,{},state,()=>config);
  const message={...source('direct','dm'),chat_type:'p2p',message_type:'text',content:JSON.stringify({text:'帮我看下进度'})};
  const deliver=open_id=>dispatcher.invoke({schema:'2.0',
    header:{app_id:'app',tenant_key:'tenant',event_id:'evt',event_type:'im.message.receive_v1'},
    event:{sender:{sender_id:{open_id},sender_type:'user'},message}},{needCheck:false});
  await deliver(owner);
  assert.equal(state.next(),undefined);
  config.role='personal';
  await deliver('other');
  assert.equal(state.next(),undefined);
  await deliver(owner);
  await deliver(owner);
  const item=state.next();
  const {e}=JSON.parse(item.body);
  await bot.receive(e.message,messageInput(e.message).text,config,'bot');
  state.mark(item.id,'done');
  assert.equal(state.next(),undefined);
  assert.equal(sent.length,1);
  assert.equal(sent[0].text,'帮我看下进度');
  results.set(sent[0].id,{reply:'已完成'});
  await bot.poll(config);
  await bot.poll(config);
  assert.equal(out.length,1);
  assert.equal(out[0].path,'/im/v1/messages?receive_id_type=open_id');
  assert.equal(out[0].body.receive_id,owner);
  assert.equal(out[0].body.msg_type,'interactive');
  assert.deepEqual(JSON.parse(out[0].body.content).elements,[{tag:'markdown',content:'已完成'}]);
  assert.equal(state.command(sent[0].id).phase,'sent');
});

test('a late quote cannot steer a different worker on the same card',async()=>{
  const {bot,state,sent,results,out}=harness();
  const dm=id=>({...source(id,'dm'),chat_type:'p2p'});
  await bot.receive(dm('m'),'整理周报并查天气',route,'bot');
  const [{id}]=sent;
  const running={pending:true,state:'running'};
  results.set(id,{...running,flow:'report',draft:'周报'});
  await bot.poll(route);
  const parent_id=state.command(id).live;
  results.set(id,{...running,flow:'weather',draft:'天气'});
  await bot.receive({...dm('late'),parent_id},'只写 iOS',route,'bot');
  assert.equal(sent.length,1);
  assert.match(out.at(-1).path,/\/reply$/);
  await bot.poll(route);
  await bot.receive({...dm('current'),parent_id},'查上海',route,'bot');
  assert.equal(sent.at(-1).flow,'weather');
  assert.equal(sent.at(-1).appendTo,id);
});

test('a plain DM while a question is open starts its own request',async()=>{
  const {bot,state,sent,results}=harness();
  const dm=id=>({...source(id,'dm'),chat_type:'p2p'});
  await bot.receive(dm('m'),'整理周报',route,'bot');
  const [{id}]=sent;
  const request={id:'q',interaction:{kind:'question',questions:[{id:'scope',text:'写哪些团队？',options:[],allow_text:true}]}};
  results.set(id,{pending:true,state:'waiting',request});
  await bot.poll(route);
  await bot.receive(dm('new'),'上海明天会下雨吗？',route,'bot');
  assert.equal(state.command(id).phase,'running');
  assert.equal(sent.length,2);
  assert.equal(sent[1].home,true);
  assert.equal(sent[1].appendTo,undefined);
});

test('one DM card survives a worker restart, asks inline and resumes without duplicate frames',async()=>{
  const {bot,api,feishu,state,sent,results,out}=harness();
  const dm=id=>({...source(id,'dm'),chat_type:'p2p'});
  await bot.receive(dm('m'),'检查环境',route,'bot');
  const [{id}]=sent;
  const running={pending:true,state:'running'};
  results.set(id,{...running,draft:'正在检查'});
  assert.equal(await bot.poll(route),true);
  const actions=[];
  const resume=new Personal((path,body)=>path==='/v1/bot/actions'?actions.push(body):api(path,body),feishu,state,env);
  await resume.poll(route);
  assert.equal(out.length,1);
  const request={id:'q',interaction:{kind:'question',questions:[{id:'env',text:'哪个环境？',options:[],allow_text:true}]}};
  results.set(id,{pending:true,state:'waiting',request});
  assert.equal(await resume.poll(route),false);
  await resume.receive({...dm('answer'),parent_id:state.command(id).live},'预发布',route,'bot');
  assert.deepEqual(actions,[{id:'q',reply:{kind:'question',answers:[{question_id:'env',text:'预发布'}]}}]);
  results.set(id,{...running,draft:'正在检查预发布'});
  await resume.poll(route);
  const reply='**通过**\n'+'结果'.repeat(3600);
  results.set(id,{reply});
  assert.equal(await resume.poll(route),false);
  const views=out.map(o=>JSON.parse(o.body.content));
  assert.equal(views.length,4);
  assert.ok(views.every(c=>c.config.update_multi));
  assert.ok(views[1].elements.some(e=>e.tag==='form'));
  assert.ok(!views[2].elements.some(e=>e.tag==='form'));
  assert.deepEqual(views[3].elements,[{tag:'markdown',content:reply}]);
  assert.ok(out.slice(1).every(o=>o.path==='/im/v1/messages/reply1'));
  assert.equal(state.command(id).receipt,'reply1');
  assert.equal(sent.length,1);
});

test('a rejected final card falls back to text, an unknown delivery never sends twice',async()=>{
  for(const rejected of [true,false]){
    const {bot,feishu,state,sent,results,out}=harness();
    await bot.receive({...source('m','dm'),chat_type:'p2p'},'check',route,'bot');
    const [{id}]=sent;
    results.set(id,{pending:true,state:'running',draft:'working'});
    await bot.poll(route);
    bot.feishu=async(path,body,method)=>{
      if(method==='PATCH')throw rejected?Object.assign(Error('rejected'),{code:230099}):Error('timeout');
      return feishu(path,body);
    };
    results.set(id,{reply:'answer'});
    await bot.poll(route);
    await bot.poll(route);
    assert.equal(state.command(id).phase,rejected?'sent':'uncertain');
    assert.equal(out.length,rejected?2:1);
    if(rejected)assert.deepEqual(out[1].body,{receive_id:owner,msg_type:'text',content:JSON.stringify({text:'answer'}),uuid:id});
  }
});

test('personal group requests stay private, use form values and keep publishing separate',async()=>{
  const {bot,state,sent,results,out,api,confirm}=harness();
  await bot.receive(source('m'),'check',route,'bot');
  const [input]=sent,answers=[];
  assert.deepEqual(input.channel.methods,['send','receive','update','append','stop','context','publish']);
  assert.deepEqual(input.channel.questions,['text','single','multiple','form']);
  assert.equal(input.channel.approval,true);
  bot.cala=(path,body)=>path==='/v1/bot/actions'?answers.push(body):api(path,body);
  const questions=[
    {id:'q0',text:'范围',mode:'multiple',options:[{id:'a',label:'A'},{id:'b',label:'B'}]},
    {id:'q1',text:'说明',mode:'text',options:[],allow_text:true}
  ];
  results.set(input.id,{pending:true,state:'waiting',request:{id:'choice',interaction:{kind:'question',questions}}});
  await bot.poll(route);
  assert.equal(out[0].body.receive_id,owner);
  assert.match(out[0].path,/receive_id_type=open_id/);
  const form=JSON.parse(out[0].body.content).elements.find(e=>e.tag==='form');
  const e={operator:{open_id:owner},context:{open_message_id:'reply1'},
    action:{value:form.elements.at(-1).value,form_value:{pick0_0:true,pick0_1:true,text1:'hello'}}};
  await dispatch('action',e,{personal:bot,route});
  assert.deepEqual(answers,[{id:'choice',reply:{kind:'question',answers:[
    {question_id:'q0',option_ids:['a','b']},{question_id:'q1',text:'hello'}]}}]);
  const activity={total:1,items:[{kind:'answer',text:'仅本人可见'}]};
  results.set(input.id,{reply:'draft',activity});
  await bot.poll(route);
  assert.equal(state.command(input.id).phase,'review');
  assert.equal(out.at(-2).path,'/im/v1/messages/reply1');
  assert.match(out.at(-2).body.content,/仅本人可见/);
  assert.equal(out.at(-1).path,'/ephemeral/v1/send');
  assert.doesNotMatch(JSON.stringify(out.at(-1).body),/仅本人可见|collapsible_panel/);
  assert.ok(!out.some(o=>o.path.endsWith('/reply')));
  await dispatch('action',e,{personal:bot,route});
  assert.equal(answers.length,1);
  await confirm(input.id);
  const published=out.find(o=>o.path==='/im/v1/messages/m/reply');
  assert.deepEqual(JSON.parse(published.body.content),{text:'draft'});
});

test('mixed form keeps edits across activity updates and retries with the original option IDs',async()=>{
  const {bot,api,state,out,sent,results}=harness(),answers=[];
  bot.cala=(path,body)=>path==='/v1/bot/actions'?answers.push(body):api(path,body);
  await bot.receive({...source('mix','dm'),chat_type:'p2p'},'选渠道',route,'bot');
  const [{id}]=sent;
  const choices=Array.from({length:20},(_,i)=>({id:'key,'+i,label:'渠道 '+i}));
  const questions=[
    {id:'country',text:'地区',mode:'single',options:choices.slice(0,2),allow_text:true},
    {id:'channels',text:'渠道',mode:'multiple',options:choices,allow_text:true},
    {id:'memo',text:'说明',mode:'text',options:[],allow_text:true}
  ];
  const request={id:'r',submit:'保存',interaction:{kind:'question',questions}};
  const waiting={pending:true,state:'waiting',request};
  results.set(id,waiting);
  await bot.poll(route);
  const view=JSON.parse(out[0].body.content);
  const fields=view.elements.find(e=>e.tag==='form').elements;
  assert.equal(fields.find(f=>f.name==='pick0').tag,'select_static');
  const multi=fields.find(f=>f.name==='pick1');
  assert.equal(multi.tag,'multi_select_static');
  assert.equal(multi.options.length,20);
  assert.equal(fields.at(-1).text.content,'保存');
  results.set(id,{...waiting,activity:{total:1,items:[{kind:'read',text:'files'}]}});
  await bot.poll(route);
  assert.equal(out.length,1);
  const submit=form_value=>dispatch('action',{operator:{open_id:owner},context:{open_message_id:state.command(id).live},
    action:{value:fields.at(-1).value,form_value}},{personal:bot,route});
  const values={pick0:'1',pick1:['0','19'],text1:'其他,渠道',text2:'第一行\n第二行'};
  await submit({...values,text0:'不能同时填'});
  await submit({...values,pick1:['21']});
  await submit({...values,text2:' '});
  assert.equal(answers.length,0);
  assert.ok(out.slice(1).every(o=>o.path.endsWith('/reply')));
  await submit(values);
  assert.deepEqual(answers,[{id:'r',reply:{kind:'question',answers:[
    {question_id:'country',option_ids:['key,1']},
    {question_id:'channels',option_ids:['key,0','key,19'],text:'其他,渠道'},
    {question_id:'memo',text:'第一行\n第二行'}
  ]}}]);
});

test('bounded activity prioritizes the full reply over older steps and keeps final statuses honest',async()=>{
  const {withActivity,currentStep}=await import('./activity.js');
  const {replyCard}=await import('./cards.js');
  const items=Array.from({length:38},()=>({kind:'step',text:'检查'.repeat(80)}));
  items.push({kind:'tool',text:'read',state:'failed'},{kind:'tool',text:'test',state:'running'});
  const activity={total:100,items};
  assert.match(currentStep({activity}),/test/);
  const reply='正文'.repeat(4300);
  const view=withActivity(replyCard('已完成',reply),activity,true);
  assert.equal(view.elements[0].content,reply);
  assert.ok(Buffer.byteLength(JSON.stringify(view))<30000);
  const panel=view.elements[1];
  assert.equal(panel.tag,'collapsible_panel');
  assert.equal(panel.expanded,false);
  assert.match(panel.header.title.content,/100 步/);
  assert.match(panel.elements[0].text.content,/已省略前 .*\n[\s\S]*99\. 读取文件 · 失败\n100\. test · 未完成/);
});

test('project messages use the app event tenant without reading company information',async()=>{
  const state=openState(':memory:');
  const dispatcher=events({FEISHU_APP_ID:'app'},owner,{id:'bot'},state,()=>({role:'project'}));
  const deliver=(app_id,tenant_key,senderTenant)=>dispatcher.invoke({schema:'2.0',
    header:{app_id,tenant_key,event_type:'im.message.receive_v1',event_id:'event'},
    event:{sender:{sender_type:'user',sender_id:{open_id:'other'},tenant_key:senderTenant},
      message:{...source('m'),message_type:'text',chat_type:'group',mentions:[{id:{open_id:'bot'}}]}}},{needCheck:false});
  await deliver('other','tenant','tenant');
  await deliver('app',undefined,undefined);
  await deliver('app','tenant','outside');
  assert.equal(state.next(),undefined);
  await deliver('app','tenant','tenant');
  assert.equal(state.next().id,'message:m');
});

test('reverse results, duplicate input, private preview, owner confirmation and receipt',async()=>{
  const {bot,state,out,confirm,sent,results}=harness();
  for(const m of ['one','two','one'])await bot.receive(source(m,m),m,route,'bot');
  assert.equal(sent.length,2);
  assert.equal(sent[0].model,'selected');
  assert.ok(sent[0].home);
  const [a,b]=sent.map(r=>r.id);
  results.set(b,{reply:'second'});await bot.poll(route);
  results.set(a,{reply:'first'});await bot.poll(route);
  assert.deepEqual(out.map(o=>o.body.chat_id),['two','one']);
  assert.ok(out.every(o=>o.path==='/ephemeral/v1/send'&&o.body.open_id===owner));
  await confirm(a,'another');assert.equal(out.length,2);
  await Promise.all([confirm(a),confirm(a)]);
  assert.equal(out.length,4);
  assert.equal(out[3].path,'/ephemeral/v1/delete');
  assert.equal(out[2].path,'/im/v1/messages/one/reply');
  assert.deepEqual(JSON.parse(out[2].body.content),{text:'first'});
  assert.equal(state.command(a).receipt,'reply3');
  assert.deepEqual(state.command(a).history.map(s=>s.phase),['received','running','previewing','review','sending','sent']);
});

test('a pending preview cannot publish after narrowing visibility or losing user authorization',async()=>{
  for(const scenario of ['private','revoked']){
    const {bot,state,results,out}=harness();
    const published=[];
    const user=Object.assign(async path=>published.push(path),{canSend:true});
    const id=bot.id(scenario);
    await bot.receive(source(scenario),'check',route,'user',user,{chat_mode:'p2p'});
    results.set(id,{reply:'draft'});
    await bot.poll(route,user);
    assert.equal(state.command(id).phase,'review');
    const action={operator:{open_id:owner},context:{open_message_id:state.command(id).preview},
      action:{value:{op:'publish',id},form_value:{body:'edited'}}};
    if(scenario==='private')await bot.confirm(action,{...route,visibility:'private'},user);
    else await bot.confirm(action,route,undefined);
    await bot.confirm(action,route,user);
    assert.equal(state.command(id).phase,'draft');
    assert.equal(state.command(id).reply,'edited');
    assert.deepEqual(published,[]);
    assert.ok(out.every(entry=>!entry.path.endsWith('/reply')));
  }
});

test('changing visibility to private removes send rights and an ambiguous POST is never replayed',async()=>{
  const {bot,state,confirm,out,results}=harness();
  for(const name of ['private','original']){
    const id=bot.id(name);
    await bot.receive(source(name),name,route,'bot');
    results.set(id,{reply:'answer'});
    await bot.poll({...route,visibility:name});
  }
  assert.equal(state.command(bot.id('private')).phase,'private');
  assert.equal(out[0].body.card.elements.length,1);
  let sends=0;
  bot.feishu=async path=>{if(path.endsWith('/reply'))sends++;throw Error('timeout')};
  await confirm(bot.id('original'));
  await confirm(bot.id('original'));
  assert.equal(sends,1);
  assert.equal(state.command(bot.id('original')).phase,'uncertain');
});

test('owner /ai works in internal DMs, unbound groups and topic groups without bot membership',async t=>{
  const {bot,state,out,sent,results}=harness();
  const now=Date.now();
  t.mock.timers.enable({apis:['Date'],now});
  let searches=0;
  const messages=['ok','external','other','plain','rich','echo','mention','unbound'].map(id=>({
    ...source(id,id),create_time:String(now),sender:{id:id==='other'?'someone':owner},
    msg_type:id==='rich'?'post':'text',mentions:id==='mention'?[{}]:[],
    body:{content:JSON.stringify(id==='rich'?{content:[[{tag:'text',text:'/ai check'}]]}:{text:id==='plain'?'say /ai hi':'/ai hi'})}
  }));
  state.set('out:echo',true);
  const user=Object.assign(async(path,body)=>{
    if(path.includes('/search')){
      searches++;
      assert.deepEqual(body.filter.from_ids,[owner]);
      for(const time of Object.values(body.filter.time_range))assert.match(time,/T\d\d:\d\d:\d\dZ$/);
      return {items:messages.map(m=>({meta_data:{message_id:m.message_id}}))};
    }
    if(path.includes('/mget'))return {items:messages};
    if(path.includes('/chats/'))return {external:path.endsWith('external'),chat_mode:path.endsWith('rich')?'topic':path.endsWith('unbound')?'group':'p2p'};
    throw Error('unexpected API');
  },{since:now-5000,canSend:false});
  await bot.search(user,route);
  t.mock.timers.tick(4999);
  await bot.search(user,route);
  assert.equal(searches,1);
  t.mock.timers.tick(1);
  await bot.search(user,route);
  assert.equal(searches,2);
  assert.deepEqual(sent.map(s=>s.id),['ok','rich','unbound'].map(id=>bot.id(id)));
  assert.deepEqual(sent.map(s=>s.text),['hi','check','hi']);
  results.set(bot.id('rich'),{reply:'answer'});
  await bot.poll(route,user);
  assert.equal(out[0].body.open_id,owner);
  assert.equal(state.command(bot.id('rich')).phase,'private');
});

test('chat history is on demand, uses the original chat and reports missing access',async()=>{
  const {bot,state,sent}=harness();
  const m={...source('request'),create_time:'5010',parent_id:'original'};
  const calls=[];
  const user=async path=>{calls.push(path);return {items:[]}};
  await bot.receive(m,'处理下这个',route,'user',user,{chat_mode:'group',name:'Team'});
  assert.deepEqual(calls,['/im/v1/messages/original?card_msg_content_type=user_card_content']);
  assert.equal(sent[0].chat.quote_unavailable,true);
  const r=state.command(sent[0].id);
  assert.ok((await bot.context(r,undefined)).error);
  await bot.context(r,user);
  const p=new URL(calls[1],'https://test.invalid').searchParams;
  assert.equal(p.get('container_id_type'),'chat');
  assert.equal(p.get('container_id'),'group');
  assert.equal(p.get('end_time'),'6');
});

test('stop requires an unambiguous chat or a direct reply to the request',async()=>{
  const {bot,state}=harness();
  const stopped=[];
  bot.cala=async(path,_,method)=>{
    if(method==='DELETE'){stopped.push(path);return {stopped:['child']}}
    return {flow:'home'};
  };
  for(const id of ['a','b'])await bot.receive(source(id),'request',route,'user');
  await bot.receive(source('c'),'stop',route,'user');
  assert.deepEqual(stopped,[]);
  await bot.receive({...source('d'),parent_id:'b'},'stop',route,'user');
  assert.deepEqual(stopped,['/v1/connectors/bot/feishu/default/requests/'+bot.id('b')]);
  assert.equal(state.command(bot.id('a')).phase,'running');
});

test('user OAuth must match owner and app; no credentials in status; disconnect clears local user grant',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-oauth-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const status=async()=>JSON.parse(await readFile(join(dir,'feishu-user-status.json'),'utf8'));
  t.mock.method(globalThis,'fetch',async (url,options)=>{
    assert.equal(options.body.get('client_id'),'app');
    if(url.endsWith('/device_authorization')){
      assert.equal(options.headers.Authorization,'Basic '+Buffer.from('app:fixture').toString('base64'));
      assert.equal(options.body.has('client_secret'),false);
    }else{
      assert.equal(options.headers.Authorization,undefined);
      assert.equal(options.body.get('client_secret'),'fixture');
    }
    return Response.json(url.endsWith('/device_authorization')?
      {device_code:'fixture-code',verification_uri_complete:'https://example.org',expires_in:300}:
      {access_token:'fixture-access',expires_in:7200,refresh_token:'fixture-refresh',scope:'im:message im:message.send_as_user'});
  });
  let me='other';
  const auth=userAuth(dir,env,{brand:'feishu',user:async()=>({open_id:me,tenant_key:'tenant'})});
  const start=async grant=>{const result=await auth({...route,grant});await new Promise(resolve=>setImmediate(resolve));return result};
  await start('a');assert.equal((await status()).phase,'scan');
  assert.equal(await start('a'),undefined);assert.equal((await status()).phase,'error');
  me=owner;
  await start('b');assert.equal((await start('b')).canSend,true);
  assert.deepEqual(await status(),{phase:'connected',grant:'b',canSend:true});
  await auth({});
  await assert.rejects(readFile(join(dir,'feishu-user.json')),{code:'ENOENT'});
});

test('missing send permission allows a read scan and failed upgrades keep the owner listening',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-permissions-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const active='search:message im:chat:read im:message.group_msg:get_as_user im:message.p2p_msg:get_as_user im:message im:message:readonly';
  const feishu=async()=>({scopes:active.split(' ').map(scope_name=>({scope_name,scope_type:'user',grant_status:1}))});
  let denied=false;
  const register=async opts=>{
    assert.deepEqual(opts.addons.scopes.user,['im:message.send_as_user']);
    if(denied)throw {code:'access_denied',description:'fixture-secret'};
    return {client_id:'app'};
  };
  feishu.user=async()=>({open_id:owner,tenant_key:'tenant'});
  const auth=userAuth(dir,{...env,CALA_FEISHU_MANAGED:'1'},feishu,register);
  const start=async grant=>{
    const user=await auth({...route,grant});
    await new Promise(resolve=>setImmediate(resolve));
    const status=JSON.parse(await readFile(join(dir,'feishu-user-status.json'),'utf8'));
    return {user,status};
  };
  const reason='应用未开通「以本人身份发送消息」（im:message.send_as_user）';
  t.mock.method(globalThis,'fetch',async(url,{body})=>{
    if(url.endsWith('/token'))return Response.json({access_token:'fixture-access',expires_in:7200,scope:'im:message:readonly'});
    assert.ok(body.get('scope').includes('im:message:readonly'));
    assert.ok(!body.get('scope').includes('send_as_user'));
    return Response.json({device_code:'fixture',verification_uri_complete:'https://example.org',expires_in:120});
  });
  assert.equal((await start('a')).status.phase,'scan');
  const read=await start('a');
  assert.equal(read.user.canSend,false);
  assert.deepEqual(read.status,{phase:'connected',grant:'a',canSend:false,message:reason});
  const upgrade=await start('b');
  assert.equal(upgrade.user.since,read.user.since);
  assert.deepEqual(upgrade.status,{phase:'connected',grant:'b',canSend:false,message:reason});
  denied=true;
  assert.equal((await start('c')).status.message,reason+'。授权已取消或被拒绝');
  assert.equal((await start('c')).user.canSend,false);
  await auth({});
  await assert.rejects(readFile(join(dir,'feishu-user.json')),{code:'ENOENT'});
});

test('OAuth distinguishes timeouts, invalid credentials and expired QR without exposing response details',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-oauth-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const auth=userAuth(dir,env,{brand:'feishu'});
  const status=async()=>JSON.parse(await readFile(join(dir,'feishu-user-status.json'),'utf8'));
  let attempt=0;
  t.mock.method(globalThis,'fetch',async url=>{
    if(!url.endsWith('/device_authorization'))return Response.json({error:'expired_token'});
    attempt++;
    if(attempt===1)throw new DOMException('fixture-secret','TimeoutError');
    if(attempt===2)return Response.json({error:'invalid_client',error_description:'fixture-secret'});
    return Response.json({device_code:'fixture',verification_uri_complete:'https://example.org',expires_in:120});
  });
  for(const [grant,message] of [['a','获取授权二维码超时'],['b','应用凭据无效'],['c','二维码已过期']]){
    await auth({...route,grant});
    await new Promise(resolve=>setImmediate(resolve));
    await auth({...route,grant});
    assert.deepEqual(await status(),{phase:'error',grant,message});
  }
});

test('team bot restricts new tasks, card updates and followups to the assigned project and original group',async()=>{
  const {state,feishu,out}=harness(),calls=[];
  const chat=new Chat(async(path,body)=>{calls.push({path,body});return {topic:{id:'topic'},task:{id:'task'}}},feishu,state);
  chat.connection={platform:'feishu',account:'default'};
  const project=new ProjectBot(chat),settings={project_ids:['p']};
  const snap={projects:[{id:'p'}],topics:[{id:'topic',project_id:'p'}],tasks:[{id:'task',topic_id:'topic',status:'running',title:'task'},{id:'other',topic_id:'topic'}]};
  await project.input(settings,snap,source('first'),'run',[]);
  assert.equal(calls[0].path,'/v1/topics/start');
  assert.equal(calls[0].body.project_id,'p');
  await project.sync(settings,snap);
  assert.equal(out.length,1);
  await project.input(settings,snap,{...source('second'),parent_id:'reply1'},'follow up',[]);
  assert.equal(calls[1].path,'/v1/tasks/task/reply');
  await project.input(settings,snap,{...source('third','other'),parent_id:'reply1'},'not here',[]);
  assert.equal(calls.length,2);
});

test('user reply is edited and confirmed in private chat, then delivered once to the original thread',async()=>{
  const {state,bot,results,feishu}=harness();
  const received=[],published=[];
  bot.feishu=async (path,body,method)=>{
    if(path.includes('ephemeral'))throw Object.assign(Error('not in chat'),{code:230002});
    if(method!=='PATCH')received.push(body);
    return feishu(path,body);
  };
  const user=Object.assign(async(path,body)=>{published.push({path,body});return {message_id:'reply'}},{canSend:true});
  const m={...source('original'),thread_id:'thread'};
  await bot.receive(m,'check',route,'user',user,{chat_mode:'group',name:'Team'});
  const id=bot.id('original');
  results.set(id,{reply:'draft'});
  await bot.poll(route,user);
  assert.equal(received[0].receive_id,owner);
  const preview=JSON.parse(received[0].content);
  assert.ok(preview.header.title.content.includes('Team'));
  assert.equal(preview.elements[1].elements[0].default_value,'draft');
  const event={operator:{open_id:owner},action:{value:{op:'publish',id},form_value:{body:'edited'}},context:{open_message_id:'unrelated'}};
  await bot.confirm(event,route,user);
  assert.equal(published.length,0);
  event.context.open_message_id=state.command(id).preview;
  await bot.confirm(event,route,user);
  assert.equal(published.length,1);
  assert.equal(published[0].path,'/im/v1/messages/original/reply');
  assert.equal(published[0].body.reply_in_thread,true);
  assert.equal(JSON.parse(published[0].body.content).text,'edited');
  assert.equal(state.get('out:reply'),true);
});

test('managed Lark explicitly upgrades only missing permissions of the same app, then requests a user grant',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-upgrade-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  let active=[],upgrades=0,scopes;
  const feishu=Object.assign(async path=>{
    assert.equal(path,'/application/v6/scopes');
    return {scopes:active.map(scope_name=>({scope_type:'user',grant_status:1,scope_name}))};
  },{brand:'lark'});
  const register=async opts=>{
    upgrades++;
    assert.equal(opts.appId,'app');
    assert.equal(opts.domain,'accounts.larksuite.com');
    active=opts.addons.scopes.user;
    return {client_id:opts.appId};
  };
  t.mock.method(globalThis,'fetch',async(url,options)=>{
    assert.equal(url,'https://accounts.larksuite.com/oauth/v1/device_authorization');
    assert.equal(options.body.has('client_secret'),false);
    assert.ok(options.headers.Authorization.startsWith('Basic '));
    scopes=options.body.get('scope');
    return Response.json({device_code:'fixture',verification_uri_complete:'https://example.org',expires_in:120});
  });
  const auth=userAuth(dir,{...env,CALA_FEISHU_MANAGED:'1'},feishu,register);
  await auth({role:'personal'});
  assert.equal(upgrades,0);
  await auth({role:'personal',grant:'start',visibility:'private'});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(upgrades,1);
  assert.ok(active.includes('search:message'));
  assert.ok(active.includes('im:message:readonly'));
  assert.ok(!active.includes('im:message'));
  assert.ok(!active.includes('im:message.send_as_user'));
  assert.ok(scopes.includes('offline_access'));
  await auth({});
});

test('unconfirmed deliveries survive worker restart without sending again',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-restart-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const file=join(dir,'test.sqlite');
  const state=openState(file);
  state.create({id:'id',chat:'chat',message:'m',thread:''});
  state.advance('id','sending',{reply:'draft'});
  const reopened=openState(file);
  assert.equal(reopened.command('id').phase,'uncertain');
  assert.deepEqual(reopened.active(),[]);
  assert.equal(reopened.create({id:'id',chat:'chat',message:'m',thread:''}),false);
});

function projectHarness(n,decision){
  const {state,out,feishu}=harness(),calls=[];
  const chat=new Chat(async(path,body,method,key)=>{
    calls.push({path,body,key});
    if(path.endsWith('/match'))return typeof decision==='function'?decision(body):{project_id:decision};
    return {topic:{id:'topic'},task:{id:'task',title:'Run'}};
  },feishu,state);
  chat.connection={platform:'feishu',account:'default'};
  const bot=new ProjectBot(chat);
  const projects=Array.from({length:n},(_,i)=>({id:'p'+i,name:'Project '+i,space_name:'Team'}));
  const route={role:'project',project_ids:projects.map(p=>p.id),bindings:[]};
  const snap={projects,topics:[],tasks:[]};
  const input=(id='m')=>bot.input(route,snap,source(id),'Run',[],'alice');
  const bind=(...ids)=>{route.bindings=ids.map(project_id=>({kind:'chat',project_id,target:'group'}))};
  return {bot,state,out,calls,route,snap,input,bind};
}

test('Cala Bot separates owner intent from team tasks even in a single-project group',async()=>{
  const {bot:personal,sent}=harness();
  const {bot:project,route,snap,calls,bind,state,out}=projectHarness(3,({prompt})=>{
    if(prompt==='timeout')throw Error('timeout');
    if(prompt==='which project')return {pick:true};
    return {project_id:prompt==='fix'?'p1':null};
  });
  route.role='personal';
  const context={route,snap,profile:{id:'bot'},project,personal};
  let id=0;
  const send=(text,from=owner,extra={})=>dispatch('message',{
    sender:{sender_id:{open_id:from}},
    message:{...source('m'+(++id)),chat_type:'group',message_type:'text',content:JSON.stringify({text}),...extra}
  },context);
  bind('p1');
  await send('remind me');
  await send('timeout');
  assert.ok(calls.every(c=>c.body.owner_intent&&c.body.projects.length===1));
  await send('/ai fix');
  await send('direct',owner,{chat_type:'p2p'});
  assert.equal(calls.length,2);
  assert.deepEqual(sent.map(s=>s.text),['remind me','timeout','fix','direct']);
  assert.deepEqual(out,[]);
  await send('fix');
  await send('hello','alice');
  assert.deepEqual(calls.slice(2).map(c=>c.path),['/v1/connectors/feishu/match','/v1/topics/start','/v1/topics/start']);
  assert.equal(calls[3].body.project_id,'p1');
  bind();
  await send('fix');
  assert.equal(calls[5].body.projects.length,3);
  assert.equal(calls[6].body.project_id,'p1');
  await send('which project');
  assert.deepEqual(state.get('message:reply1').choices,['p0','p1','p2']);
  await send('choose for me','alice');
  assert.equal(calls.at(-1).body.owner_intent,undefined);
  assert.equal(state.get('message:reply2').sender,'alice');
  const card={open_message_id:'reply2',open_chat_id:'group'};
  await dispatch('action',{context:card,operator:{open_id:'alice'},action:{value:{op:'pick',project:'p1'}}},context);
  assert.equal(calls.at(-1).body.project_id,'p1');
  snap.topics.push({id:'topic',project_id:'p1'});
  snap.tasks.push({id:'task',topic_id:'topic'});
  await send('continue',owner,{parent_id:'reply2',thread_id:'project-topic'});
  assert.equal(calls.at(-1).path,'/v1/tasks/task/reply');
  await dispatch('action',{context:card,operator:{open_id:owner},action:{value:{op:'stop'}}},context);
  assert.equal(calls.at(-1).path,'/v1/tasks/task/interrupt');
  assert.equal(sent.length,4);
  // A topic already identifies the owner's target, even when the same
  // wording in the main group would start a project task.
  bind('p1');
  const before=calls.length;
  await send('fix',owner,{thread_id:'topic'});
  assert.equal(calls.length,before);
  assert.equal(sent.at(-1).channel.routing,'session');
  await send('fix','alice',{thread_id:'topic'});
  assert.equal(calls.at(-1).path,'/v1/topics/start');
  route.project_ids=[];
  context.snap=undefined;
  await send('personal');
  await send('team','alice');
  assert.equal(sent.length,6);
  assert.equal(sent.at(-1).text,'personal');
});

test('one candidate bypasses the Agent, multiple candidates only expose their own context',async()=>{
  const {calls,out,input,bind}=projectHarness(5,'p3');
  bind('p2');
  await input();
  assert.deepEqual(calls.map(c=>c.path),['/v1/topics/start']);
  assert.equal(calls[0].body.project_id,'p2');
  bind('p2','p3');
  await input('next');
  assert.deepEqual(calls[1].body.projects.map(p=>p.id),['p2','p3']);
  assert.equal(calls[2].body.project_id,'p3');
  bind();
  await input('third');
  assert.equal(calls[3].body.projects.length,5);
  assert.equal(calls[4].body.project_id,'p3');
  assert.deepEqual(out,[]);
  const empty=projectHarness(0);
  await empty.input();
  assert.deepEqual(empty.calls,[]);
});

for(const count of [4,5,20])test('one-off choice by sender, inline progress and replay protection with '+count+' projects',async()=>{
  const {bot,state,out,calls,route,snap,input,bind}=projectHarness(count,'out-of-scope');
  await input();
  assert.equal(calls.length,1);
  const actions=JSON.parse(out[0].body.content).elements[1].actions;
  assert.equal(actions.length,count<=4?count:1);
  assert.equal(actions[0].tag,count<=4?'button':'select_static');
  if(count>4)assert.equal(actions[0].options.length,count);
  const action=count<=4?{value:actions[1].value}:{value:actions[0].value,option:actions[0].options[1].value};
  const context={open_message_id:'reply1',open_chat_id:'group'};
  const event={action,context,operator:{open_id:'alice'}};
  const dispatcher=events(env,owner,{id:'bot'},state,()=>route);
  const deliver=open_id=>dispatcher.invoke({schema:'2.0',header:{app_id:'app',tenant_key:'tenant',event_id:open_id,event_type:'card.action.trigger'},
    event:{...event,operator:{open_id}}},{needCheck:false});
  await deliver(owner);
  assert.equal(state.next(),undefined);
  await deliver('alice');
  assert.equal(state.next().id,'action:alice');
  await bot.action(route,snap,{...event,operator:{open_id:owner}});
  await bot.action(route,snap,{...event,context:{...context,open_chat_id:'another'}});
  bind('p0');
  await bot.action(route,snap,event);
  assert.equal(calls.length,1);
  bind();
  await bot.action(route,snap,JSON.parse(state.next().body).e);
  await bot.action(route,snap,event);
  assert.equal(calls.length,2);
  assert.equal(calls[1].path,'/v1/topics/start');
  assert.equal(calls[1].body.project_id,'p1');
  assert.equal(calls[1].body.source.external_id,'m');
  assert.equal(out[1].path,'/im/v1/messages/reply1');
  assert.equal(state.get('message:reply1').task,'task');
  assert.deepEqual(route.bindings,[]);
  snap.tasks.push({id:'task',topic_id:'topic',status:'completed',title:'Run'});
  snap.topics.push({id:'topic',project_id:'p1'});
  state.set('summary:task','done');
  await bot.sync(route,snap);
  assert.equal(out[2].path,'/im/v1/messages/reply1');
  assert.match(out[2].body.content,/done/);
  await input('next');
  assert.equal(calls[2].path,'/v1/connectors/feishu/match');
});

test('ambient uses the topic root, not the quoted reply or the command time',async()=>{
  const {bot,state}=harness();
  const m={...source('ask'),thread_id:'t',root_id:'root',parent_id:'reply',create_time:'9000'};
  const calls=[];
  const user=async path=>{
    calls.push(path);
    const text=(id,at,extra={})=>({...source(id),msg_type:'text',create_time:String(at),
      body:{content:JSON.stringify({text:id})},...extra});
    if(path.startsWith('/im/v1/messages/reply?'))return {items:[text('reply',8000,{thread_id:'t'})]};
    if(path.startsWith('/im/v1/messages/root?'))return {items:[text('root',4555,{thread_id:'t'})]};
    return {items:[text('later',4556),text('at',4555),text('before',4554),text('broken',4500,{body:{content:'?'}}),
      text('foreign',4300,{chat_id:'other'}),text('other-reply',4200,{thread_id:'other',root_id:'alert'}),
      text('alert',4100,{thread_id:'other'})]};
  };
  await bot.receive(m,'处理下这个',route,'user',user,{chat_mode:'group'});
  const r=state.command(bot.id('ask'));
  assert.equal(calls.length,1);
  const options={scope:'ambient',cursor:'previous + page'};
  const page=await bot.context(r,user,options);
  assert.deepEqual(page.items.map(i=>i.text),['alert','before']);
  const params=new URL(calls[2],'https://test.invalid').searchParams;
  assert.equal(params.get('container_id'),m.chat_id);
  assert.equal(params.get('end_time'),'5');
  assert.equal(params.get('only_thread_root_messages'),'true');
  assert.equal(params.get('page_token'),options.cursor);
  assert.ok((await bot.context({...r,group:false},user,options)).error);
  assert.ok((await bot.context({...r,thread:''},user,options)).error);
  assert.ok((await bot.context(r,async()=>({items:[]}),options)).error);
  assert.equal(calls.length,3);
});

test('quoted v2 card exposes visible fields, and only its own command can read the image',async()=>{
  const {bot,state,sent}=harness();
  const card={header:{title:{content:'告警'}},body:{elements:[
    {tag:'column_set',columns:[{elements:[{tag:'markdown',content:'接口超时'}]}]},
    {tag:'button',text:{content:'看详情'},url:'https://example.org',value:{text:'hidden'}},
    {tag:'img',img_key:'image',alt:{content:'截图'}}]}};
  const user=async()=>({items:[{...source('alert'),msg_type:'interactive',
    body:{content:JSON.stringify({user_dsl:JSON.stringify(card)})}}]});
  const reads=[];
  user.resource=async item=>{reads.push(item);return Buffer.from([255,216,255])};
  await bot.receive({...source('cmd'),parent_id:'alert'},'看一下',route,'user',user,{chat_mode:'group'});
  assert.equal(sent[0].chat.quote,'告警\n接口超时\n看详情\nhttps://example.org\n截图');
  assert.deepEqual(reads,[]);
  const attachment=sent[0].chat.quote_attachments[0].id;
  await bot.receive(source('another'),'再看看',route,'user',user,{chat_mode:'group'});
  assert.ok((await bot.context(state.command(sent[1].id),user,{attachment})).error);
  bot.cala=async(path,{name})=>{assert.equal(path,'/v1/attachments');return {name}};
  const image=await bot.context(state.command(sent[0].id),user,{attachment});
  assert.equal(image.file.name,'image.jpg');
  assert.deepEqual(reads,[{message:'alert',type:'image',key:'image'}]);
});

test('DM files and forwarded cards are data, not user commands',async()=>{
  const {bot,sent}=harness();
  const deliver=(type,body)=>dispatch('message',{sender:{sender_id:{open_id:owner}},
    message:{...source(type,'dm'),chat_type:'p2p',message_type:type,content:JSON.stringify(body)}},
    {route,personal:bot,profile:{id:'bot'}});
  await deliver('file',{file_name:'stop',file_key:'key'});
  await deliver('interactive',{title:'/ai stop',elements:[[{tag:'text',text:'请检查'}]]});
  assert.equal(sent[0].text,'查看这个附件');
  assert.equal(sent[0].chat.attachments[0].name,'stop');
  assert.equal(sent[1].text,'查看这张消息卡片');
  assert.equal(sent[1].chat.card,'/ai stop\n请检查');
});
