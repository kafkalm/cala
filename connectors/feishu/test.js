import test from 'node:test';
import {coreAddress} from '../shared/test-core.js';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {once} from 'node:events';
import {messageInput,quotedResources} from './message-input.js';
import {Chat} from './chat.js';
import {Base} from './base.js';
import {openState} from './state.js';
import {clients} from './client.js';

test('real Cala Core: bind, create topic, run, approve from Feishu, reject stale card, detach',async()=>{
  const root=fileURLToPath(new URL('../../',import.meta.url));
  const dir=await mkdtemp(join(tmpdir(),'cala-feishu-'));
  const env={...process.env,CALA_DATA_DIR:dir,CALA_TOKEN:'test-fixture-cala-feishu-token-000000',CALA_LISTEN:'127.0.0.1:0',CALA_CODEX_BIN:join(root,'scripts/fixtures/codex.py')};
  const host=spawn(join(root,'target/debug/cala-core'),[],{env,stdio:['ignore','ignore','pipe']});
  const exited=once(host,'exit');
  try{
    env.CALA_URL=await coreAddress(host);
    const {cala}=clients(env,dir), state=openState(':memory:');
    let seq=0;
    const chat=new Chat(cala,async()=>({message_id:'msg'+ ++seq}),state);
    const group='oc_test', project='inspiration', route='/v1/connectors/feishu/bindings';
    await writeFile(join(dir,'feishu-account.json'),'{}');
    await chat.input(group,'',null,'choose',{op:'bind',project});
    const [binding]=(await cala(route)).bindings;
    const snapshot=()=>cala('/v1/snapshot');
    await chat.input(group,'approve',null,'topic');
    const draft=state.get('card:'+group+':draft:'+group+':topic').id;
    await chat.input(group,'',draft,'save',{op:'save',host:'local',project});
    const snap=await snapshot();
    await chat.sync(binding,snap);
    const msg=state.get('card:'+group+':topic:'+snap.topics[0].id).id;
    await chat.input(group,'',msg,'run',{op:'run'});
    for(let i=0;i<100 && !(await snapshot()).requests.length;i++)await new Promise(r=>setTimeout(r,30));
    const waiting=await snapshot();assert.equal(waiting.requests.length,1);
    await chat.sync(binding,waiting);
    const request=waiting.requests[0];
    const approval=state.get('card:'+group+':request:'+request.id).id;
    const action={op:'answer',response:{kind:'approval',action_id:'accept'}};
    await chat.input(group,'',approval,'answer',action);
    await assert.rejects(chat.input(group,'',approval,'again',action));
    await cala(route+'/'+project+'/chat',undefined,'DELETE');
    assert.deepEqual((await cala(route)).bindings,[]);
  }finally{host.kill();await exited;await rm(dir,{recursive:true,force:true})}
});
test('Base backfill, stable references, owned row import and optimistic rename',async()=>{
  const state=openState(':memory:');
  state.set('schema:base',{topics:'topics',tasks:'tasks'});
  let seq=0;const calls=[],commands=[];
  const feishu=async(path,body,method)=>{
    calls.push([path,body,method]);
    if(!body)return {record:{fields:{'标题':'新标题'}}};
    return {record:{record_id:'rec'+ ++seq}};
  };
  const base=new Base(feishu,async(...args)=>{commands.push(args);return {id:'newtopic'}},state);
  state.set('project-field:base',true);
  const binding={target:'base',space_id:'s',project_id:'p'},snap={projects:[{id:'p',name:'P',space_id:'s'}],topics:[{project_id:'p',id:'t',title:'Title'}],tasks:[{id:'a',topic_id:'t',title:'Run',status:'running'}]};
  await base.sync(binding,snap);await base.sync(binding,snap);
  assert.equal(calls.length,2);assert.deepEqual(calls[1][1].fields.Topic,['rec1']);
  const edit=record_id=>base.edited(binding,{table_id:'topics',action_list:[{action:'record_edited',record_id}]});
  await edit('rec1');assert.deepEqual(commands[0],['/v1/topics/t',{project_id:'p',previous:'Title',title:'新标题'},'PATCH']);
  await edit('external');await edit('external');
  assert.equal(commands.filter(c=>c[0]==='/v1/topics').length,1);
});

