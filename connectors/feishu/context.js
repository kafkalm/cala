import {operationKey} from '../shared/routes.js';
import {background,detail,resourceName} from './message-input.js';

// Save only resources actually surfaced to this command. The agent never
// supplies a chat ID, a Feishu message ID or a download key.
export function references(id,files,resources){
  return resources.map(resource=>{
    const ref=operationKey(id,resource.message,resource.key);
    files[ref]=resource;
    return {id:ref,type:resource.type,name:resource.name};
  });
}

async function attachment(cala,api,resource){
  if(!resource?.key)return {error:'当前请求没有这个附件'};
  const data=await api.resource(resource);
  const name=resourceName(resource,data);
  const file=await cala('/v1/attachments',{name,data:data.toString('base64')});
  const result={file,size:data.length};
  if(resource.type==='file'&&!data.includes(0)){
    try{
      const text=new TextDecoder('utf-8',{fatal:true}).decode(data);
      result.text=text.slice(0,16000);
      result.truncated=text.length>result.text.length;
    }catch{} // Binary files are available by reference.
  }
  return result;
}

export async function context(bot,r,user,{cursor,scope,attachment:id}={}){
  // Only the owner's /ai and personal mentions in internal groups use their grant.
  const api=r.via==='user'||(r.group&&r.internal&&user)?user:bot.feishu;
  if(!api)return {error:'无法读取原会话，请提供原文'};
  if(id)return attachment(bot.cala,api,r.files?.[id]).catch(()=>({error:'无法读取附件，请检查读取权限和 8 MiB 大小限制'}));
  if(!r.at)return {error:'缺少消息时间，无法读取历史'};
  const ambient=scope==='ambient';
  let before=r.at,thread=r.thread;
  if(ambient){
    if(!r.group||!thread)return {error:'仅群聊话题可读取话题开始前的群消息'};
    thread='';
    if(r.root&&r.root!==r.message){
      before=r.rootAt;
      if(!before){
        const root=await detail(api,r.root);
        if(root?.chat_id!==r.chat||(root.thread_id&&root.thread_id!==r.thread))return {error:'无法确认话题起点'};
        before=Number(root.create_time);
      }
      if(!(before>0&&before<=r.at))return {error:'无法确认话题起点'};
    }else if(!r.root&&r.parent)return {error:'无法确认话题起点'};
  }
  const params=new URLSearchParams({container_id_type:thread?'thread':'chat',container_id:thread||r.chat,
    sort_type:'ByCreateTimeDesc',page_size:'20',with_sender_name:'true',card_msg_content_type:'user_card_content'});
  if(!thread)params.set('end_time',String(Math.ceil(before/1000)));
  if(ambient)params.set('only_thread_root_messages','true');
  if(cursor)params.set('page_token',cursor);
  const page=await api('/im/v1/messages?'+params);
  const items=[],files={};
  for(const m of page.items||[]){
    if(m.chat_id!==r.chat||m.message_id===r.message||!(Number(m.create_time)<before))continue;
    if(ambient){
      // In topic groups the top-level posts themselves have thread IDs.
      if(m.thread_id===r.thread||m.message_id===r.root||m.root_id||m.parent_id)continue;
    }else if((m.thread_id||'')!==thread&&!(thread&&!m.thread_id&&m.message_id===r.root))continue;
    const input=background(m);
    if(!input?.text)continue;
    const item={at:Number(m.create_time),sender:m.sender?.id===bot.owner?'本人':m.sender?.sender_name||m.sender?.id,
      text:input.text.slice(0,m.msg_type==='interactive'?4000:1200)};
    if(input.resources.length)item.attachments=references(r.id,files,input.resources);
    items.push(item);
  }
  if(Object.keys(files).length)bot.state.addFiles(r.id,files);
  return {items:items.reverse(),next:page.has_more?page.page_token:null};
}
