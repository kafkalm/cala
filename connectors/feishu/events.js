import * as Lark from '@larksuiteoapi/node-sdk';
export function events(env,owner,profile,state,route=()=>({role:'personal'})){
const dispatcher=new Lark.EventDispatcher({});
// The authenticated app connection supplies the tenant in each event header.
// Older installations also have a pinned tenant from setup.
function matchesApp(e){
  return e.app_id===env.FEISHU_APP_ID && !!e.tenant_key &&
    (!env.FEISHU_TENANT_KEY || e.tenant_key===env.FEISHU_TENANT_KEY);
}
function enqueue(kind,e){
  const id=e.event_id||e.message?.message_id||e.token;
  if(!id)return;
  const {role}=route();
  const key=kind==='message'?e.message.message_id:id;
  state.enqueue(kind+':'+key,{kind,e,role});
}
dispatcher.register({
  'im.message.receive_v1':e=>{
    if(!matchesApp(e))return;
    const m=e.message;
    const team=route().role==='project';
    if(team ? !(e.sender?.sender_type==='user'&&e.sender.tenant_key===e.tenant_key&&e.sender.sender_id?.open_id) :
      e.sender?.sender_id?.open_id!==owner)return;
    if(m?.chat_type==='p2p'){
      if(!team && ['text','post'].includes(m.message_type))enqueue('message',e);
      return;
    }
    if(m?.chat_type!=='group' || !['text','post','image','file'].includes(m.message_type))return;
    const parent=state.get('message:'+m.parent_id);
    if(team&&parent?.projectBot&&parent.chat===m.chat_id)return enqueue('message',e);
    if(!m.mentions?.length)return;
    const mentioned=id=>{if(m.mentions.some(item=>item.id?.open_id===id))enqueue('message',e)};
    if(profile.id)mentioned(profile.id);
    else void profile.identified.then(mentioned);
  },
  'card.action.trigger':e=>{
    if(!matchesApp(e))return;
    if(route().role==='project'&&e.action?.value?.op==='pick'){
      const ref=state.get('message:'+e.context?.open_message_id);
      if(!ref?.choices||!ref.sender||ref.sender!==e.operator?.open_id||ref.chat!==e.context.open_chat_id)
        return {toast:{type:'error',content:'仅发起人可选择本次项目'}};
    }else if(e.operator?.open_id!==owner)return {toast:{type:'error',content:'仅项目所有者可操作'}};
    enqueue('action',e);
    return {toast:{type:'info',content:'已收到'}};
  }
});
return dispatcher;
}
