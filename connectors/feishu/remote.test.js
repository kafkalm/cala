import test from 'node:test';
import {coreAddress} from '../shared/test-core.js';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdir,symlink,mkdtemp,readFile,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {once} from 'node:events';
import {clients} from './client.js';
import {Chat} from './chat.js';
import {configure} from './onboarding.js';
import {botProfile,profileInterval,chatProfiles} from './profile.js';
import {openState} from './state.js';
import {Personal} from './personal.js';
import {syncBindings} from '../shared/sync.js';
import {SlackChat} from '../slack/channel.js';

async function start(t,overrides={}){
  const root=fileURLToPath(new URL('../../',import.meta.url));
  const dir=await mkdtemp(join(tmpdir(),'cala-route-'));
  const env={...process.env,CALA_DATA_DIR:dir,CALA_TEST_BOT_THREAD:join(dir,'thread'),CALA_LISTEN:'127.0.0.1:0',CALA_TOKEN:crypto.randomUUID(),CALA_CODEX_BIN:join(root,'scripts/fixtures/codex.py')};
  const proc=spawn(join(root,'target/debug/cala-core'),[],{env:{...env,...overrides},stdio:['ignore','ignore','pipe']});
  const exited=once(proc,'exit');
  t.after(async()=>{proc.kill();await exited;await rm(dir,{recursive:true,force:true})});
  env.CALA_URL=await coreAddress(proc);
  return {...clients(env,dir),url:env.CALA_URL,dir,env};
}

test('Core installs only the selected connector without npm or node on PATH',async t=>{
  const dirForNode=await mkdtemp(join(tmpdir(),'cala-runtime-'));
  t.after(()=>rm(dirForNode,{recursive:true,force:true}));
  const bin=join(dirForNode,'nvm/versions/node',process.version,'bin');
  await mkdir(bin,{recursive:true});
  await symlink(process.execPath,join(bin,'node'));
  const {dir,cala}=await start(t,{PATH:'',NODE_PATH:'',NVM_DIR:join(dirForNode,'nvm')});
  // Stop at credential validation before making any requests to Feishu.
  await writeFile(join(dir,'feishu-account.json'),JSON.stringify({direct_messages_granted:true,FEISHU_APP_ID:''}));
  const list='/v1/connectors/installations', install='/v1/connectors/feishu/install';
  assert.deepEqual(await cala(list),{feishu:false,slack:false});
  await assert.rejects(cala('/v1/connectors/unknown/install',{}),/Unknown connector/);
  await assert.rejects(cala('/v1/connectors/feishu/setup',{}),/Install the feishu/);
  assert.deepEqual(await cala(install,{}),{feishu:true,slack:false});
  assert.deepEqual(await cala(list),{feishu:true,slack:false});
  const setup='/v1/connectors/feishu/setup';
  let status=await cala(setup,{});
  for(let i=0;i<100 && status.phase==='starting';i++){
    await new Promise(resolve=>setTimeout(resolve,30));
    status=await cala(setup);
  }
  assert.equal(status.message,'Missing FEISHU_APP_ID');
  assert.deepEqual(await readFile(join(dir,'extensions/connectors/feishu-worker.mjs')),await readFile(new URL('../dist/feishu-worker.mjs',import.meta.url)));
});

for(const platform of ['feishu','slack'])test(platform+' routes draft, duplicate start and approval to the paired Core',async t=>{
  const home=await start(t),executor=await start(t);
  const qr=await executor.cala('/v1/pairing/invites',{local_url:executor.url});
  const {host_id:host}=await home.cala('/v1/peers',{name:'Linux',device_name:'Mini',qr_payload:qr.qr_payload});
  const remote=await executor.cala('/v1/projects',{name:'Linux checkout'});
  const state=openState(':memory:');
  let n=0;
  if(platform==='slack')await home.cala('/v1/connectors/slack/setup',{app_token:'fixture-app',bot_token:'fixture-bot',owner_id:'fixture-owner'},'PUT');
  if(platform==='feishu')await writeFile(join(home.dir,'feishu-account.json'),'{}');
  const chat=platform==='slack'?new SlackChat(home.cala,{chat:{postMessage:async()=>({ts:String(++n)}),update:async p=>({ts:p.ts})}},state,'workspace','default'):
    new Chat(home.cala,async()=>({message_id:String(++n)}),state,'bot');
  const group='group', anchor='inspiration';
  const msg=key=>state.get('card:'+group+':'+key).id;
  await chat.input(group,'',null,'bind',{op:'bind',project:anchor});
  await chat.input(group,'approve',null,'goal');
  const draft=msg('draft:'+group+':goal');
  const act=(op,more={})=>chat.input(group,'',draft,crypto.randomUUID(),{op,...more});
  await act('devices');
  await act('device',{host});
  await act('project',{host,project:remote.id});
  assert.equal((await executor.cala('/v1/snapshot')).topics.length,0);
  await act('prefer',{host,project:remote.id});
  await act('start',{host,project:remote.id});
  await act('start',{host,project:remote.id});
  const binding={kind:'chat',project_id:anchor,target:group};
  let snap;
  for(let i=0;i<150;i++){
    snap=await executor.cala('/v1/snapshot');
    if(snap.requests.length)break;
    await new Promise(r=>setTimeout(r,30));
  }
  assert.equal(snap.topics.length,1);
  assert.equal(snap.tasks.length,1);
  assert.equal(snap.topics[0].project_id,remote.id);
  assert.equal((await home.cala('/v1/snapshot')).tasks.length,0);
  await syncBindings(chat,[binding],await home.cala('/v1/snapshot'));
  const request=snap.requests[0], approval=msg('request:'+host+':'+request.id);
  await assert.rejects(chat.input('other','',approval,'bad',{op:'answer',response:{kind:'approval',action_id:'accept'}}));
  await chat.input(group,'',approval,'approve',{op:'answer',response:{kind:'approval',action_id:'accept'}});
  assert.equal((await executor.cala('/v1/snapshot')).requests.length,0);
  await assert.rejects(chat.input(group,'',approval,'old',{op:'answer',response:{kind:'approval',action_id:'accept'}}));
  await chat.input(group,'next',null,'next');
  await chat.input(group,'',msg('draft:'+group+':next'),'save',{op:'save',host,project:remote.id});
  assert.equal((await executor.cala('/v1/snapshot')).tasks.length,1);
});

