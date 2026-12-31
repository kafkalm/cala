import {Channel} from '../shared/channel.js';
import {operationKey} from '../shared/routes.js';
import {background,quotedMessage} from './message-input.js';
import {context,references} from './context.js';
import {button,card,replyCard,approval,answerText} from './cards.js';
import {answerForm} from './question.js';
import {currentStep,withActivity} from './activity.js';
import {showCard,serializeCard} from './chat.js';

const encode=encodeURIComponent;
const direct=r=>r.via==='bot'&&!r.group;
// Feishu rejects fractional seconds in message search (99992402).
const searchTime=ms=>new Date(ms).toISOString().slice(0,19)+'Z';
export class Personal extends Channel {
  nextSearchAt=0;
  constructor(cala,feishu,state,env){
    super(cala,state,'feishu',env.CALA_FEISHU_ACCOUNT||'default');
    const show=(r,result)=>this.update(r,result);
    const question={show,decode:(request,value,response)=>response||(typeof value==='string'
      ?answerText(request,value.replace(/^回答\s+/,'').trim()):answerForm(request,value))};
    this.questions={text:question,single:question,multiple:question,form:question};
    this.approval={show,decode:(request,value,response)=>response||answerText(request,value)};
    Object.assign(this,{feishu,owner:env.FEISHU_OWNER_OPEN_ID,app:env.FEISHU_APP_ID});
  }
  id(m){return operationKey(this.app,'personal',m)}
  async receive(m,text,route,via,user,chat,{quoted,resources=[],card}={}){
    if(!text||!m.message_id||!m.chat_id)return;
    const {state}=this;
    const id=this.id(m.message_id);
    if(state.command(id)||state.get('out:'+m.message_id))return;
    const group=via==='bot'?m.chat_type!=='p2p':chat?.chat_mode==='group'||chat?.chat_mode==='topic';
    const command={id,message:m.message_id,chat:m.chat_id,thread:m.thread_id||'',root:m.root_id,parent:m.parent_id,name:chat?.name,group,
      at:Number(m.create_time),internal:chat?.external===false,
      via,visibility:route.visibility,text};
    const stop=(text==='stop'||text==='停止')&&(via==='user'||!group)&&!resources.length;
    // Only a quoted live card can steer a running request.
    let flow;
    if(direct(command)&&m.parent_id&&!resources.length&&!stop){
      const ref=state.get('message:'+m.parent_id);
      const target=ref?.personal&&state.command(ref.personal);
      if(target&&direct(target)&&target.chat===command.chat&&target.thread===command.thread){
        if(target.phase==='sent'&&target.receipt===m.parent_id)flow=target.flow;
        if(target.phase==='running'&&target.live===m.parent_id){
          const result=await this.request(target.id);
          if(result.request?.interaction.kind==='question'&&ref.request===result.request.id){
            await this.answer(target,result.request,text);
          }else if(!ref.request&&result.state==='running'&&ref.flow&&ref.flow===result.flow){
            await this.append(target,id,text,ref.flow);
          }else{
            // The card can change workers before the next poll. Never send
            // a late correction to the new worker or turn it into a new job.
            await this.feishu('/im/v1/messages/'+encode(m.parent_id)+'/reply',{
              msg_type:'text',content:JSON.stringify({text:'卡片状态已变化，这条回复未提交。请查看最新卡片。'}),uuid:id});
          }
          state.set('out:'+m.message_id,true);
          return;
        }
      }
    }
    if(stop){
      if(!state.create(command))return;
      const matches=state.active().filter(r=>r.id!==id&&r.chat===command.chat&&r.thread===command.thread&&
        (!m.parent_id||r.message===m.parent_id||r.live===m.parent_id));
      if(matches.length!==1){state.advance(id,'ambiguous');return}
      const target=matches[0];
      if(target.phase==='received')state.advance(target.id,'cancelled');
      else {
        const {stopped}=await this.stop(target.id);
        if(!stopped.length){state.advance(id,'not_running');return}
        if(!target.live)state.advance(target.id,'stopped');
      }
      state.advance(id,'done',{target:target.id});
      return;
    }
    if(quoted===undefined)quoted=await quotedMessage(via==='user'?user:this.feishu,m).catch(()=>null);
    if(!quoted&&via==='bot'&&group&&command.internal&&user){
      quoted=await quotedMessage(user,m).catch(()=>null);
    }
    const quote=quoted?.text||'';
    if(m.root_id&&(!m.parent_id||m.parent_id===m.root_id))command.rootAt=quoted?.at;
    const files={};
    const attachments=references(id,files,resources);
    const quote_attachments=references(id,files,quoted?.resources||[]);
    if(attachments.length||quote_attachments.length)command.files=files;
    const {selection}=await this.cala('/v1/bot/agent');
    const publish=!direct(command)&&route.visibility==='original'&&(via==='bot'||user?.canSend);
    const input={...selection,id,text,...(flow?{flow}:{home:true}),space:'personal',zone:Intl.DateTimeFormat().resolvedOptions().timeZone,
      channel:this.channel(command,publish),
      chat:{source:via,group,name:chat?.name||null,topic:!!command.thread,quote,
        card:card?.slice(0,4000)||null,attachments,quote_attachments,
        quote_unavailable:!!(m.parent_id||m.root_id)&&!quote}};
    if(state.create({...command,input}))await this.start(id,input);
  }
  // Mentions and /ai share history in the same chat and topic, even after a rename.
  channel(command,publish=false){
    const conversation=operationKey(this.app,'conversation',command.chat,command.thread);
    const channel=this.describe(conversation,k=>k!=='publish'||publish);
    if(command.group&&command.thread)channel.routing='session';
    return channel;
  }
  append(target,id,text,flow){
    return this.cala('/v1/bot/send',{id,text,flow,appendTo:target.id,channel:this.channel(target)});
  }
  stop(id){return this.request(id,'DELETE')}
  // Keep execution details in the owner's DM, including for group commands.
  async show(r,view,request,flow){
    const id=await showCard(this,this.owner,'live:'+r.id,view,{personal:r.id,request,flow},null,'open_id');
    if(!r.live)this.state.update(r.id,{live:id});
    return id;
  }
  async act(e,ref){
    const r=this.state.command(ref.personal);
    if(e.operator?.open_id!==this.owner||r?.phase!=='running'||r.live!==e.context.open_message_id)return;
    const {op,id,response}=e.action.value;
    if(op==='stop'&&id===r.id)return this.stop(r.id);
    if(op!=='answer'||!id||id!==ref.request)return;
    const {request}=await this.request(r.id);
    if(request?.id!==id)return;
    await this.answer(r,request,e.action.form_value||{},response);
  }
  async answer(r,request,value,response){
    let reply;
    try{
      reply=this.handler(request).decode(request,value,response);
    }
    catch(err){
      await this.feishu('/im/v1/messages/'+encode(r.live)+'/reply',{
        msg_type:'text',content:JSON.stringify({text:err.message})});
      return;
    }
    await this.cala('/v1/bot/actions',{id:request.id,reply});
  }
  async update(r,result){
    const {request,draft,activity}=result;
    // Replacing a form while another tool runs discards the user's local selections.
    if(request&&this.state.get('message:'+r.live)?.request===request.id)return;
    const title=currentStep(result);
    const view=request?approval(request,true):draft?replyCard(title,draft):card(title,r.text);
    if(r.name)view.header.title.content=(view.header.title.content+' · '+r.name).slice(0,100);
    view.elements.push({tag:'action',actions:[button('停止',{op:'stop',id:r.id})]});
    await this.show(r,withActivity(view,activity),request?.id,result.flow);
  }
  context(r,user,options){return context(this,r,user,options)}
  async search(user,route){
    const {state,owner}=this;
    const now=Date.now();
    if(now<this.nextSearchAt)return;
    this.nextSearchAt=now+5000;
    // Overlap for search indexing latency, never replay pre-consent messages.
    const since=Math.max(user.since,(state.get('searchTo')||now)-120000);
    const found=[];
    let cursor;
    do{
      const page=await user('/im/v1/messages/search?page_size=50'+(cursor?'&page_token='+encode(cursor):''),
        {query:'ai',filter:{from_ids:[owner],time_range:{start_time:searchTime(since),end_time:searchTime(now)}}});
      const ids=(page.items||[]).map(item=>item.meta_data?.message_id).filter(id=>id&&!state.command(this.id(id))&&!state.get('out:'+id));
      if(ids.length){
        const params=new URLSearchParams(ids.map(id=>['message_ids',id]));
        const {items}=await user('/im/v1/messages/mget?'+params);
        for(const m of items||[]){
          if(!ids.includes(m.message_id)||m.sender?.id!==owner||!(Number(m.create_time)>=user.since)||m.mentions?.length)continue;
          if(!['text','post'].includes(m.msg_type))continue;
          const input=background(m);
          const match=input?.text.match(/^\/ai\s+([\s\S]+)$/);
          if(match)found.push({m,text:match[1].trim(),resources:input.resources});
        }
      }
      cursor=page.has_more&&(page.page_token||page.next_page_token);
    }while(cursor);
    for(const {m,text,resources} of found.sort((a,b)=>a.m.create_time-b.m.create_time)){
      const chat=await user('/im/v1/chats/'+encode(m.chat_id));
      if(chat.external!==false)continue;
      await this.receive(m,text,route,'user',user,chat,{resources});
    }
    state.set('searchTo',now);
  }
  async send(r,result,route,user){
    if(result.reply&&direct(r))return this.directReply(r,result);
    const title=result.reply?'已完成':result.state==='stopped'?'已停止':'执行中断';
    if(r.live)await this.show(r,withActivity(card(title,r.text),result.activity,true)).catch(()=>{});
    if(result.reply)await this.preview(r,result.reply,route,user);
    else this.state.advance(r.id,result.state==='idle'?'empty':result.state);
  }
  async directReply(r,{reply,activity,flow}){
    this.state.advance(r.id,'sending',{reply});
    try{
      const receipt=await this.show(r,withActivity(replyCard('已完成',reply),activity,true)).catch(async err=>{
        // A timeout may already have delivered the answer. Only fall back on a rejection.
        if(!err.code)throw err;
        const sent=await this.feishu('/im/v1/messages?receive_id_type=open_id',{
          receive_id:this.owner,msg_type:'text',content:JSON.stringify({text:reply}),uuid:r.id});
        if(!sent.message_id)throw Error('Missing receipt');
        return sent.message_id;
      });
      this.state.advance(r.id,'sent',{receipt,flow:flow||r.flow});
    }catch(e){this.state.advance(r.id,e.code?'draft':'uncertain')}
  }
  async preview(r,reply,route,user){
    const {state,feishu,owner}=this;
    const visible=r.visibility==='original'&&route.visibility==='original';
    const publish=visible&&(!r.methods||r.methods.includes('publish'))&&(r.via==='bot'||user?.canSend)&&reply.length<=6000;
    const target=r.name||r.chat;
    const title='Cala Bot · '+target;
    const preview=card(title,r.text.slice(0,140)+'\n\n'+reply.slice(0,6500));
    if(publish){
      const send=button(r.via==='bot'?'以 Cala Bot 回复':'以本人回复',{op:'publish',id:r.id});
      const keep=button('保留草稿',{op:'keep',id:r.id});
      if(reply.length<=1000){
        preview.elements[0].text.content=r.text.slice(0,140);
        preview.elements.push({tag:'form',name:'reply',elements:[
          {tag:'input',name:'body',input_type:'multiline_text',default_value:reply,max_length:1000,required:true},
          {...send,name:'send',action_type:'form_submit',type:'primary'},
          {...keep,name:'keep',action_type:'form_submit'}
        ]});
      }else preview.elements.push({tag:'action',actions:[send,keep]});
    }
    state.advance(r.id,'previewing',{reply});
    try{
      let result;
      if(r.group){
        try{
          result=await feishu('/ephemeral/v1/send',{chat_id:r.chat,open_id:owner,msg_type:'interactive',card:preview});
        }catch(e){if(!e.code)throw e}
      }
      const ephemeral=!!result;
      if(!result)result=await feishu('/im/v1/messages?receive_id_type=open_id',{
        receive_id:owner,msg_type:'interactive',content:serializeCard(preview),uuid:r.id});
      state.advance(r.id,publish?'review':'private',{preview:result.message_id,ephemeral});
    }catch(e){state.advance(r.id,e.code?'draft':'uncertain')}
  }
  async confirm(e,route,user){
    const {state}=this;
    const {op,id}=e.action.value;
    const r=state.command(id);
    if(e.operator?.open_id!==this.owner||r?.phase!=='review'||!r.preview||r.preview!==e.context.open_message_id)return;
    const reply=e.action.form_value?.body??r.reply;
    if(typeof reply!=='string'||!reply.trim())return;
    if(op==='keep'||route.visibility!=='original'||r.via==='user'&&!user?.canSend){
      state.advance(id,'draft',{reply});
      return this.closePreview(r,'已保留草稿',reply);
    }
    if(op!=='publish')return;
    return this.publish(r,reply,user);
  }
  async publish(r,reply,user){
    const {state}=this,{id}=r;
    const api=r.via==='user'?user:this.feishu;
    state.advance(id,'sending',{reply,confirmed:Date.now()});
    try{
      const sent=await api('/im/v1/messages/'+encode(r.message)+'/reply',{uuid:operationKey(id,'send'),
        msg_type:'text',content:JSON.stringify({text:reply}),reply_in_thread:!!r.thread});
      if(!sent.message_id)throw Error('Missing receipt');
      state.set('out:'+sent.message_id,true);
      state.advance(id,'sent',{receipt:sent.message_id});
    }catch(e){
      state.advance(id,e.code?'review':'uncertain');
      if(!e.code)await this.closePreview(r,'发送结果待确认',reply);
      return;
    }
    await this.closePreview(r,'已回复',reply);
  }
  async closePreview(r,status,reply){
    // Receipt from the original send is final, even if the preview expired.
    if(r.ephemeral)return this.feishu('/ephemeral/v1/delete',{message_id:r.preview}).catch(()=>{});
    const content=serializeCard(card(status+' · '+(r.name||r.chat),reply));
    await this.feishu('/im/v1/messages/'+encode(r.preview),{content},'PATCH').catch(()=>{});
  }
}
