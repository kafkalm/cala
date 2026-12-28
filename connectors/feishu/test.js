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
    await assert.rejects(cala(route,{kind:'base',target:'unused',project_id:project}),/Expected chat/);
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
        return {scopes:[...manifest.scopes.tenant,'application:application:patch'].map(scope_name=>({scope_name,scope_type:'tenant',grant_status:1}))};
      }
      if(body?.callback){
        assert.equal(path,'/application/v7/applications/cli_test/config');
        assert.deepEqual(body.event,{subscription_type:'websocket',add_events:manifest.events.items.tenant});
        assert.deepEqual(body.callback,{callback_type:'websocket',add_callbacks:['card.action.trigger']});
        patched=true;return {};
      }
      if(path.includes('/applications/'))return {app:patched?{online_version_id:'v1',event:{subscription_type:'websocket',subscribed_events:manifest.events.items.tenant},callback:{callback_type:'websocket',subscribed_callbacks:manifest.callbacks.items}}:{}};
      assert.fail(path);
    };
    await assert.rejects(configure(dir,{},register,apiFor),/temporarily unavailable/);
    fail=false;
    const account=await configure(dir,{},register,apiFor);
    assert.equal(account.FEISHU_OWNER_OPEN_ID,'ou_owner');
    assert.equal(account.direct_messages_granted,true);
    if(process.platform!=='win32')assert.equal((await stat(join(dir,'feishu-account.json'))).mode&0o777,0o600);
    assert.ok(!(await readFile(join(dir,'feishu-status.json'),'utf8')).includes('test-secret'));
    await configure(dir,{},register,apiFor);assert.equal(calls,1);
    assert.deepEqual(manifest,{preset:false,scopes:{tenant:['application:application:self_manage','im:chat:read',
      'im:message.group_at_msg:readonly','im:message.p2p_msg:readonly','im:message:send_as_bot']},
      events:{items:{tenant:['im.message.receive_v1']}},callbacks:{items:['card.action.trigger']}});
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

test('background restore keeps legacy bots online, reconnect upgrades the same bot for DMs',async t=>{
  const {configure}=await import('./onboarding.js');
  const dir=await mkdtemp(join(tmpdir(),'cala-direct-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const saved={FEISHU_TENANT_KEY:'tenant',FEISHU_APP_ID:'cli_existing',FEISHU_OWNER_OPEN_ID:'owner'};
  await writeFile(join(dir,'feishu-account.json'),JSON.stringify(saved));
  assert.deepEqual(await configure(dir,{CALA_FEISHU_RESTORE:'1'},assert.fail,assert.fail),saved);
  const granted=['application:application:self_manage','im:chat:read','im:message.group_at_msg:readonly','im:message:send_as_bot'];
  const register=async opts=>{
    assert.equal(opts.appId,saved.FEISHU_APP_ID);
    assert.deepEqual(opts.addons.scopes.tenant.filter(s=>!granted.includes(s)),['im:message.p2p_msg:readonly']);
    granted.push('im:message.p2p_msg:readonly');
    return {client_id:opts.appId};
  };
  const apiFor=()=>async path=>{
    if(path==='/application/v6/scopes')return {scopes:granted.map(scope_name=>({scope_name,scope_type:'tenant',grant_status:1}))};
    assert.equal(path,'/application/v6/applications/cli_existing?lang=zh_cn');
    return {app:{online_version_id:'v1',event:{subscription_type:'websocket',subscribed_events:['im.message.receive_v1']},
      callback:{callback_type:'websocket',subscribed_callbacks:['card.action.trigger']}}};
  };
  const upgraded=await configure(dir,{},register,apiFor);
  assert.deepEqual(upgraded,{...saved,direct_messages_granted:true});
  assert.deepEqual(await configure(dir,{},assert.fail,assert.fail),upgraded);
});

test('a saved bot can finish authorization when only the published version lists events',async t=>{
  const {configure}=await import('./onboarding.js');
  const dir=await mkdtemp(join(tmpdir(),'cala-existing-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  await writeFile(join(dir,'feishu-account.json'),JSON.stringify({FEISHU_APP_ID:'cli_existing'}));
  let manifest,authorized=false,mode;
  const register=async opts=>{
    assert.equal(opts.appId,'cli_existing');
    manifest=opts.addons;
    assert.deepEqual(Object.keys(manifest.scopes),['tenant']);
    return {client_id:opts.appId};
  };
  const apiFor=()=>async(path,body,method)=>{
    if(path==='/application/v6/scopes'){
      const scopes=Object.entries(manifest?.scopes||{}).flatMap(([scope_type,items])=>
        items.map(scope_name=>({scope_type,scope_name,grant_status:1})));
      return {scopes:scopes.filter(s=>authorized||s.scope_name!=='im:message:send_as_bot')};
    }
    if(path==='/application/v6/applications/cli_existing?lang=zh_cn')return {app:{online_version_id:'v1',event:mode?{subscription_type:mode}:undefined,
      callback_info:{callback_type:'websocket',subscribed_callbacks:['card.action.trigger']}}};
    if(path==='/application/v6/applications/cli_existing/app_versions/v1?lang=zh_cn')
      return {app_version:{event_infos:[...manifest.events.items.tenant,'other.event'].map(event_type=>({event_type}))}};
    assert.fail('unexpected request '+path);
  };
  await assert.rejects(configure(dir,{},register,apiFor),/im:message:send_as_bot/);
  authorized=true;
  mode='webhook';
  await assert.rejects(configure(dir,{},assert.fail,apiFor),/长连接/);
  mode=undefined;
  const account=await configure(dir,{},assert.fail,apiFor);
  assert.equal(account.direct_messages_granted,true);
  assert.equal(account.FEISHU_TENANT_KEY,undefined);
});

test('Feishu permission failures show the API code and message instead of an object',async t=>{
  t.mock.method(globalThis,'fetch',async url=>url.includes('/auth/v3/')?
    Response.json({tenant_access_token:'fixture',expire:3600}):
    Response.json({code:99991672,msg:'Access denied: im:chat:read',error:{log_id:'opaque'}},{status:400}));
  const {feishu}=clients({CALA_TOKEN:'fixture'});
  await assert.rejects(feishu('/im/v1/chats/oc_test'),{code:99991672,message:'99991672 · Access denied: im:chat:read'});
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
    assert.equal(account.direct_messages_granted,true);
    assert.deepEqual(await configure(dir,{},assert.fail,apiFor),account);
    const upgraded=await configure(dir,{CALA_FEISHU_RADAR:'1'},async opts=>{
      assert.equal(opts.appId,'cli_lark');
      return register(opts);
    },apiFor);
    assert.equal(upgraded.radar_history_granted,true);
  }finally{await rm(dir,{recursive:true,force:true})}
});

test('Feishu and Lark route tokens, messages and attachments independently',async t=>{
  const requests=[];
  t.mock.method(globalThis,'fetch',async url=>{
    requests.push(url);
    if(url.includes('/resources/'))return new Response('file');
    return Response.json({tenant_access_token:'test',expire:3600,data:{}});
  });
  for(const [brand,domain] of [['lark','larksuite.com'],['feishu','feishu.cn']]){
    const {feishu}=clients({CALA_TOKEN:'fixture',FEISHU_BRAND:brand});
    await feishu('/im/v1/messages',{});
    await feishu.resource({message:'msg',key:'file',type:'file'});
    const base='https://open.'+domain+'/open-apis';
    assert.deepEqual(requests.splice(0),[base+'/auth/v3/tenant_access_token/internal',base+'/im/v1/messages',base+'/im/v1/messages/msg/resources/file?type=file']);
  }
});