test('connector hosting is local, setup responses omit Slack secrets, and disabled installations stay idle',async t=>{
  const mini=await start(t);
  const setup='/v1/connectors/slack/setup';
  assert.deepEqual(await mini.cala(setup),{configured:false,enabled:false,running:false});
  const status=await mini.cala(setup,{app_token:'fixture-app',bot_token:'fixture-bot',owner_id:'fixture-owner'},'PUT');
  assert.deepEqual(status,{configured:true,enabled:false,running:false});
  await mini.cala(setup,undefined,'DELETE');
  assert.equal((await mini.cala(setup)).running,false);
  await mini.cala('/v1/connectors/feishu/setup',undefined,'DELETE');
  assert.equal((await mini.cala('/v1/connectors/feishu/setup')).phase,'idle');
});

test('a task created on the execution host publishes to a selected connection on its peer',async t=>{
  const owner=await start(t),executor=await start(t);
  const pair=async(from,to,name)=>{
    const {qr_payload}=await to.cala('/v1/pairing/invites',{local_url:to.url});
    return (await from.cala('/v1/peers',{name,device_name:'Test',qr_payload})).host_id;
  };
  const ownerId=await pair(executor,owner,'Mini'),host=await pair(owner,executor,'Book');
  const added=await owner.cala('/v1/connectors/feishu/accounts',{name:'Review'});
  const channel={host:'',project:'inspiration',space:'personal',platform:'feishu',account:ownerId+'/'+added.id,target:'oc_fixture'};
  await assert.rejects(executor.cala('/v1/connector-channels',channel),/Connect this Feishu/);
  await assert.rejects(owner.cala('/v1/connector-channels',{...channel,host,account:'default'}),/Connect this Feishu/);
  const folder=join(owner.dir,'feishu-accounts',added.id);
  await mkdir(folder,{recursive:true});
  await writeFile(join(folder,'feishu-account.json'),'{}');
  const catalog=await executor.cala('/v1/hosts/'+ownerId+'/connection-catalog');
  assert.equal(catalog.host_id,ownerId);
  assert.deepEqual(catalog.feishu.map(row=>row.id),[added.id]);
  const account=added.id, connection=ownerId+'/'+account;
  const space=await executor.cala('/v1/spaces',{name:'Work'});
  const project=await executor.cala('/v1/projects',{space_id:space.id,name:'Mobile'});
  const endpoint='/v1/connectors/feishu/route?account='+account;
  assert.ok((await owner.cala(endpoint)).projects.some(p=>p.id===project.id));
  await owner.cala(endpoint,{role:'project',project_ids:[project.id]});
  await executor.cala('/v1/connector-channels',{host:'',project:project.id,space:space.id,platform:'feishu',account:connection,target:'oc_fixture'});
  const second=await executor.cala('/v1/projects',{space_id:space.id,name:'Other'});
  const more={host:'',project:second.id,space:space.id,platform:'feishu',account:connection,target:'oc_fixture'};
  await executor.cala('/v1/connector-channels',more);
  await executor.cala('/v1/connector-channels',{...more,target:'oc_other'});
  const names=chatProfiles(folder,async path=>({name:'群 '+path.split('/').at(-1),avatar:'https://example.org'+path}));
  const refresh=async()=>names.refresh(await owner.cala('/v1/connectors/feishu/bindings?account='+account));
  await refresh();
  for(const query of ['?project='+second.id,'?host='+ownerId+'&account='+account+'&project='+second.id]){
    const rows=await executor.cala('/v1/external-channels'+query);
    assert.equal(rows.length,2);
    for(const row of rows){
      assert.equal(row.name,'群 '+row.target);
      assert.equal(row.avatar,'https://example.org/im/v1/chats/'+row.target);
    }
  }
  const route=await owner.cala(endpoint);
  assert.ok(route.project_ids.includes(second.id));
  assert.deepEqual(route.group_names,{oc_fixture:'群 oc_fixture',oc_other:'群 oc_other'});
  assert.deepEqual(route.projects.find(p=>p.id===second.id).groups,['oc_fixture','oc_other']);
  await executor.cala('/v1/connector-channels',{...more,action:'remove'});
  assert.deepEqual((await executor.cala('/v1/external-channels?project='+second.id)).map(b=>b.target),['oc_other']);
  await owner.cala(endpoint,{role:'project',project_ids:[project.id]});
  assert.deepEqual(await executor.cala('/v1/external-channels?project='+second.id),[]);
  const {topic}=await executor.cala('/v1/topics/start',{project_id:project.id,title:'Green build',prompt:'hello'});
  const state=openState(':memory:');let n=0;
  const chat=new Chat(owner.cala,async()=>({message_id:String(++n)}),state,'fake');
  chat.connection={platform:'feishu',account};
  const snap=await owner.cala('/v1/snapshot');
  await syncBindings(chat,[],snap);
  const ref=state.get('card:oc_fixture:topic:'+host+':'+topic.id);
  assert.ok(ref?.id);
  assert.equal(state.get('message:'+ref.id).host,host);
  // Personal starts with only the default account selected.
  await owner.cala('/v1/spaces/personal',{connections:{feishu:[account]}},'PATCH');
  await owner.cala('/v1/connectors/feishu/bindings',{account,project_id:'inspiration',kind:'chat',target:'oc_fixture'});
  const {ProjectBot}=await import('./project.js');
  const bot=new ProjectBot(chat);
  const mixed=await owner.cala('/v1/connectors/feishu/bindings?account='+account);
  const mixedBoard=await bot.board(mixed,await owner.cala('/v1/snapshot'));
  assert.deepEqual(new Set(bot.candidates(mixed.route,mixedBoard,'oc_fixture').map(p=>p.id)),new Set(['inspiration',project.id]));
  await executor.cala('/v1/topics',{project_id:project.id,title:'Should stay private'});
  const count=n;
  await syncBindings(chat,await chat.bindings(),snap);
  assert.equal(n,count);
  await owner.cala('/v1/connectors/feishu/bindings/inspiration/chat',undefined,'DELETE');
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:[],slack:null}},'PATCH');
  await executor.cala('/v1/spaces/'+space.id,{connections:{slack:[]}},'PATCH');
  assert.deepEqual(await chat.remoteChannels(),[]);
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:null}},'PATCH');
  assert.equal((await chat.remoteChannels()).length,1);
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:[]}},'PATCH');
  await assert.rejects(chat.input('oc_fixture','continue',ref.id,'after-unbind'),/失效/);
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:null}},'PATCH');
  const remote={...more,host,account,space:'personal',target:'oc_remote'};
  await owner.cala('/v1/connector-channels',remote);
  await owner.cala('/v1/connector-channels',{...remote,target:'oc_remote_b'});
  await owner.cala('/v1/connector-channels',{...remote,project:project.id});
  await owner.cala('/v1/connector-channels',{...remote,action:'remove'});
  const remoteRows=()=>owner.cala('/v1/connector-channels?host='+host+'&platform=feishu');
  await refresh();
  const named=await remoteRows();
  assert.equal(named.length,2);
  for(const row of named)assert.equal(row.name,'群 '+row.target);
  assert.deepEqual((await owner.cala(endpoint)).group_names,{oc_fixture:'群 oc_fixture',oc_remote:'群 oc_remote',oc_remote_b:'群 oc_remote_b'});
  const radar='/v1/projects/'+project.id+'/radar/';
  await executor.cala(radar+'sources',{kind:'feishu'});
  assert.deepEqual((await executor.cala(radar+'channels/feishu')).sources.map(s=>[s.account,s.target]).sort(),
    [[connection,'oc_fixture'],[connection,'oc_remote']]);
  const readGroup=()=>owner.cala('/v1/connectors/feishu/history',{host,account,project:project.id,target:'oc_remote',since:0,window:{end:1}});
  await assert.rejects(readGroup(),/FEISHU_APP_ID|Connect Feishu account first/);
  chat.role='project';
  const config=await owner.cala('/v1/connectors/feishu/bindings?account='+account);
  const board=await bot.board(config,await owner.cala('/v1/snapshot'));
  await bot.input(config.route,board,{chat_id:'oc_remote_b',message_id:'request'},'hello',[],'user');
  assert.ok((await executor.cala('/v1/snapshot')).topics.some(t=>t.project_id===second.id));
  await owner.cala(endpoint,{role:'personal'});
  assert.equal((await remoteRows()).length,2);
  await executor.cala('/v1/connector-channels',more);
  assert.equal((await owner.cala(endpoint)).role,'personal');
  await owner.cala(endpoint,{project_ids:[]});
  assert.deepEqual(await remoteRows(),[]);
  await assert.rejects(readGroup(),/no longer bound/);
  assert.deepEqual(await executor.cala('/v1/external-channels?project='+project.id),[]);

});

