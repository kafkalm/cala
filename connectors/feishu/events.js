import * as Lark from '@larksuiteoapi/node-sdk';
export function events(env,owner,profile,state){
const dispatcher=new Lark.EventDispatcher({});
function enqueue(kind,e){
  if(e.tenant_key!==env.FEISHU_TENANT_KEY || e.app_id!==env.FEISHU_APP_ID)return;
  const id=e.event_id||e.message?.message_id||e.token;
  if(!id)return;
  state.enqueue(kind+':'+id,{kind,e});
}
dispatcher.register({
  'im.chat.member.bot.added_v1':e=>enqueue('welcome',e),
  'im.message.receive_v1':e=>{
    const m=e.message;
    if(e.sender?.sender_id?.open_id!==owner || m?.chat_type!=='group' || !['text','post','image','file'].includes(m.message_type))return;
    if(['image','file'].includes(m.message_type) && state.get('message:'+m.parent_id)?.chat===m.chat_id)return enqueue('message',e);
    if(!m.mentions?.length)return;
    const mentioned=id=>{if(m.mentions.some(item=>item.id?.open_id===id))enqueue('message',e)};
    if(profile.id)mentioned(profile.id);
    else void profile.identified.then(mentioned);
  },
  'card.action.trigger':e=>{
    if(e.operator?.open_id!==owner)return {toast:{type:'error',content:'仅项目所有者可操作'}};
    if(e.tenant_key!==env.FEISHU_TENANT_KEY || e.app_id!==env.FEISHU_APP_ID)return;
    enqueue('action',e);
    return {toast:{type:'info',content:'已收到'}};
  },
  'drive.file.bitable_record_changed_v1':e=>{
    if(e.operator_id?.open_id===owner)enqueue('base',e);
  }
});
return dispatcher;
}