test('Space Base includes its projects, preserves edited project and imports into Inspiration',async()=>{
  const state=openState(':memory:');
  state.set('schema:base',{topics:'topics',tasks:'tasks'});
  state.set('project-field:base',true);
  const writes=[],commands=[];
  const base=new Base(async(path,body)=>{
    if(!body)return {record:{fields:{'标题':'Renamed'}}};
    writes.push(body.fields);return {record:{record_id:'row'+writes.length}};
  },async(...args)=>{commands.push(args);return {id:'imported'}},state);
  const binding={target:'base',space_id:'studio',project_id:'inbox'};
  const projects=[{id:'inbox',name:'Inspiration',space_id:'studio'},{id:'tools',name:'Tools',space_id:'studio'},{id:'other',space_id:'personal'}];
  await base.sync(binding,{projects,topics:projects.map(p=>({id:'t-'+p.id,project_id:p.id,title:p.id})),tasks:[]});
  assert.deepEqual(writes.map(r=>r.Project),['Inspiration','Tools']);
  await base.edited(binding,{table_id:'topics',action_list:['row2','fresh'].map(record_id=>({action:'record_edited',record_id}))});
  assert.deepEqual(commands.map(c=>c[1].project_id),['tools','inbox']);
});

test('official SDK routes owner-only events and repeated deliveries enter the inbox once',async()=>{
  const {events}=await import('./events.js');
  const state=openState(':memory:');
  const dispatcher=events({FEISHU_TENANT_KEY:'tenant',FEISHU_APP_ID:'app'},'owner',{id:'bot'},state);
  const event={sender:{sender_id:{open_id:'other'}},message:{message_id:'m',message_type:'text',chat_type:'group',mentions:[{id:{open_id:'bot'}}]}};
  const wire={schema:'2.0',header:{event_id:'evt',event_type:'im.message.receive_v1',tenant_key:'tenant',app_id:'app'},event};
  const deliver=()=>dispatcher.invoke(wire,{needCheck:false});
  await deliver();assert.equal(state.next(),undefined);
  event.sender.sender_id.open_id='owner';
  await deliver();await deliver();assert.equal(state.next().id,'message:m');
  state.mark('message:m','done');assert.equal(state.next(),undefined);
  // A first mention can arrive while the initial identity request is still pending.
  const identity=Promise.withResolvers();
  const cold=events({FEISHU_TENANT_KEY:'tenant',FEISHU_APP_ID:'app'},'owner',{identified:identity.promise},state);
  const early={...wire,event:{...event,message:{...event.message,message_id:'early'}},header:{...wire.header,event_id:'early'}};
  await cold.invoke(early,{needCheck:false});
  assert.equal(state.next(),undefined);
  identity.resolve('bot');
  await Promise.resolve();
  assert.equal(state.next().id,'message:early');
});