test('first granted scan can bind Personal, cancelled scans and other accounts leave its scope alone',async t=>{
  const {env,dir,cala}=await start(t);
  await cala('/v1/connectors/feishu/install',{});
  const accounts='/v1/connectors/feishu/accounts';
  const setup='/v1/connectors/feishu/setup?draft=default';
  const visible=async()=> (await cala('/v1/connection-catalog')).feishu;
  assert.deepEqual(await visible(),[]);
  await cala(setup,{});
  await cala(setup,undefined,'DELETE');
  assert.deepEqual(await visible(),[]);
  await assert.rejects(cala(accounts,{draft:'default',name:'Unconfirmed'}),/Authorization pending/);

  // Only the external grant and Feishu metadata are fixtures. Use Core for enrollment and binding.
  const grant=async()=>({client_id:'cli_local',client_secret:'test-secret',user_info:{open_id:'ou_owner'}});
  let finish,calls=0;
  const waiting=new Promise(resolve=>{finish=resolve});
  const apiFor=()=>async path=>{
    if(path==='/bot/v3/info'){calls++;return waiting}
    throw Error('Approval pending');
  };
  await assert.rejects(configure(dir,{...env,CALA_FEISHU_DRAFT:'1',CALA_FEISHU_ACCOUNT:'default'},grant,apiFor),/Approval pending/);
  const profile=botProfile(dir,'cli_local',apiFor());
  const background=profile.refresh();
  assert.equal((await visible())[0].name,'Cala');
  const settings='/v1/connection-catalog?profiles=true';
  await Promise.all(Array.from({length:8},()=>cala(settings)));
  const request=await cala('/v1/connectors/feishu/bindings?account=default');
  assert.ok(request.profile_requested_at>0);
  assert.equal(profile.refresh(request.profile_requested_at),background);
  finish({bot:{open_id:'ou_bot',app_name:'Design team',avatar_url:'https://example.org/team.png'}});
  await background;
  const [first]=await visible();
  assert.equal(first.id,'default');
  assert.equal(first.name,'Design team');
  assert.equal(first.avatar_url,'https://example.org/team.png');
  assert.equal(first.open_id,undefined);
  assert.equal(first.refresh_after,undefined);
  await profile.refresh();
  assert.equal(calls,1);
  const project=await cala('/v1/projects',{name:'Design',space_id:'personal'});
  const binding={account:first.id,kind:'chat',project_id:project.id,target:'oc_design'};
  await cala('/v1/connectors/feishu/bindings',binding);
  const second=await cala(accounts,{name:'Other'});
  await assert.rejects(cala('/v1/connectors/feishu/bindings',{...binding,target:'oc_other',account:second.id}));
  assert.equal((await cala('/v1/connectors/feishu/bindings?account=default')).bindings[0].target,'oc_design');
  await cala(setup,undefined,'DELETE');
  assert.deepEqual((await visible()).map(a=>a.id),['default']);
  assert.deepEqual((await cala(accounts)).map(a=>a.id),['default']);
});

