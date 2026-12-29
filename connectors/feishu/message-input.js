// Only visit visible card fields. Button callbacks and form values are not text.
function cardText(body,add){
  if(body.user_dsl){
    try{body=JSON.parse(body.user_dsl)}catch{} // Keep the simplified card.
  }
  const lines=[];
  function visit(node){
    if(typeof node==='string'){if(node.trim())lines.push(node.trim());return}
    if(!node||typeof node!=='object')return;
    if(Array.isArray(node))return node.forEach(visit);
    if(node.tag==='img'||node.tag==='file')add(node);
    for(const field of ['header','title','subtitle','body','text','content','alt','fields','columns','elements','actions','href','url','multi_url']){
      visit(node[field]);
    }
    for(const action of node.behaviors||[])if(action.type==='open_url')visit(action.default_url);
    visit(node.card_link);
    if(node.i18n_elements){
      const locales=node.i18n_elements;
      visit(locales.zh_cn||locales.en_us||Object.values(locales)[0]);
    }
  }
  visit(body);
  return lines.join('\n');
}

export function messageInput(message,bot){
  const body=JSON.parse(message.content??message.body?.content);
  const kind=message.message_type||message.msg_type;
  const resources=[];
  const lines=[];
  function add(item){
    const image=item.image_key||item.img_key;
    const type=image?'image':'file';
    const key=image||item.file_key;
    if(key&&!resources.some(r=>r.key===key))resources.push({message:message.message_id,type,key,name:item.file_name});
  }
  if(kind==='post'){
    const post=body.content?body:body.zh_cn||body.en_us||Object.values(body)[0];
    if(post?.title)lines.push(post.title);
    for(const row of post?.content||[]){
      lines.push(row.map(item=>{
        if(item.tag==='img'||item.tag==='file')add(item);
        return item.text||'';
      }).join(''));
    }
  }else if(kind==='text')lines.push(body.text);
  else if(kind==='interactive')lines.push(cardText(body,add));
  else if(['image','file','audio','media'].includes(kind)){
    // Videos also have an image_key for the poster.
    add(body.file_key?{file_key:body.file_key,file_name:body.file_name}:body);
  }
  let text=lines.join('\n');
  for(const m of message.mentions||[])if(bot&&m.id?.open_id===bot)text=text.replaceAll(m.key,'');
  if(resources.length>8){
    if(message.message_type)throw Error('每条消息最多 8 个附件');
    resources.length=8;
  }
  return {text:text.trim()||resources.map(r=>r.name||(r.type==='image'?'图片':'文件')).join('、'),resources};
}

export function background(m){
  if(!m||m.deleted)return;
  try{return messageInput(m)}catch{} // One broken message must not hide its neighbors.
}

export async function detail(api,id){
  const result=await api('/im/v1/messages/'+encodeURIComponent(id)+'?card_msg_content_type=user_card_content');
  return result.items?.[0];
}

export async function quotedMessage(api,m){
  const id=m.parent_id||m.root_id;
  if(!id)return;
  const quoted=await detail(api,id);
  if(quoted?.chat_id!==m.chat_id||(m.thread_id&&quoted.thread_id&&m.thread_id!==quoted.thread_id))return;
  const input=background(quoted);
  if(input)return {...input,text:input.text.slice(0,4000),at:Number(quoted.create_time)};
}

export function resourceName(resource,data){
  if(resource.name)return resource.name;
  if(resource.type!=='image')return 'file';
  return 'image.'+(data[0]===0xff?'jpg':data.toString('ascii',0,4)==='RIFF'?'webp':data.toString('ascii',0,3)==='GIF'?'gif':'png');
}

// A standalone file cannot carry an @mention. The owner can reply to it with
// "@Cala fix this"; fetch just that quoted message, on demand.
export async function quotedResources(message, owner, feishu){
  const result=await feishu('/im/v1/messages/'+encodeURIComponent(message.parent_id));
  const quoted=result.items?.[0];
  if(quoted?.chat_id!==message.chat_id||quoted?.sender?.id!==owner||!['image','file','post'].includes(quoted.msg_type))return [];
  return messageInput({...quoted,message_type:quoted.msg_type,content:quoted.body.content},undefined).resources;
}
