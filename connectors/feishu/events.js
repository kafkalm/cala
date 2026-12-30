import {messageInput,detail,background} from './message-input.js';
import * as Lark from '@larksuiteoapi/node-sdk';
export function events(env,owner,profile,state,route=()=>({role:'personal'}),wake){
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
  wake?.();
}
dispatcher.register({
  'im.message.receive_v1':e=>{
    if(!matchesApp(e))return;
    const m=e.message;
    const {role,project_ids}=route();
    const personal=role==='personal'&&e.sender?.sender_id?.open_id===owner;
    if(m?.chat_type==='p2p'){
      if(personal && ['text','post','image','file','interactive','audio','media'].includes(m.message_type))enqueue('message',e);
      return;
    }
    if(!personal){
      if(role==='personal'&&!project_ids?.length)return;
      if(e.sender?.sender_type!=='user'||e.sender.tenant_key!==e.tenant_key||!e.sender.sender_id?.open_id)return;
    }
    if(m?.chat_type!=='group' || !['text','post','image','file'].includes(m.message_type))return;
    const parent=state.get('message:'+m.parent_id);
    if(parent?.projectBot&&parent.chat===m.chat_id)return enqueue('message',e);
    if(!m.mentions?.length)return;
    const mentioned=id=>{if(m.mentions.some(item=>item.id?.open_id===id))enqueue('message',e)};
    if(profile.id)mentioned(profile.id);
    else void profile.identified.then(mentioned);
  },
  'card.action.trigger':e=>{
    if(!matchesApp(e))return;
    if(e.action?.value?.op==='pick'){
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

export async function dispatch(kind,e,{route,snap,profile,project,personal,user,chats}){
  if(kind==='action'){
    const live=personal?.state?.get('message:'+e.context?.open_message_id);
    if(live?.personal){
      if(route.role==='personal')await personal.act(e,live);
    }else if(['publish','keep'].includes(e.action.value?.op)){
      if(route.role==='personal')await personal.confirm(e,route,user);
    }else if(snap)await project.action(route,snap,e);
    return;
  }
  const m=e.message,sender=e.sender.sender_id.open_id;
  const home=route.role==='personal'&&sender===personal.owner;
  if(home&&m.chat_type==='p2p'&&!['text','post'].includes(m.message_type)){
    const card=m.message_type==='interactive';
    const full=card&&background(await detail(personal.feishu,m.message_id).catch(()=>null));
    const input=full?.text?full:background(m);
    if(input?.text)await personal.receive(m,card?'查看这张消息卡片':'查看这个附件',route,'bot',user,null,
      {resources:input.resources,card:card?input.text:undefined});
    return;
  }
  const {text,resources}=messageInput(m,profile.id);
  async function receive(quoted){
    const info=m.chat_type==='group'?await personal.feishu('/im/v1/chats/'+encodeURIComponent(m.chat_id)).catch(()=>null):null;
    if(info?.name)chats.remember(m.chat_id,info.name,info.avatar);
    await personal.receive(m,text.replace(/^\/ai\s+/,'').trim(),route,'bot',user,info,{quoted,resources});
  }
  if(home&&(m.chat_type==='p2p'||/^\/ai\s+/.test(text)))return receive();
  await project.input(route,snap,m,text,resources,sender,home?receive:undefined);
}