test('each bot shares a cooldown across settings, reconnects and worker restarts',async t=>{
  const {dir,cala}=await start(t);
  const lark=join(dir,'feishu-accounts','lark');
  await mkdir(lark,{recursive:true});
  await writeFile(join(lark,'feishu-account.json'),'{}');
  await cala('/v1/connectors/feishu/accounts',{draft:'lark',name:'Cala'});
  const visible=async()=> (await cala('/v1/connection-catalog')).feishu[0];
  let calls=0;
  const fetchProfile=async path=>{
    assert.equal(path,'/bot/v3/info');
    if(++calls===3)throw Error('timeout');
    return {bot:{open_id:'ou_bot',app_name:'Studio '+calls,avatar_url:'https://example.org/'+calls}};
  };
  t.mock.timers.enable({apis:['Date'],now:Date.now()});
  const profile=botProfile(lark,'app',fetchProfile);
  await profile.refresh();
  assert.equal((await visible()).name,'Studio 1');
  t.mock.timers.tick(profileInterval-1);
  for(let i=0;i<20;i++)await profile.refresh();
  assert.equal(calls,1);
  t.mock.timers.tick(1);
  const requested=Date.now();
  await Promise.all([profile.refresh(requested),profile.refresh(),profile.refresh()]);
  assert.equal(calls,2);
  const renamed=await visible();
  assert.equal(renamed.name,'Studio 2');
  assert.equal(renamed.avatar_url,'https://example.org/2');
  t.mock.timers.tick(profileInterval);
  await profile.refresh(requested); // Replaying a previous settings request is a no-op.
  assert.equal(calls,2);
  await profile.refresh();
  await profile.refresh();
  assert.equal(calls,3);
  assert.deepEqual(await visible(),renamed);
  const {botProfile:restart}=await import('./profile.js?restart');
  const restored=restart(lark,'app',fetchProfile);
  await restored.refresh();
  assert.equal(restored.id,'ou_bot');
  assert.equal(calls,3);
});

