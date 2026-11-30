import {createHash,randomUUID} from 'node:crypto';
import {Conversation} from '../shared/conversation.js';

export class SlackChat extends Conversation {
  constructor(cala,client,state,installation,account){
    super(cala,state,installation);
    this.client=client;this.account=account;
  }
  get supportsBase(){return false}
  async bindings(){if(this.account)return (await this.cala('/v1/connectors/slack/bindings?account='+encodeURIComponent(this.account))).bindings;return this.state.get('channels')||[]}
  async unbind(project){if(this.account)return this.cala('/v1/connectors/slack/bindings/'+encodeURIComponent(project)+'?account='+encodeURIComponent(this.account),undefined,'DELETE');this.state.set('channels',(await this.bindings()).filter(b=>b.project_id!==project))}
  async bind(project_id,target){
    if(this.account)return this.cala('/v1/connectors/slack/bindings',{account:this.account,project_id,target});
    const channels=await this.bindings();
    if(!channels.some(b=>b.target===target))this.state.set('channels',[...channels,{kind:'chat',project_id,target}]);
  }
  async show(channel,key,card,ref={},parent){
    const cache='card:'+channel+':'+key;
    const old=this.state.get(cache);
    const signature=JSON.stringify(card);
    if(old?.sent===signature)return old.id;
    const title=card.header.title.content;
    const blocks=[{type:'header',text:{type:'plain_text',text:title}}];
    for(const part of card.elements){
      if(part.text){
        const chars=Array.from(part.text.content||' ');
        for(let i=0;i<chars.length;i+=2000)
          blocks.push({type:'section',text:{type:'plain_text',text:chars.slice(i,i+2000).join('')}});
      }else if(part.actions){
        blocks.push({type:'actions',elements:part.actions.map(({text,value},i)=>{
          const action=createHash('sha256').update(JSON.stringify([key,value])).digest('hex');
          this.state.set('action:'+channel+':'+action,value);
          return {type:'button',action_id:'cala_'+i,text:{type:'plain_text',text:text.content.slice(0,75)},value:action};
        })});
      }
    }
    const payload={channel,text:title,blocks,unfurl_links:false,unfurl_media:false};
    const uuid=old?.uuid||randomUUID();
    this.state.set(cache,{...old,uuid});
    const thread=parent && (this.state.get('thread:'+channel+':'+parent)||parent);
    if(thread)payload.thread_ts=thread;
    const message=old?.id?await this.client.chat.update({...payload,ts:old.id}):
      await this.client.chat.postMessage({...payload,client_msg_id:uuid});
    const id=message.ts||old?.id;
    this.state.set(cache,{id,sent:signature,uuid});
    if(thread)this.state.set('thread:'+channel+':'+id,thread);
    this.state.set('message:'+channel+':'+id,{chat:channel,...ref});
    return id;
  }
}