test('QR setup provisions the manifest, keeps credentials on Host, resumes same application',async()=>{
  const {configure}=await import('./onboarding.js');
  const {readFile,stat}=await import('node:fs/promises');
  const dir=await mkdtemp(join(tmpdir(),'cala-device-'));
  let calls=0,manifest,patched=false,fail=true;
  try{
    const register=async opts=>{
      calls++;
      assert.ok(!opts.createOnly);
      assert.equal(opts.appId,undefined);
      manifest=opts.addons;
      opts.onQRCodeReady({url:'https://accounts.feishu.cn/mock',expireIn:300});
      const status=JSON.parse(await readFile(join(dir,'feishu-status.json')));
      assert.equal(status.phase,'scan');
      assert.equal(status.qr.length,status.size**2);
      return {client_id:'cli_test',client_secret:'test-secret',user_info:{open_id:'ou_owner'}};
    };
    const apiFor=()=>async(path,body)=>{
      if(path==='/application/v6/scopes'){
        if(fail)throw Error('temporarily unavailable');
        return {scopes:Object.entries(manifest.scopes).flatMap(([type,items])=>items.map(scope_name=>({scope_name,scope_type:type,grant_status:1})))};
      }
      if(body?.callback){assert.equal(body.callback.callback_type,'websocket');assert.deepEqual(body.callback.subscribed_callbacks,['card.action.trigger']);patched=true;return {}}
      if(path.includes('/applications/'))return {app:patched?{online_version_id:'v1',event:{subscription_type:'websocket',subscribed_events:manifest.events.items.tenant},callback:{callback_type:'websocket',subscribed_callbacks:manifest.callbacks.items}}:{}};
      if(path.includes('/tenant/query'))return {tenant:{tenant_key:'ten'}};
      assert.fail(path);
    };
    await assert.rejects(configure(dir,{},register,apiFor),/temporarily unavailable/);
    fail=false;
    const account=await configure(dir,{},register,apiFor);
    assert.equal(account.FEISHU_OWNER_OPEN_ID,'ou_owner');
    assert.equal(account.FEISHU_TENANT_KEY,'ten');
    if(process.platform!=='win32')assert.equal((await stat(join(dir,'feishu-account.json'))).mode&0o777,0o600);
    assert.ok(!(await readFile(join(dir,'feishu-status.json'),'utf8')).includes('test-secret'));
    await configure(dir,{},register,apiFor);assert.equal(calls,1);
    assert.ok(manifest.scopes.tenant.includes('im:chat:read'));
    assert.ok(!manifest.scopes.tenant.includes('im:message.group_msg'));
    const upgrade=async opts=>{
      calls++;
      assert.equal(opts.appId,'cli_test');
      assert.ok(!opts.createOnly);
      manifest=opts.addons;
      assert.ok(manifest.scopes.tenant.includes('im:message.group_msg'));
      assert.ok(manifest.scopes.tenant.includes('im:message:readonly'));
      return {client_id:'cli_test'};
    };
    const upgraded=await configure(dir,{CALA_FEISHU_RADAR:'1'},upgrade,apiFor);
    assert.equal(upgraded.radar_history_granted,true);
    await configure(dir,{CALA_FEISHU_RADAR:'1'},upgrade,apiFor);
    assert.equal(calls,2);
  }finally{await rm(dir,{recursive:true,force:true})}
});

test('Feishu preserves the original inline image and owner-quoted file',async()=>{
  const {text,resources}=messageInput({message_id:'m',message_type:'post',mentions:[{key:'@_user',id:{open_id:'bot'}}],
    content:JSON.stringify({content:[[{tag:'text',text:'@_user 修好这里'},{tag:'img',image_key:'img'}]]})},'bot');
  assert.equal(text,'修好这里');
  assert.deepEqual(resources.map(r=>[r.message,r.key,r.type]),[['m','img','image']]);
  const quoted={chat_id:'chat',sender:{id:'owner'},msg_type:'file',message_id:'parent',body:{content:'{"file_key":"k","file_name":"bug.pdf"}'}};
  const api=async()=>({items:[quoted]});
  assert.equal((await quotedResources({parent_id:'parent',chat_id:'chat'},'owner',api))[0].name,'bug.pdf');
  assert.deepEqual(await quotedResources({parent_id:'parent',chat_id:'other'},'owner',api),[]);
});