test('Feishu settings isolate accounts and keep the home role unique; task results follow request IDs',async t=>{
  const {cala}=await start(t);
  const endpoint='/v1/connectors/feishu/route?account=';
  const account=endpoint+'default';
  assert.equal((await cala(account)).role,'project');
  await cala(account,{role:'personal'});
  const {id}=await cala('/v1/connectors/feishu/accounts',{name:'Team'});
  await assert.rejects(cala(endpoint+id,{role:'personal'}),/Cala Bot/);
  await assert.rejects(cala(account,{role:'project',project_ids:['missing']}));
  await assert.rejects(cala(account,{role:'personal',visibility:'auto'}));
  assert.equal((await cala(account)).visibility,'private');
  await cala(account,{role:'personal',visibility:'original'});
  assert.equal((await cala('/v1/connectors/feishu/bindings?account=default')).route.visibility,'original');
  const requests='/v1/connectors/feishu/requests/';
  const send=async(text,extra={})=>cala('/v1/bot/send',{id:crypto.randomUUID(),text,space:'personal',home:true,...extra});
  const until=async(id,done)=>{
    for(let i=0;i<160;i++){
      const res=await cala(requests+id);
      if(done(res))return res;
      await new Promise(resolve=>setTimeout(resolve,50));
    }
    throw Error('Bot request did not settle');
  };
  const first=await send('fixture-home',{host:'',project:'inspiration'});
  const firstResult=await until(first.id,r=>!r.pending);
  assert.equal(firstResult.state,'idle');
  const state=openState(':memory:'),previews=[];
  const bot=new Personal(cala,async(path,body)=>{
    previews.push({path,body});
    return {message_id:'preview'};
  },state,{FEISHU_APP_ID:'app',FEISHU_OWNER_OPEN_ID:'owner'});
  const incoming={message_id:'mention',chat_id:'group'};
  await bot.receive(incoming,'fixture-home',await cala(account),'bot');
  const next=state.command(bot.id(incoming.message_id));
  assert.notEqual(next.flow,first.flow);
  const groupResult=await until(next.id,r=>!r.pending);
  assert.equal(groupResult.state,'idle');
  assert.notEqual(groupResult.reply,firstResult.reply);
  await cala(account,{role:'personal',visibility:'private'});
  await bot.poll(await cala(account));
  assert.equal(state.command(next.id).phase,'private');
  assert.equal(previews.length,1);
  assert.equal(previews[0].path,'/ephemeral/v1/send');
  assert.equal(previews[0].body.open_id,'owner');
  const dm={message_id:'dm',chat_id:'owner-chat',chat_type:'p2p'};
  await bot.receive(dm,'fixture-home',await cala(account),'bot');
  const direct=await until(bot.id(dm.message_id),r=>!r.pending);
  assert.equal(direct.state,'idle');
  assert.notEqual(direct.reply,groupResult.reply);
  assert.notEqual(direct.reply,firstResult.reply);
  await bot.poll(await cala(account));
  assert.equal(previews[1].path,'/im/v1/messages?receive_id_type=open_id');
  assert.equal(previews[1].body.receive_id,'owner');
  assert.deepEqual(JSON.parse(previews[1].body.content),{text:direct.reply});
  const fromChat=async(chat_id,thread_id,via='user',extra={})=>{
    const message_id=crypto.randomUUID();
    const user=async()=>({items:[{chat_id,thread_id,msg_type:'text',body:{content:JSON.stringify({text:'订单 B'})}}]});
    await bot.receive({chat_id,message_id,thread_id,...extra},'fixture-context',await cala(account),via,user,
      {name:'Team',chat_mode:'group'});
    const result=await until(bot.id(message_id),r=>!r.pending);
    assert.equal(result.state,'idle');
    return JSON.parse(result.reply);
  };
  const other=await fromChat('other','', 'user',{parent_id:'original'});
  assert.equal(other.feishu.quote,'订单 B');
  assert.equal(other.feishu.name,'Team');
  assert.deepEqual(other.history,[]);
  const same=await fromChat('group','');
  assert.equal(same.thread,groupResult.reply);
  assert.deepEqual(same.history,[]);
  const topic=await fromChat('group','topic-a');
  const secondTopic=await fromChat('group','topic-b');
  assert.equal(new Set([firstResult.reply,direct.reply,same.thread,other.thread,topic.thread,secondTopic.thread]).size,6);
  assert.equal((await fromChat('group','topic-a','bot')).thread,topic.thread);
  const desktop=await send('fixture-context');
  assert.equal(desktop.flow,first.flow);
  assert.deepEqual(JSON.parse((await until(desktop.id,r=>!r.pending)).reply).history,[]);
  const hold=await send('fixture-stream-stop',{feishu:same.feishu});
  assert.equal(hold.flow,next.flow);
  assert.deepEqual((await cala(requests+first.id,undefined,'DELETE')).stopped,[]);
  const concurrent=await send('fixture-stream',{feishu:same.feishu});
  assert.notEqual(concurrent.flow,hold.flow);
  assert.deepEqual((await cala(requests+hold.id,undefined,'DELETE')).stopped,[hold.flow]);
  assert.equal((await until(concurrent.id,r=>!r.pending)).state,'idle');
  assert.equal((await until(hold.id,r=>!r.pending)).state,'stopped');
  await cala(account,{role:'project',project_ids:['inspiration']});
  assert.deepEqual((await cala(account)).project_ids,['inspiration']);
  await cala(endpoint+id,{role:'personal'});
});

