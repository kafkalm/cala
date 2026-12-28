import * as Lark from '@larksuiteoapi/node-sdk';
export function events(env,owner,profile,state,route=()=>({role:'personal'})){
const dispatcher=new Lark.EventDispatcher({});
function enqueue(kind,e){
  if(e.tenant_key!==env.FEISHU_TENANT_KEY || e.app_id!==env.FEISHU_APP_ID)return;
  const id=e.event_id||e.message?.message_id||e.token;
  if(!id)return;
  const {role}=route();
  const key=kind==='message'?e.message.message_id:id;
  state.enqueue(kind+':'+key,{kind,e,role});
}
dispatcher.register({
  'im.message.receive_v1':e=>{
    const m=e.message;
    const team=route().role==='project';
    if(team ? !(e.sender?.sender_type==='user'&&e.sender.tenant_key===env.FEISHU_TENANT_KEY&&e.sender.sender_id?.open_id) :
      e.sender?.sender_id?.open_id!==owner)return;
    if(m?.chat_type!=='group' || !['text','post','image','file'].includes(m.message_type))return;
    const parent=state.get('message:'+m.parent_id);
    if(team&&parent?.projectBot&&parent.chat===m.chat_id)return enqueue('message',e);
    if(!m.mentions?.length)return;
    const mentioned=id=>{if(m.mentions.some(item=>item.id?.open_id===id))enqueue('message',e)};
    if(profile.id)mentioned(profile.id);
    else void profile.identified.then(mentioned);
  },
  'card.action.trigger':e=>{
    if(route().role==='project'&&e.action?.value?.op==='pick'){
      const ref=state.get('message:'+e.context?.open_message_id);
      if(!ref?.choices||!ref.sender||ref.sender!==e.operator?.open_id||ref.chat!==e.context.open_chat_id)
        return {toast:{type:'error',content:'仅发起人可选择本次项目'}};
    }else if(e.operator?.open_id!==owner)return {toast:{type:'error',content:'仅项目所有者可操作'}};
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
