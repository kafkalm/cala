import test from 'node:test';
import {coreAddress} from '../shared/test-core.js';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {once} from 'node:events';
import {clients} from './client.js';
import {Chat} from './chat.js';
import {Base} from './base.js';
import {openState} from './state.js';
import {syncBindings} from '../shared/sync.js';
import {SlackChat} from '../slack/channel.js';

async function start(t){
  const root=fileURLToPath(new URL('../../',import.meta.url));
  const dir=await mkdtemp(join(tmpdir(),'cala-route-'));
  const env={...process.env,CALA_DATA_DIR:dir,CALA_LISTEN:'127.0.0.1:0',CALA_TOKEN:crypto.randomUUID(),CALA_CODEX_BIN:join(root,'scripts/fixtures/codex.py')};
  const proc=spawn(join(root,'target/debug/cala-core'),[],{env,stdio:['ignore','ignore','pipe']});
  const exited=once(proc,'exit');
  t.after(async()=>{proc.kill();await exited;await rm(dir,{recursive:true,force:true})});
  env.CALA_URL=await coreAddress(proc);
  return {...clients(env,dir),url:env.CALA_URL};
}

for(const platform of ['feishu','slack'])test(platform+' routes draft, duplicate start and approval to the paired Core',async t=>{
  const home=await start(t),executor=await start(t);
  const qr=await executor.cala('/v1/pairing/invites',{local_url:executor.url});
  const {host_id:host}=await home.cala('/v1/peers',{name:'Linux',device_name:'Mini',qr_payload:qr.qr_payload});
  const remote=await executor.cala('/v1/projects',{name:'Linux checkout'});
  const state=openState(':memory:');
  let n=0;
  if(platform==='slack')await home.cala('/v1/connectors/slack/setup',{app_token:'fixture-app',bot_token:'fixture-bot',owner_id:'fixture-owner'},'PUT');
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
  const catalog=await executor.cala('/v1/hosts/'+ownerId+'/connection-catalog');
  assert.equal(catalog.host_id,ownerId);
  const account=catalog.feishu[0].id, connection=ownerId+'/'+account;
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
  await owner.cala('/v1/connectors/feishu/bindings',{project_id:'inspiration',kind:'chat',target:'oc_fixture'});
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
