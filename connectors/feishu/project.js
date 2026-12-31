import {button,card} from './cards.js';
import {quotedMessage} from './message-input.js';
import {qualified} from '../shared/routes.js';

function picker(text,projects){
  const label=p=>[p.space_name,p.name].filter(Boolean).join(' / ');
  const actions=projects.length<=4?
    projects.map(p=>button(label(p),{op:'pick',project:p.id})):
    [{tag:'select_static',placeholder:{tag:'plain_text',content:'选择项目'},value:{op:'pick'},
      options:projects.map(p=>({text:{tag:'plain_text',content:label(p)},value:p.id}))}];
  return card('选择本次项目',text,actions);
}

// A project can have several groups. Publish only tasks started in this chat.
export class ProjectBot {
  constructor(chat){this.chat=chat}
  async board({route,bindings,remote_projects=[]},local){
    route.bindings=bindings;
    const {chat}=this;
    // Discover executor-side bindings created before the owner kept memberships.
    if(this.discovered&&!remote_projects.length)return local;
    const direct=await chat.projectChannels();
    this.discovered=true;
    if(!remote_projects.length)return local;
    // A disabled or offline destination must not redirect a bound group to an unrelated project.
    route.bindings=bindings.concat(remote_projects.flatMap(p=>p.groups.map(target=>({...p,kind:'chat',target}))));
    const board={projects:[...local.projects],topics:[...local.topics],tasks:[...local.tasks]};
    for(const host of new Set(remote_projects.map(p=>p.host))){
      try{
        const remote=await chat.routes.request(host,'snapshot');
        for(const p of remote.projects){
          const membership=remote_projects.find(r=>r.host===host&&r.project_id===p.id);
          if(!membership)continue;
          if(membership.groups.length&&!direct.some(b=>b.host===host&&b.project_id===p.id&&!b.unavailable))continue;
          board.projects.push({...p,host});
        }
        board.topics.push(...remote.topics);
        board.tasks.push(...remote.tasks.map(t=>({...t,host})));
        const cursor=qualified(host,'cursor');
        const page=await chat.routes.request(host,'events?after='+(chat.state.get(cursor)||0));
        for(const e of page.events){
          const key='summary:'+qualified(host,e.task_id);
          if(e.kind==='started')chat.state.set(key,'');
          if(['completed','failed','interrupted'].includes(e.kind))
            chat.state.set(key,String(e.payload.summary||e.payload.error||e.payload.reason||'').slice(0,5000));
        }
        if(page.events.length)chat.state.set(cursor,page.next_cursor);
      }catch(err){console.error('Project host',host,err.message)}
    }
    return board;
  }
  candidates(route,snap,group){
    const bound=route.bindings?.filter(b=>b.kind==='chat'&&b.target===group)??[];
    return snap.projects.filter(p=>route.project_ids.includes(p.id)&&
      (!bound.length||bound.some(b=>b.project_id===p.id&&(b.host||'local')===(p.host||'local'))));
  }
  async input(route,snap,m,text,resources,sender,personal){
    if(!text)return;
    const {chat}=this,{state,routes}=chat;
    const group=m.chat_id,parent=m.message_id;
    const ref=state.get('message:'+m.parent_id);
    if(ref?.projectBot){
      if(!snap||!this.valid(ref,group,route,snap))return;
      const host=ref.host||'local';
      const attachments=resources.length?{attachments:await chat.upload(host,resources)}:{};
      await routes.write(host,'tasks/'+ref.task+'/reply',{prompt:text,...attachments},[group,parent]);
      return;
    }
    // A project card has an explicit target. Otherwise the owner's topic
    // already identifies a session, so skip project intent matching.
    if(personal&&m.thread_id)return personal();
    const projects=snap?this.candidates(route,snap,group):[];
    if(!projects.length)return personal?.();
    const quoted=await quotedMessage(chat.feishu,m).catch(()=>null);
    const quote=quoted?.text;
    const prompt=quote?text+'\n\n引用的飞书消息（仅供参考）\n'+quote:text;
    const request={chat:group,parent,sender,text,prompt,resources};
    if(!personal&&projects.length===1)return this.start(request,projects[0]);
    const context=projects.map(p=>({id:p.id,name:p.name,space:p.space_name,
      topics:snap.topics.filter(t=>t.project_id===p.id).slice(0,5).map(t=>t.title)}));
    const match=await chat.cala('/v1/connectors/feishu/match',{
      prompt,projects:context,...(personal&&{owner_intent:true})
    }).catch(()=>null);
    const selected=projects.find(p=>p.id===match?.project_id);
    if(selected)return this.start(request,selected);
    // Only an explicit project decision may put the owner's message on a group card.
    if(personal&&(!match?.pick||projects.length===1))return personal(quoted);
    await chat.show(group,'project-request:'+parent,picker(text,projects),
      {...request,choices:projects.map(p=>p.id)},parent);
  }
  async start(request,project,cardId){
    const {chat}=this,{state,routes}=chat;
    const {chat:group,parent,text,prompt,resources}=request,host=project.host||'local';
    const attachments=resources.length?{attachments:await chat.upload(host,resources)}:{};
    const source=await chat.captureSource(group,parent,text);
    const {task,topic}=await routes.write(host,'topics/start',{project_id:project.id,title:text.slice(0,100),prompt,source,...attachments},[group,parent]);
    const ref={projectBot:true,chat:group,host,anchor:project.id,topic:topic.id,task:task.id,parent,key:'project-request:'+parent};
    state.set('project-task:'+qualified(host,task.id),ref);
    if(cardId){
      state.set('message:'+cardId,ref);
      await chat.show(group,ref.key,card(task.title||text,'进行中',[button('中断',{op:'stop'})]),ref,parent);
    }
  }
  valid(ref,group,route,snap){
    return ref?.projectBot&&ref.chat===group&&route.project_ids.includes(ref.anchor)&&
      snap.projects.some(p=>p.id===ref.anchor&&(p.host||'local')===(ref.host||'local'))&&
      snap.topics.some(t=>t.id===ref.topic&&t.project_id===ref.anchor)&&
      snap.tasks.some(t=>t.id===ref.task&&t.topic_id===ref.topic);
  }
  async action(route,snap,e){
    const {context,action}=e,id=context.open_message_id,group=context.open_chat_id;
    const ref=this.chat.state.get('message:'+id);
    const op=action.value?.op;
    if(op==='pick'){
      if(!ref?.choices||ref.chat!==group||!ref.sender||ref.sender!==e.operator?.open_id)return;
      const choice=action.option??action.value.project;
      if(!ref.choices.includes(choice))return;
      const project=this.candidates(route,snap,group).find(p=>p.id===choice);
      if(project)await this.start(ref,project,id);
      return;
    }
    if(!this.valid(ref,group,route,snap))return;
    if(op==='stop'||op==='resume')
      await this.chat.routes.write(ref.host||'local','tasks/'+ref.task+'/'+(op==='stop'?'interrupt':'resume'),{},[id,e.event_id||e.token]);
  }
  async sync(route,snap){
    const {chat}=this;
    const selected=new Set(route.project_ids);
    const topics=new Map(snap.topics.filter(t=>selected.has(t.project_id)).map(t=>[t.id,t.project_id]));
    for(const task of snap.tasks){
      if(!topics.has(task.topic_id))continue;
      const key=qualified(task.host||'local',task.id);
      const ref=chat.state.get('project-task:'+key);
      if(!ref||ref.topic!==task.topic_id||ref.anchor!==topics.get(task.topic_id)||
         !snap.projects.some(p=>p.id===ref.anchor&&(p.host||'local')===(ref.host||'local')))continue;
      const active=['running','needs_input','waiting_for_approval'].includes(task.status);
      const summary=active?'':chat.state.get('summary:'+key);
      const actions=active?[button('中断',{op:'stop'})]:task.status==='interrupted'?[button('继续执行',{op:'resume'})]:[];
      const status={running:'进行中',needs_input:'等待回答',waiting_for_approval:'等待审批',completed:'已完成',failed:'失败',interrupted:'已中断'};
      await chat.show(ref.chat,ref.key||'project:'+task.id,card(task.title,[status[task.status]||task.status,summary].filter(Boolean).join('\n'),actions),ref,ref.parent);
    }
  }
}