test('Bot CLI reads a topic, earlier group cards and a selected attachment',async t=>{
  const {cala}=await start(t);
  const state=openState(':memory:'),seen=[];
  const bot=new Personal(cala,async()=>({message_id:'reply'}),state,{FEISHU_APP_ID:'app',FEISHU_OWNER_OPEN_ID:'owner'});
  const route={role:'personal',visibility:'private'};
  const source={message_id:'request',chat_id:'group',thread_id:'topic',root_id:'start',create_time:'5100'};
  const message=(text,time,extra={})=>({...source,message_id:text,msg_type:'text',sender:{id:'owner'},
    create_time:String(time),body:{content:JSON.stringify({text})},...extra});
  const user=async path=>{
    const url=new URL(path,'https://test.invalid');
    if(url.pathname.endsWith('/start'))return {items:[message('start',900)]};
    seen.push(Object.fromEntries(url.searchParams));
    if(url.searchParams.get('container_id_type')==='chat'){
      const group=(id,at,msg_type,body)=>message(id,at,{thread_id:'',root_id:'',msg_type,body:{content:JSON.stringify(body)}});
      return {items:[group('late',901,'text',{text:'after root'}),message('hidden',880),
        group('alert',850,'interactive',{title:'Warning',elements:[[{tag:'text',text:'slow query'}]]}),
        group('log',800,'file',{file_name:'trace.log',file_key:'key'})]};
    }
    if(seen.length===2)return {items:[message('start',900)]};
    return {items:[message('later',5200),message('other chat',4900,{chat_id:'other'}),
      message('other topic',4300,{thread_id:'else'}),message('deleted',4150,{deleted:true}),
      message('second',4100),message('first',2000)],has_more:true,page_token:'old+page'};
  };
  user.resource=async resource=>{
    assert.deepEqual(resource,{type:'file',message:'log',key:'key',name:'trace.log'});
    return Buffer.from('failure 42');
  };
  await bot.receive(source,'fixture-chat-history',route,'user',user,{external:false,chat_mode:'topic'});
  const id=bot.id(source.message_id);
  for(let i=0;i<250&&state.command(id).phase==='running';i++){
    await bot.poll(route,user);
    await new Promise(resolve=>setTimeout(resolve,50));
  }
  assert.equal(state.command(id).phase,'private');
  assert.equal(seen.length,3);
  assert.ok(seen.slice(0,2).every(p=>p.container_id_type==='thread'&&p.container_id==='topic'));
  assert.equal(seen[1].page_token,'old+page');
  assert.equal(seen[2].container_id,'group');
  assert.equal(seen[2].end_time,'1');
  assert.equal(state.command(id).files,undefined);
  assert.deepEqual(JSON.parse(state.command(id).reply).map(i=>i.text),['first','second','start','trace.log','Warning\nslow query']);
});

