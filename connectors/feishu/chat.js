import {Conversation} from '../shared/conversation.js';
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
      const name=resource.name||('image.'+(data[0]===0xff?'jpg':data.toString('ascii',0,4)==='RIFF'?'webp':data.toString('ascii',0,3)==='GIF'?'gif':'png'));
      result.push(await this.routes.write(host,'attachments',{name,data:data.toString('base64')},[resource.message,resource.key]));
    }
    return result;
  }
  async show(chat,key,content,ref={},parent){
    key='card:'+chat+':'+key;
    const old=this.state.get(key);
    const serialized=JSON.stringify(content);
    if(old?.sent===serialized)return old.id;
    let id=old?.id;
    if(id)await this.feishu('/im/v1/messages/'+id,{content:serialized},'PATCH');
    else{
      const uuid=old?.uuid||randomUUID();
      this.state.set(key,{uuid});
      const data={msg_type:'interactive',content:serialized,uuid};
      const result=parent?await this.feishu('/im/v1/messages/'+parent+'/reply',data):
        await this.feishu('/im/v1/messages?receive_id_type=chat_id',{...data,receive_id:chat});
      id=result.message_id;
    }
    this.state.set(key,{id,sent:serialized});
    this.state.set('message:'+id,{chat,...ref});
    return id;
  }
  unbind(project){return this.cala(bindings+'/'+encodeURIComponent(project)+'/chat',undefined,'DELETE')}
  async bindings(){return (await this.cala(bindings)).bindings}
  async bind(project,target){await this.cala(bindings,{kind:'chat',project_id:project,target})}
  get supportsBase(){return true}
  async attachBase(address,space_id){
      const url=new URL(address);
      const token=url.pathname.match(/^\/base\/([a-zA-Z0-9]+)\/?$/)?.[1];
      const lark=this.feishu.brand==='lark';
      if(!token||!url.hostname.endsWith(lark?'.larksuite.com':'.feishu.cn'))throw Error('请使用'+(lark?' Lark ':'飞书')+'的独立 Base 链接');
      await this.cala(bindings,{kind:'base',space_id,target:token});
  }
}
