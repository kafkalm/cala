import {dataDir as data} from '../shared/data-dir.js';
import bolt from '@slack/bolt';
import {mkdirSync} from 'node:fs';
import {atomic} from '../feishu/setup-state.js';
import {join} from 'node:path';
import {clients} from '../feishu/client.js';
import {openState} from '../feishu/state.js';
import {card} from '../feishu/cards.js';
import {syncBindings} from '../shared/sync.js';
import {SlackChat} from './channel.js';

const {SLACK_BOT_TOKEN,SLACK_APP_TOKEN,SLACK_OWNER_ID}=process.env;
if(!SLACK_BOT_TOKEN||!SLACK_APP_TOKEN||!SLACK_OWNER_ID)throw Error('Configure SLACK_BOT_TOKEN, SLACK_APP_TOKEN and SLACK_OWNER_ID on the connector host');
const app=new bolt.App({token:SLACK_BOT_TOKEN,appToken:SLACK_APP_TOKEN,socketMode:true});
const identity=await app.client.auth.test();
const installation=identity.team_id+'-'+identity.bot_id;
mkdirSync(data,{recursive:true});
const state=openState(join(data,'slack-'+installation+'.sqlite'));
const {cala:host}=clients(process.env,data);
const account=process.env.CALA_SLACK_ACCOUNT || 'default';
async function cala(path,...args){
  const result=await host(path,...args);
  if(path==='/v1/snapshot')result.projects=result.projects.filter(p=>!p.slack_connections || p.slack_connections.includes(account));
  return result;
}
const chat=new SlackChat(cala,app.client,state,installation,account);
chat.connection={platform:'slack',account};
app.event('app_mention',async({body,event})=>{
  if(body.team_id!==identity.team_id||event.user!==SLACK_OWNER_ID)return;
  const text=(event.text||'').replaceAll('<@'+identity.user_id+'>','').trim();
  state.enqueue(body.event_id,{channel:event.channel,text,message:event.ts,parent:event.thread_ts});
});
app.action(/^cala_/,async({ack,body,action})=>{
  if(body.team?.id===identity.team_id && body.user.id===SLACK_OWNER_ID){
    const channel=body.channel.id;
    const value=state.get('action:'+channel+':'+action.value);
    if(value)state.enqueue([channel,body.message.ts,action.action_ts,action.value].join(':'),{channel,parent:body.message.ts,action:value});
  }
  await ack();
});
async function poll(){
  try{
    for(let i=0;i<30;i++){
      const item=state.next();if(!item)break;
      const {channel,text,parent,action,message}=JSON.parse(item.body);
      state.mark(item.id,'processing');
      try{
        await chat.input(channel,text||'',parent,item.id,action,[],message);
        state.mark(item.id,'done');
      }catch(err){
        state.mark(item.id,'uncertain');
        await chat.show(channel,'error:'+item.id,card('请检查操作结果',err.message));
      }
    }
    await syncBindings(chat,null,await chat.bindings(),await cala('/v1/snapshot'));
  }catch(err){console.error('Slack connector',err.message)}
  setTimeout(poll,2500);
}
await app.start();
atomic(join(data,'slack-identity.json'),{pid:process.pid,name:identity.team||identity.user||identity.team_id});
poll();