test('shared request cards answer multiple questions without provider JSON',async()=>{
  const {approval,answerText}=await import('./cards.js');
  const q={id:'q0',text:'Channels?',mode:'multiple',allow_text:true,options:[{id:'o0',label:'X, social'},{id:'o1',label:'Email'}]};
  const r={id:'r',interaction:{kind:'question',questions:[q,{id:'q1',text:'Why?',mode:'text',options:[],allow_text:true}]}};
  assert.match(JSON.stringify(approval(r)),/#1 X, social/);
  assert.deepEqual(answerText(r,'#1 #2\nFor feedback'),{kind:'question',answers:[{question_id:'q0',option_ids:['o0','o1']},{question_id:'q1',text:'For feedback'}]});
  q.secret=true;
  assert.doesNotMatch(JSON.stringify(approval(r)),/Channels/);
  assert.throws(()=>answerText(r,'secret'),/私密/);
});

test('Lark grant and additional permissions stay on Lark after restart',async()=>{
  const {configure}=await import('./onboarding.js');
  const {readFile}=await import('node:fs/promises');
  const dir=await mkdtemp(join(tmpdir(),'cala-lark-'));
  let manifest;
  const register=async opts=>{
    assert.equal(opts.domain,'accounts.larksuite.com');
    assert.ok(!opts.createOnly);
    manifest=opts.addons;
    opts.onStatusChange({status:'domain_switched'});
    return {client_id:'cli_lark',client_secret:'test',user_info:{open_id:'ou_owner',tenant_brand:'lark'}};
  };
  const apiFor=env=>{
    assert.equal(env.FEISHU_BRAND,'lark');
    return async path=>{
      if(path==='/application/v6/scopes')return {scopes:Object.entries(manifest.scopes).flatMap(([scope_type,items])=>items.map(scope_name=>({scope_name,scope_type,grant_status:1})))};
      if(path.includes('/applications/'))return {app:{online_version_id:'v1',event:{subscription_type:'websocket',subscribed_events:manifest.events.items.tenant},callback:{callback_type:'websocket',subscribed_callbacks:manifest.callbacks.items}}};
      if(path.includes('/tenant/query'))return {tenant:{tenant_key:'lark-tenant'}};
      assert.fail(path);
    };
  };
  try{
    await assert.rejects(configure(dir,{FEISHU_BRAND:'lark'},async()=>({user_info:{tenant_brand:'feishu'}}),apiFor),/Lark/);
    await assert.rejects(readFile(join(dir,'feishu-account.json')),{code:'ENOENT'});
    await assert.rejects(configure(dir,{},async opts=>{
      opts.onStatusChange({status:'domain_switched'});
      return {user_info:{open_id:'ou_owner'}};
    },apiFor),/飞书/);
    const account=await configure(dir,{FEISHU_BRAND:'lark'},register,apiFor);
    assert.equal(account.FEISHU_TENANT_KEY,'lark-tenant');
    assert.deepEqual(await configure(dir,{},assert.fail,apiFor),account);
    const upgraded=await configure(dir,{CALA_FEISHU_RADAR:'1'},async opts=>{
      assert.equal(opts.appId,'cli_lark');
      return register(opts);
    },apiFor);
    assert.equal(upgraded.radar_history_granted,true);
  }finally{await rm(dir,{recursive:true,force:true})}
});

test('Feishu and Lark route tokens, messages, attachments and Base URLs independently',async t=>{
  const requests=[];
  t.mock.method(globalThis,'fetch',async url=>{
    requests.push(url);
    if(url.includes('/resources/'))return new Response('file');
    return Response.json({tenant_access_token:'test',expire:3600,data:{}});
  });
  for(const [brand,domain,other] of [['lark','larksuite.com','feishu.cn'],['feishu','feishu.cn','larksuite.com']]){
    const {feishu}=clients({CALA_TOKEN:'fixture',FEISHU_BRAND:brand});
    await feishu('/im/v1/messages',{});
    await feishu.resource({message:'msg',key:'file',type:'file'});
    const base='https://open.'+domain+'/open-apis';
    assert.deepEqual(requests.splice(0),[base+'/auth/v3/tenant_access_token/internal',base+'/im/v1/messages',base+'/im/v1/messages/msg/resources/file?type=file']);
    const chat=new Chat(async (_path,body)=>assert.equal(body.target,'Abc123'),feishu,openState(':memory:'));
    await chat.attachBase('https://team.'+domain+'/base/Abc123?table=team','personal');
    await assert.rejects(chat.attachBase('https://team.'+other+'/base/Abc123','personal'),/Base/);
  }
});
