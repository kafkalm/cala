import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {openState} from './state.js';
import {events} from './events.js';
import {userAuth} from './user-auth.js';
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

test('only owner can mention the home bot; team members can address the project bot but cannot approve',async()=>{
  const state=openState(':memory:');
  const config={role:'personal'};
  const dispatcher=events(env,owner,{id:'bot'},state,()=>config);
  const sender={sender_id:{open_id:'other'},sender_type:'user',tenant_key:'tenant'};
  const header={app_id:'app',tenant_key:'tenant',event_id:'event',event_type:'im.message.receive_v1'};
  const message={...source('m'),message_type:'text',chat_type:'group',mentions:[{id:{open_id:'bot'}}]};
  const deliver=()=>dispatcher.invoke({schema:'2.0',header,event:{message,sender}},{needCheck:false});
  await deliver();assert.equal(state.next(),undefined);
  config.role='project';config.project_ids=['p'];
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
  assert.deepEqual(out,[{path:'/im/v1/messages?receive_id_type=open_id',body:{
    receive_id:owner,msg_type:'text',content:JSON.stringify({text:'已完成'}),uuid:sent[0].id}}]);
  assert.equal(state.command(sent[0].id).phase,'sent');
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

test('owner search filters external, echoes, mentions and unbound groups; rich text works without bot membership',async()=>{
  const {bot,state,out,sent,results}=harness();
  const now=Date.now();
  const messages=['ok','external','other','plain','rich','echo','mention','unbound'].map(id=>({
    ...source(id,id),create_time:String(now),sender:{id:id==='other'?'someone':owner},
    msg_type:id==='rich'?'post':'text',mentions:id==='mention'?[{}]:[],
    body:{content:JSON.stringify(id==='rich'?{content:[[{tag:'text',text:'/ai check'}]]}:{text:id==='plain'?'say /ai hi':'/ai hi'})}
  }));
  state.set('out:echo',true);
  const user=Object.assign(async(path,body)=>{
    if(path.includes('/search')){
      assert.deepEqual(body.filter.from_ids,[owner]);
      return {items:messages.map(m=>({meta_data:{message_id:m.message_id}}))};
    }
    if(path.includes('/mget'))return {items:messages};
    if(path.includes('/chats/'))return {external:path.endsWith('external'),chat_mode:/rich|unbound/.test(path)?'group':'p2p'};
    throw Error('unexpected API');
  },{since:now-5000,canSend:false});
  for(let i=0;i<2;i++)await bot.search(user,route,[{kind:'chat',target:'rich'}]);
  assert.deepEqual(sent.map(s=>s.text),['hi','check']);
  results.set(bot.id('rich'),{reply:'answer'});
  await bot.poll(route,user);
  assert.equal(out[0].body.open_id,owner);
  assert.equal(state.command(bot.id('rich')).phase,'private');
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
  assert.deepEqual(stopped,['/v1/connectors/feishu/requests/'+bot.id('b')]);
  assert.equal(state.command(bot.id('a')).phase,'running');
});

test('user OAuth must match owner and app; no credentials in status; disconnect clears local user grant',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-oauth-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const status=async()=>JSON.parse(await readFile(join(dir,'feishu-user-status.json'),'utf8'));
  t.mock.method(globalThis,'fetch',async (url,options)=>{
    assert.equal(options.body.get('client_id'),'app');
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
    if(path.endsWith('/match'))return {project_id:decision};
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
