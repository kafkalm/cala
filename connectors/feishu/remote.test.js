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
import {botProfile,profileInterval} from './profile.js';
import {Base} from './base.js';
import {openState} from './state.js';
import {syncBindings} from '../shared/sync.js';
import {SlackChat} from '../slack/channel.js';

async function start(t,overrides={}){
  const root=fileURLToPath(new URL('../../',import.meta.url));
  const dir=await mkdtemp(join(tmpdir(),'cala-route-'));
  const env={...process.env,CALA_DATA_DIR:dir,CALA_LISTEN:'127.0.0.1:0',CALA_TOKEN:crypto.randomUUID(),CALA_CODEX_BIN:join(root,'scripts/fixtures/codex.py')};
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
  await writeFile(join(dir,'feishu-account.json'),JSON.stringify({FEISHU_TENANT_KEY:'test',FEISHU_APP_ID:''}));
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
  await syncBindings(chat,null,[binding],await home.cala('/v1/snapshot'));
  const request=snap.requests[0], approval=msg('request:'+host+':'+request.id);
  await assert.rejects(chat.input('other','',approval,'bad',{op:'answer',response:{kind:'approval',action_id:'accept'}}));
  await chat.input(group,'',approval,'approve',{op:'answer',response:{kind:'approval',action_id:'accept'}});
  assert.equal((await executor.cala('/v1/snapshot')).requests.length,0);
  await assert.rejects(chat.input(group,'',approval,'old',{op:'answer',response:{kind:'approval',action_id:'accept'}}));
  await chat.input(group,'next',null,'next');
  await chat.input(group,'',msg('draft:'+group+':next'),'save',{op:'save',host,project:remote.id});
  assert.equal((await executor.cala('/v1/snapshot')).tasks.length,1);
  if(platform==='feishu'){
    state.set('schema:base',{topics:'topics',tasks:'tasks'});
    state.set('project-field:base',true);
    const base=new Base(async(path,body)=>body?{record:{record_id:String(++n)}}:{record:{fields:{'标题':'Renamed'}}},home.cala,state);
    const b={kind:'base',target:'base',project_id:anchor,space_id:'personal'};
    await syncBindings(chat,base,[b],await home.cala('/v1/snapshot'));
    const row=state.get('record:base:topics:'+host+':'+snap.topics[0].id);
    await base.edited(b,{event_id:'edit',table_id:'topics',action_list:[{record_id:row.record,action:'record_edited'}]});
    assert.equal((await executor.cala('/v1/snapshot')).topics[0].title,'Renamed');
  }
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
  await executor.cala('/v1/connector-channels',{host:'',project:project.id,space:space.id,platform:'feishu',account:connection,target:'oc_fixture'});
  const second=await executor.cala('/v1/projects',{space_id:space.id,name:'Other'});
  await assert.rejects(executor.cala('/v1/connector-channels',{host:'',project:second.id,space:space.id,platform:'feishu',account:connection,target:'oc_fixture'}),/already bound/);
  const {topic}=await executor.cala('/v1/topics/start',{project_id:project.id,title:'Green build',prompt:'hello'});
  const state=openState(':memory:');let n=0;
  const chat=new Chat(owner.cala,async()=>({message_id:String(++n)}),state,'fake');
  chat.connection={platform:'feishu',account};
  const snap=await owner.cala('/v1/snapshot');
  await syncBindings(chat,null,[],snap);
  const ref=state.get('card:oc_fixture:topic:'+host+':'+topic.id);
  assert.ok(ref?.id);
  assert.equal(state.get('message:'+ref.id).host,host);
  // Personal starts with only the default account selected.
  await owner.cala('/v1/spaces/personal',{connections:{feishu:[account]}},'PATCH');
  await owner.cala('/v1/connectors/feishu/bindings',{account,project_id:'inspiration',kind:'chat',target:'oc_fixture'});
  await assert.rejects(chat.input('oc_fixture','new topic',null,'ambiguous'),/多个项目/);
  await executor.cala('/v1/topics',{project_id:project.id,title:'Should stay private'});
  const count=n;
  await syncBindings(chat,null,await chat.bindings(),snap);
  assert.equal(n,count);
  await owner.cala('/v1/connectors/feishu/bindings/inspiration/chat',undefined,'DELETE');
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:[],slack:null}},'PATCH');
  await executor.cala('/v1/spaces/'+space.id,{connections:{slack:[]}},'PATCH');
  assert.deepEqual(await chat.remoteChannels(),[]);
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:null}},'PATCH');
  assert.equal((await chat.remoteChannels()).length,1);
  await executor.cala('/v1/spaces/'+space.id,{connections:{feishu:[]}},'PATCH');
  await assert.rejects(chat.input('oc_fixture','continue',ref.id,'after-unbind'),/失效/);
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
