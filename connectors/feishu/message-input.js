export function messageInput(message,bot){
  const body=JSON.parse(message.content);
  const resources=[];
  const lines=[];
  function add(item){
    const type=item.image_key?'image':'file';
    const key=item.image_key||item.file_key;
    if(key)resources.push({message:message.message_id,type,key,name:item.file_name});
  }
  if(message.message_type==='post'){
    const post=body.content?body:body.zh_cn||body.en_us||Object.values(body)[0];
    if(post?.title)lines.push(post.title);
    for(const row of post?.content||[]){
      lines.push(row.map(item=>{
        if(item.tag==='img'||item.tag==='file')add(item);
        return item.text||'';
      }).join(''));
    }
  }else if(message.message_type==='text')lines.push(body.text);
  else add(body);
  let text=lines.join('\n');
  for(const m of message.mentions||[])if(m.id?.open_id===bot)text=text.replaceAll(m.key,'');
  if(resources.length>8)throw Error('每条消息最多 8 个附件');
  return {text:text.trim()||resources.map(r=>r.name||'图片').join('、'),resources};
}

// A standalone file cannot carry an @mention. The owner can reply to it with
// "@Cala fix this"; fetch just that quoted message, on demand.
export async function quotedResources(message, owner, feishu){
  const result=await feishu('/im/v1/messages/'+encodeURIComponent(message.parent_id));
  const quoted=result.items?.[0];
  if(quoted?.chat_id!==message.chat_id||quoted?.sender?.id!==owner||!['image','file','post'].includes(quoted.msg_type))return [];
  return messageInput({...quoted,message_type:quoted.msg_type,content:quoted.body.content},undefined).resources;
}