test('project bot starts a real task once and only updates that chat card',async t=>{
  const {ProjectBot}=await import('./project.js');
  const {cala}=await start(t);
  const state=openState(':memory:'),calls=[];
  const chat=new Chat(cala,async(path,body,method)=>{
    calls.push({path,body,method});return {message_id:'result'};
  },state);
  chat.connection={platform:'feishu',account:'default'};
  chat.role='project';
  const project=new ProjectBot(chat),route={project_ids:['inspiration']};
  const snap=()=>cala('/v1/snapshot');
  await cala('/v1/topics/start',{project_id:route.project_ids[0],title:'private',prompt:'hello'});
  const m={chat_id:'group',message_id:'first'};
  for(let i=0;i<2;i++)await project.input(route,await snap(),m,'hello',[]);
  const board=await snap();
  assert.equal(board.tasks.length,2);
  await project.sync(route,board);
  assert.equal(calls.length,1);
  assert.equal(calls[0].path,'/im/v1/messages/first/reply');
  for(let i=0;i<100;i++){
    const current=await snap();
    await syncBindings(chat,[],current);
    await project.sync(route,current);
    if(calls.at(-1).body.content.includes('Fixture completed'))break;
    await new Promise(resolve=>setTimeout(resolve,60));
  }
  assert.match(calls.at(-1).body.content,/Fixture completed/);
  assert.equal(calls.at(-1).method,'PATCH');
  await project.input(route,await snap(),{...m,message_id:'more',parent_id:'result'},'next',[]);
  assert.equal((await snap()).tasks.length,2);
});

test('catalog, workspace, Channels and Radar share per-account route membership',async t=>{
  const {dir,cala}=await start(t);
  const account=(await cala('/v1/connectors/feishu/accounts',{name:'Team'})).id;
  const folder=join(dir,'feishu-accounts',account);
  await mkdir(folder,{recursive:true});
  await writeFile(join(folder,'feishu-account.json'),'{}');
  await writeFile(join(dir,'feishu-account.json'),'{}');
  const endpoint='/v1/connectors/feishu/route?account='+account;
  await cala('/v1/spaces/personal',{connections:{feishu:null}},'PATCH');
  const other=await cala('/v1/projects',{name:'Other'});
  const bind=(target,overrides={})=>cala('/v1/connector-channels',{host:'',space:'personal',platform:'feishu',account,project:'inspiration',target,...overrides});
  await bind('oc_a');
  await bind('oc_b',{action:'add'});
  await bind('oc_b');
  await bind('oc_a',{project:other.id});
  await bind('oc_a',{account:'default'});
  const bindings=async()=> (await cala('/v1/connectors/feishu/bindings')).bindings;
  assert.equal((await bindings()).length,4);
  assert.ok((await bindings()).every(b=>!('name' in b)));
  assert.equal((await cala(endpoint)).group_names,undefined);
  await writeFile(join(folder,'feishu-chats.json'),JSON.stringify({oc_a:{name:'产品群',updated_at:1},oc_old:{name:'旧群',updated_at:2}}));
  const named=(await bindings()).filter(b=>b.name);
  assert.equal(named.length,2);
  assert.ok(named.every(b=>b.name==='产品群'&&b.account===account&&b.target==='oc_a'));
  const detail=await cala(endpoint);
  assert.equal(detail.role,'project');
  assert.deepEqual(detail.group_names,{oc_a:'产品群'});
  assert.deepEqual(new Set(detail.project_ids),new Set(['inspiration',other.id]));
  assert.deepEqual(detail.projects.find(p=>p.id==='inspiration'),{id:'inspiration',name:'Inspiration',icon:null,space:'Personal',groups:['oc_a','oc_b']});
  const radar='/v1/projects/inspiration/radar/';
  const snapshot=()=>cala('/v1/projects/inspiration/radar');
  assert.equal((await snapshot()).project_group_account,account);
  await cala('/v1/spaces/personal',{connections:{feishu:['default']}},'PATCH');
  assert.equal((await snapshot()).project_group_account,'default');
  assert.deepEqual((await snapshot()).project_groups,[{account:'default',target:'oc_a'}]);
  await cala('/v1/spaces/personal',{connections:{feishu:null}},'PATCH');
  const add=body=>cala(radar+'sources',{kind:'feishu',...body});
  const first=await add({account});
  assert.equal(first.ids.length,2);
  assert.equal(first.id,first.ids[0]);
  assert.deepEqual(await add({account}),first);
  assert.equal((await add({})).ids.length,3);
  assert.equal((await cala(radar+'channels/feishu')).sources.length,3);
  assert.deepEqual((await snapshot()).sources.filter(s=>s.name).map(s=>s.name),['产品群']);
  await bind('oc_a',{action:'remove'});
  assert.equal((await cala('/v1/connectors/feishu/bindings')).bindings.length,3);
  await cala(endpoint,{role:'project',project_ids:['inspiration']});
  assert.deepEqual((await cala(endpoint)).projects.find(p=>p.id==='inspiration').groups,['oc_b']);
  await cala(endpoint,{role:'personal',authorize:true});
  await bind('oc_c');
  const {grant}=await cala(endpoint);
  await cala(endpoint,{project_ids:['inspiration']});
  assert.deepEqual((await cala(endpoint)).projects.find(p=>p.id==='inspiration').groups,['oc_b','oc_c']);
  assert.equal((await cala(endpoint)).group_names,undefined);
  await writeFile(join(folder,'feishu-user-status.json'),JSON.stringify({phase:'scan',grant,qr:'1010',size:2,expires:42}));
  const summary={role:'personal',visibility:'private',project_ids:['inspiration'],grant,authorization:{phase:'scan',canSend:false,message:null}};
  for(const path of ['/v1/connection-catalog','/v1/workspace/connections'])
    assert.deepEqual((await cala(path)).feishu.find(a=>a.id===account).route,summary);
  assert.deepEqual((await cala(endpoint)).authorization,{...summary.authorization,qr:'1010',size:2,expires:42});
  const message='应用缺少权限：search:message';
  await writeFile(join(folder,'feishu-user-status.json'),JSON.stringify({phase:'error',grant,message}));
  assert.deepEqual((await cala(endpoint)).authorization,{phase:'error',canSend:false,message});
  assert.equal((await cala('/v1/connection-catalog')).feishu.find(a=>a.id===account).route.authorization.message,message);
  await cala('/v1/connectors/feishu/route?account=default',{role:'personal',replace_personal:true});
  assert.equal((await cala(endpoint)).authorization,undefined);
  assert.equal((await cala(endpoint)).grant,null);
  assert.equal((await cala('/v1/connectors/feishu/bindings')).bindings.length,3);
  await cala(endpoint,{role:'project',project_ids:[]});
  assert.deepEqual((await cala('/v1/connectors/feishu/bindings')).bindings.map(b=>b.account),['default']);
  assert.deepEqual((await cala(endpoint)).project_ids,[]);
});

