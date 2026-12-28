import {dataDir as data} from '../shared/data-dir.js';
import {syncBindings} from '../shared/sync.js';
import {events} from './events.js';
import * as Lark from '@larksuiteoapi/node-sdk';
import {mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {clients} from './client.js';
import {botProfile,chatProfiles} from './profile.js';
import {openState} from './state.js';
import {Chat} from './chat.js';
import {messageInput} from './message-input.js';
import {Base} from './base.js';
import {Personal} from './personal.js';
import {ProjectBot} from './project.js';
import {userAuth} from './user-auth.js';

const env=process.env;
for(const name of ['FEISHU_APP_ID','FEISHU_APP_SECRET','FEISHU_TENANT_KEY','FEISHU_OWNER_OPEN_ID']){
  if(!env[name])throw Error('Missing '+name);
}
mkdirSync(data,{recursive:true});
const state=openState(join(data,'feishu-'+encodeURIComponent(env.FEISHU_APP_ID)+'.sqlite'));
const {feishu,cala:host}=clients(env,data);
const lark=feishu.brand==='lark';
const account=env.CALA_FEISHU_ACCOUNT || 'default';
async function cala(path,body,method,key){
  if(path==='/v1/connectors/feishu/bindings' && !body)path+='?account='+encodeURIComponent(account);
  if(path==='/v1/connectors/feishu/bindings' && body)body={...body,account};
  // The worker already owns these names. Avoid a callback to this host on every peer poll.
  if(path.includes('/external-channels?'))path+='&names=false';
  const result=await host(path,body,method,key);
  if(path==='/v1/snapshot')result.projects=result.projects.filter(p=>!p.feishu_connections || p.feishu_connections.includes(account));
  return result;
}
const chat=new Chat(cala,feishu,state,env.FEISHU_APP_ID),base=new Base(feishu,cala,state,env.FEISHU_APP_ID);
chat.connection={platform:'feishu',account};
const owner=env.FEISHU_OWNER_OPEN_ID;
const profile=botProfile(data,env.FEISHU_APP_ID,feishu),chats=chatProfiles(data,feishu);
void profile.refresh();
const personal=new Personal(cala,feishu,state,env),project=new ProjectBot(chat);
const authorize=userAuth(data,env,feishu);
let route=(await cala('/v1/connectors/feishu/bindings')).route;
const dispatcher=events(env,owner,profile,state,()=>route);
async function drain(user,snap){
  for(let i=0;i<30;i++){
    const item=state.next();if(!item)return;
    const {kind,e,role}=JSON.parse(item.body);
    if(kind!=='base'&&role!==route.role){
      state.mark(item.id,'stale');continue;
    }
    const group=e.chat_id||e.message?.chat_id||e.context?.open_chat_id;
    state.mark(item.id,'processing');
    try{
      if(kind==='base'){
        const {bindings}=await cala('/v1/connectors/feishu/bindings');
        const b=bindings.find(b=>b.kind==='base'&&b.target===e.file_token);
        if(b)await base.edited(b,e);
      }else if(kind==='message'){
        const {text,resources}=messageInput(e.message,profile.id);
        if(role==='personal'){
          if(e.sender.sender_id.open_id===owner){
            const info=await feishu('/im/v1/chats/'+encodeURIComponent(group)).catch(()=>null);
            if(info?.name)chats.remember(group,info.name);
            await personal.receive(e.message,text.replace(/^\/ai\s+/,'').trim(),route,'bot',user,info);
          }
        }else await project.input(route,snap,e.message,text,resources,e.sender.sender_id.open_id);
      }else if(role==='personal')await personal.confirm(e,route,user);
      else await project.action(route,snap,e);
      state.mark(item.id,'done');
    }catch(err){
      state.mark(item.id,'uncertain');
      console.error(feishu.brand,'input',item.id,err.message);
    }
  }
}
async function poll(){
  try{
    const config=await cala('/v1/connectors/feishu/bindings');
    const {bindings,profile_requested_at}=config;
    void chats.refresh(config);
    route=config.route;
    chat.role=route.role;
    const user=await authorize(route);
    const local=route.role==='project'?await cala('/v1/snapshot'):undefined;
    const snap=local&&await project.board(config,local);
    await drain(user,snap);
    // A cold worker needs its own ID for group mentions. Once known, only
    // an explicit refresh request or a new connection can trigger a lookup.
    if(!profile.id)void profile.refresh();
    else if(profile_requested_at)void profile.refresh(profile_requested_at);
    if(route.role==='personal'){
      await personal.poll(route,user);
      if(user)await personal.search(user,route,(await host('/v1/connectors/feishu/bindings')).bindings);
    }
    const active=bindings.filter(b=>b.kind==='base');
    if(route.role!=='personal'||active.length)
      await syncBindings(chat,base,active,local||await cala('/v1/snapshot'));
    if(route.role==='project')await project.sync(route,snap);
  }catch(err){console.error(feishu.brand,'worker',err.message)}
  setTimeout(poll,2500);
}
const report=env.CALA_FEISHU_MANAGED==='1'?(await import('./setup-state.js')).progress:()=>{};
function connected(){
  report(data,{phase:'connected',profiles:true});
  void profile.refresh();
}
const ws=new Lark.WSClient({onReady:connected,onReconnecting:()=>report(data,{phase:'connecting'}),onReconnected:connected,onError:()=>{report(data,{phase:'error',message:'长连接失败，请重试'});if(env.CALA_FEISHU_MANAGED==='1')process.exit(1)},appId:env.FEISHU_APP_ID,appSecret:env.FEISHU_APP_SECRET,domain:lark?Lark.Domain.Lark:Lark.Domain.Feishu});
await ws.start({eventDispatcher:dispatcher});
poll();
