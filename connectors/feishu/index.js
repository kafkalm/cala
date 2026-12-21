import {dataDir as data} from '../shared/data-dir.js';
import {syncBindings} from '../shared/sync.js';
import {events} from './events.js';
import * as Lark from '@larksuiteoapi/node-sdk';
import {mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {clients} from './client.js';
import {botProfile} from './profile.js';
import {openState} from './state.js';
import {Chat} from './chat.js';
import {messageInput,quotedResources} from './message-input.js';
import {Base} from './base.js';
import {card} from './cards.js';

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
  const result=await host(path,body,method,key);
  if(path==='/v1/snapshot')result.projects=result.projects.filter(p=>!p.feishu_connections || p.feishu_connections.includes(account));
  return result;
}
const chat=new Chat(cala,feishu,state,env.FEISHU_APP_ID),base=new Base(feishu,cala,state,env.FEISHU_APP_ID);
chat.connection={platform:'feishu',account};
const owner=env.FEISHU_OWNER_OPEN_ID;
const profile=botProfile(data,env.FEISHU_APP_ID,feishu);
void profile.refresh();
const dispatcher=events(env,owner,profile,state);
async function drain(){
  for(let i=0;i<30;i++){
    const item=state.next();if(!item)return;
    const {kind,e}=JSON.parse(item.body);
    const group=e.chat_id||e.message?.chat_id||e.context?.open_chat_id;
    state.mark(item.id,'processing');
    try{
      if(kind==='welcome')await chat.welcome(group);
      else if(kind==='base'){
        const {bindings}=await cala('/v1/connectors/feishu/bindings');
        const b=bindings.find(b=>b.kind==='base'&&b.target===e.file_token);
        if(b)await base.edited(b,e);
      }else if(kind==='message'){
        const {text,resources}=messageInput(e.message,profile.id);
        if(e.message.parent_id && !resources.length && !state.get('message:'+e.message.parent_id)){
          resources.push(...await quotedResources(e.message,owner,feishu));
        }
        await chat.input(group,text,e.message.parent_id,item.id,undefined,resources,e.message.message_id);
      }else await chat.input(group,'',e.context?.open_message_id,item.id,e.action.value);
      state.mark(item.id,'done');
    }catch(err){
      state.mark(item.id,'uncertain');
      console.error(feishu.brand,'input',item.id,err.message);
      if(group)await chat.show(group,'error:'+item.id,card('请检查操作结果',err.message));
    }
  }
}
async function poll(){
  try{
    await drain();
    const {bindings,profile_requested_at}=await cala('/v1/connectors/feishu/bindings');
    // A cold worker needs its own ID for group mentions. Once known, only
    // an explicit refresh request or a new connection can trigger a lookup.
    if(!profile.id)void profile.refresh();
    else if(profile_requested_at)void profile.refresh(profile_requested_at);
    await syncBindings(chat,base,bindings,await cala('/v1/snapshot'));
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
