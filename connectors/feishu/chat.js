import {Conversation} from '../shared/conversation.js';
import {resourceName} from './message-input.js';
import {randomUUID} from 'node:crypto';
const bindings='/v1/connectors/feishu/bindings';
export class Chat extends Conversation {
  constructor(cala,feishu,state,installation='feishu'){super(cala,state,installation);this.feishu=feishu}
  async remoteChannels(){
    return this.role?[]:super.remoteChannels();
  }
  projectChannels(){return super.remoteChannels()}
  async upload(host,resources){
    const result=[];
    for(const resource of resources){
      const data=await this.feishu.resource(resource);
      const name=resourceName(resource,data);
      result.push(await this.routes.write(host,'attachments',{name,data:data.toString('base64')},[resource.message,resource.key]));
    }
    return result;
  }
  show(...args){return showCard(this,...args)}
  unbind(project){return this.cala(bindings+'/'+encodeURIComponent(project)+'/chat',undefined,'DELETE')}
  async bindings(){return (await this.cala(bindings)).bindings}
  async bind(project,target){await this.cala(bindings,{kind:'chat',project_id:project,target})}
}

// Feishu requires update_multi on both the initial message and every PATCH.
export const serializeCard=view=>JSON.stringify({...view,config:{update_multi:true}});
export async function showCard({state,feishu},chat,key,content,ref={},parent,receiver='chat_id'){
  key='card:'+chat+':'+key;
  const old=state.get(key);
  const serialized=serializeCard(content);
  if(old?.sent===serialized)return old.id;
  let id=old?.id;
  if(id)await feishu('/im/v1/messages/'+id,{content:serialized},'PATCH');
  else{
    const uuid=old?.uuid||randomUUID();
    state.set(key,{uuid});
    const data={msg_type:'interactive',content:serialized,uuid};
    const result=parent?await feishu('/im/v1/messages/'+parent+'/reply',data):
      await feishu('/im/v1/messages?receive_id_type='+receiver,{...data,receive_id:chat});
    id=result.message_id;
    if(!id)throw Error('Missing card receipt');
  }
  state.set(key,{id,sent:serialized});
  state.set('message:'+id,{chat,...ref});
  return id;
}