test('project matching accepts only an exact candidate from the isolated Agent',async t=>{
  const {cala}=await start(t);
  const match=(ids,owner_intent)=>cala('/v1/connectors/feishu/match',{prompt:'Run',owner_intent,projects:ids.map(id=>({id,name:id}))});
  // The existing Codex fixture returns this exact final answer.
  assert.equal((await match(['a','Fixture completed'])).project_id,'Fixture completed');
  assert.equal((await match(['a','b'])).project_id,null);
  assert.deepEqual(await match(['Fixture completed'],true),{project_id:'Fixture completed'});
  assert.deepEqual(await match(['a'],true),{project_id:null});
  assert.deepEqual((await cala('/v1/snapshot')).topics,[]);
});

test('chat names refresh in the background once per group, survive restart and retain stale names on failure',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'cala-chat-cache-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const file=join(dir,'feishu-chats.json');
  const now=Date.now(),interval=10*60*1000;
  t.mock.timers.enable({apis:['Date'],now});
  const config={bindings:[
    {kind:'chat',target:'oc_a'},{kind:'base',target:'base'},{kind:'chat',target:'oc_a'},
  ],remote_projects:[{groups:['oc_a','oc_b','oc_fail']}]};
  const calls=[],slow=Promise.withResolvers();
  let renamed=false;
  const api=async path=>{
    calls.push(path);
    if(path.endsWith('oc_fail')||renamed&&path.endsWith('oc_b'))throw Error('not in group');
    if(path.endsWith('oc_b'))return slow.promise;
    return {name:renamed?'新版':'  设计群  '};
  };
  const chats=chatProfiles(dir,api);
  const pending=chats.refresh(config);
  assert.equal(chats.refresh(config),pending);
  assert.deepEqual(calls,['/im/v1/chats/oc_a','/im/v1/chats/oc_b','/im/v1/chats/oc_fail']);
  slow.resolve({name:'Remote',avatar:'https://example.org/avatar'});
  await pending;
  const cache=async()=>JSON.parse(await readFile(file,'utf8'));
  assert.deepEqual(await cache(),{oc_a:{name:'设计群',updated_at:now},oc_b:{name:'Remote',avatar:'https://example.org/avatar',updated_at:now}});
  t.mock.timers.tick(interval-1);
  await chats.refresh(config);
  assert.equal(calls.length,3);
  const restarted=chatProfiles(dir,api);
  const known={bindings:config.bindings,remote_projects:[{groups:['oc_b']}]};
  await restarted.refresh(known);
  assert.equal(calls.length,3);
  renamed=true;
  t.mock.timers.tick(1);
  await restarted.refresh(known);
  assert.equal(calls.length,5);
  assert.deepEqual(await cache(),{oc_a:{name:'新版',updated_at:now+interval},oc_b:{name:'Remote',avatar:'https://example.org/avatar',updated_at:now}});
  await restarted.remember('oc_b','新群名');
  assert.deepEqual((await cache()).oc_b,{name:'新群名',avatar:'https://example.org/avatar',updated_at:now+interval});
});
