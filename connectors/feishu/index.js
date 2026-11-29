import {events} from './events.js';
import * as Lark from '@larksuiteoapi/node-sdk';
import {mkdirSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {clients} from './client.js';
import {openState} from './state.js';
import {Chat} from './chat.js';
import {Base} from './base.js';
import {card} from './cards.js';

const env=process.env;
for(const name of ['FEISHU_APP_ID','FEISHU_APP_SECRET','FEISHU_TENANT_KEY','FEISHU_OWNER_OPEN_ID']){
  if(!env[name])throw Error('Missing '+name);
}
const data=resolve(env.CALA_DATA_DIR||'.cala');
mkdirSync(data,{recursive:true});
const state=openState(join(data,'feishu-'+encodeURIComponent(env.FEISHU_APP_ID)+'.sqlite'));
const {feishu,cala:host}=clients(env,data);
const account=env.CALA_FEISHU_ACCOUNT || 'default';
async function cala(path,body,method){
  if(path==='/v1/connectors/feishu/bindings' && !body)path+='?account='+encodeURIComponent(account);
  const result=await host(path,body,method);
  if(path==='/v1/snapshot')result.projects=result.projects.filter(p=>p.feishu_account===account);
  return result;
}
const chat=new Chat(cala,feishu,state),base=new Base(feishu,cala,state);
const owner=env.FEISHU_OWNER_OPEN_ID;
const bot=(await feishu('/bot/v3/info')).bot?.open_id;
if(!bot)throw Error('无法获取飞书机器人 open_id');
const dispatcher=events(env,owner,bot,state);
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
        let text=JSON.parse(e.message.content).text;
        for(const m of e.message.mentions)if(m.id?.open_id===bot)text=text.replace(m.key,'');
        await chat.input(group,text.trim(),e.message.parent_id,item.id);
      }else await chat.input(group,'',e.context?.open_message_id,item.id,e.action.value);
      state.mark(item.id,'done');
    }catch(err){
      state.mark(item.id,'uncertain');
      console.error('Feishu input',item.id,err.message);
      if(group)await chat.show(group,'error:'+item.id,card('请检查操作结果',err.message));
    }
  }
}
async function poll(){
  try{
    await drain();
    const {events,next_cursor}=await cala('/v1/events?after='+(state.get('cursor')||0));
    for(const e of events){
      if(e.kind==='started')state.set('summary:'+e.task_id,'');
      if(['completed','failed','interrupted'].includes(e.kind))state.set('summary:'+e.task_id,String(e.payload.summary||e.payload.error||e.payload.reason||'').slice(0,5000));
    }
    if(events.length)state.set('cursor',next_cursor);
    const {bindings}=await cala('/v1/connectors/feishu/bindings');
    const snap=await cala('/v1/snapshot');
    for(const b of bindings){
      try{await (b.kind==='chat'?chat:base).sync(b,snap)}
      catch(err){console.error('Feishu sync',b.project_id,b.kind,err.message)}
    }
  }catch(err){console.error('Feishu worker',err.message)}
  setTimeout(poll,2500);
}
const report=env.CALA_FEISHU_MANAGED==='1'?(await import('./setup-state.js')).progress:()=>{};
const ws=new Lark.WSClient({onReady:()=>report(data,{phase:'connected'}),onReconnecting:()=>report(data,{phase:'connecting'}),onReconnected:()=>report(data,{phase:'connected'}),onError:()=>{report(data,{phase:'error',message:'飞书长连接失败，请重试'});if(env.CALA_FEISHU_MANAGED==='1')process.exit(1)},appId:env.FEISHU_APP_ID,appSecret:env.FEISHU_APP_SECRET,domain:Lark.Domain.Feishu});
await ws.start({eventDispatcher:dispatcher});
poll();
