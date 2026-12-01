import {Routes,qualified} from './routes.js';
import {card,button,approval,answerText} from '../feishu/cards.js';

export function conflictingChannels(bindings,direct){
  const destinations=new Map(),conflicts=new Set();
  for(const b of [...bindings.filter(b=>b.kind==='chat'),...direct]){
    const destination=JSON.stringify([b.host||'local',b.project_id]);
    if(destinations.has(b.target)&&destinations.get(b.target)!==destination)conflicts.add(b.target);
    destinations.set(b.target,destination);
  }
  return conflicts;
}

export class Conversation {
  constructor(cala,state,installation){Object.assign(this,{cala,state});this.routes=new Routes(cala,state,installation)}
  async remoteChannels(){
    const stored=await this.cala('/v1/connector-channels?platform='+this.connection.platform+'&account='+encodeURIComponent(this.connection.account));
    const {host_id:owner}=await this.cala('/v1/pairing/host');
    const {peers}=await this.cala('/v1/peers');
    const remote=await Promise.all(peers.map(async p=>{
      const cache='external-channels:'+p.host_id+':'+this.connection.platform+':'+this.connection.account;
      const unavailable=()=>(this.state.get(cache)||[]).map(b=>({...b,unavailable:true}));
      if(p.state!=='online')return unavailable();
      try{
        const list=await this.routes.request(p.host_id,'external-channels?host='+encodeURIComponent(owner)+'&platform='+this.connection.platform+'&account='+encodeURIComponent(this.connection.account));
        const bindings=list.map(b=>({...b,host:p.host_id}));
        this.state.set(cache,bindings);
        return bindings;
      }catch{return unavailable()}
    }));
    return [...new Map([...stored,...remote.flat()].map(b=>[JSON.stringify([b.host,b.project_id,b.target]),b])).values()];
  }
  welcome(chat){
    return this.show(chat,'welcome',card('连接 Cala 项目','选择此群对应的项目',[button('绑定 Project',{op:'choose'})]));
  }
  async input(chat,text,parent,id,action,resources=[]){
    const snap=await this.cala('/v1/snapshot');
    const all=await this.bindings();
    const bound=all.find(b=>b.kind==='chat'&&b.target===chat)?.project_id;
    let project=snap.projects.some(p=>p.id===bound)?bound:undefined;
    const ref=this.state.get('message:'+chat+':'+parent)||this.state.get('message:'+parent)||{};
    if(ref.chat && ref.chat!==chat)throw Error('此卡属于其他项目群');
    let direct;
    if(this.connection){
      const bindings=await this.remoteChannels();
      if(conflictingChannels(all,bindings).has(chat))throw Error('此群绑定了多个项目，请先在 Cala 保留一个项目。');
      if(ref.direct||!project)direct=bindings.find(b=>b.target===chat && (!ref.host||b.host===ref.host) && (!ref.anchor||b.project_id===ref.anchor));
      if(direct?.unavailable)throw Error('设备连接暂不可用，请稍后重试');
      if(ref.direct&&!direct)throw Error('设备与项目的绑定已失效');
      if(direct)project=direct.project_id;
    }
    const info=(message,buttons=[])=>this.show(chat,'result:'+id,card('Cala',message,buttons));
    const bind=async p=>{
      if(!snap.projects.some(x=>x.id===p))throw Error('项目不存在');
      if(project && project!==p)throw Error('请先在 Cala 解除原绑定');
      if(all.some(b=>b.kind==='chat'&&b.project_id===p&&b.target!==chat))throw Error('此项目已有群，请先在 Cala 解除绑定');
      await this.bind(p,chat);
      return info('项目已绑定。@我发送目标即可新建 Topic。'+(this.supportsBase?'同步看板：@我 接入表格 <Base 链接>':''));
    };
    if(action?.op==='bind')return bind(action.project);
    if(text==='解除绑定' && project){
      if(direct)throw Error('请在 Cala 项目设置解除此绑定');
      await this.unbind(project);
      return info('已解除群绑定');
    }
    if(action?.op==='choose'||text==='绑定'){
      return info('选择此群的 Cala 项目',snap.projects.map(p=>button([p.space_name,p.name].filter(Boolean).join(' / '),{op:'bind',project:p.id})));
    }
    if(action && !ref.chat)throw Error('卡片不属于当前群或已失效');
    if(!project)return this.welcome(chat);
    if(ref.anchor && ref.anchor!==project)throw Error('此卡所属项目已解绑');
    if(ref.draft && action)return this.editDraft(chat,project,ref.draft,action,direct);
    const host=direct?.host||ref.host||'local', target=direct?.project_id||this.routes.project(project,host);
    if(!target)throw Error('设备与项目的绑定已失效');
    const source=host==='local'?snap:await this.routes.request(host,'snapshot');
    const topics=source.topics.filter(t=>t.project_id===target);
    const task=source.tasks.find(t=>t.id===ref.task&&topics.some(o=>o.id===t.topic_id));
    const topic=topics.find(t=>t.id===ref.topic);
    let req=source.requests.find(r=>r.id===ref.request&&r.task_id===task?.id);
    const attachments=async()=>resources.length?{attachments:await this.upload(host,resources)}:{};
    const send=(path,body)=>this.routes.write(host,path,body,[chat,id]);
    if(this.connection?.platform==='slack' && topic && !task && (action?.op==='answerThread'||text.startsWith('回答 '))){
      const tasks=source.tasks.filter(t=>t.topic_id===topic.id);
      const questions=source.requests.filter(r=>r.interaction?.kind==='question'&&tasks.some(t=>t.id===r.task_id));
      const reply=action?ref.answer:text.slice(3);
      if(action && typeof reply!=='string')throw Error('回答已失效');
      if(!action && questions.length>1){
        const choices=questions.filter(r=>!r.interaction.questions.some(q=>q.secret));
        if(!choices.length)throw Error('私密问题请在 Cala 中回答');
        return this.show(chat,'choose-question:'+id,card('回答哪个问题？','',choices.map(r=>button(tasks.find(t=>t.id===r.task_id).title+' · '+r.interaction.questions[0].text,{op:'answerThread',request:r.id}))),{...ref,answer:reply},parent);
      }
      req=action?questions.find(r=>r.id===action.request):questions[0];
      if(!req)throw Error('请求已经处理或已失效');
      return send('tasks/'+req.task_id+'/requests/'+req.id+'/respond',{response:answerText(req,reply)});
    }
    if(action?.op==='replyTask'){
      const selected=source.tasks.find(t=>t.id===action.task&&t.topic_id===topic?.id);
      if(!selected||!ref.reply)throw Error('目标任务已变更');
      return send('tasks/'+selected.id+'/reply',{prompt:ref.reply});
    }
    if(action && !['run','stop','resume','answer'].includes(action.op))throw Error('未知操作');
    if(this.supportsBase && text.startsWith('接入表格 ')){
      await this.attachBase(text.slice(5).trim(),snap.projects.find(p=>p.id===project).space_id);
      return info('已绑定此 Space 的多维表格，将同步空间内所有项目。');
    }
    if(action?.op==='answer'||text.startsWith('回答 ')){
      if(!req)throw Error('请求已经处理或已失效');
      const response=action? action.response:answerText(req,text.slice(3));
      await send('tasks/'+task.id+'/requests/'+req.id+'/respond',{response});
      return;
    }
    if(action?.op==='stop'||action?.op==='resume'){
      if(!task)throw Error('任务不属于当前项目');
      return send('tasks/'+task.id+'/'+(action.op==='stop'?'interrupt':'resume'),{});
    }
    if(action?.op==='run'||text.startsWith('运行 ')){
      if(!topic)throw Error('请回复要运行的 Topic 卡');
      const prompt=action?topic.title:text.slice(3).trim();
      if(action)return send('topics/'+topic.id+'/run',{});
      const t=await send('tasks',{topic_id:topic.id,title:prompt.slice(0,100),prompt,...await attachments()});
      return send('tasks/'+t.id+'/run',{});
    }
    if(this.connection?.platform==='slack' && topic && !task && text && !action){
      const tasks=source.tasks.filter(t=>t.topic_id===topic.id);
      if(tasks.length===1)return send('tasks/'+tasks[0].id+'/reply',{prompt:text});
      if(tasks.length>1)return this.show(chat,'reply:'+id,card('继续哪个任务？',text,tasks.map(t=>button(t.title,{op:'replyTask',task:t.id}))),{...ref,reply:text},parent);
    }
    if(task){
      if(!text)throw Error('请输入追加内容');
      return send('tasks/'+task.id+'/reply',{prompt:text,...await attachments()});
    }
    if(!text) return info('请 @我发送目标，或回复 Topic 卡并输入「运行 具体任务」。');
    const draftId=qualified(chat,id);
    if(!this.state.get('draft:'+draftId)){
      const host=direct?.host||this.state.get('preferred:'+project)||'local';
      this.state.set('draft:'+draftId,{anchor:project,title:text,host,...(resources.length?{resources}:{})});
    }
    return this.editDraft(chat,project,draftId,undefined,direct);
  }
  async editDraft(chat,anchor,id,action,direct){
    const key='draft:'+id,draft=this.state.get(key);
    if(!draft||draft.anchor!==anchor)throw Error('此草稿所属项目已变更');
    const display=(content)=>this.show(chat,'draft:'+id,content,{draft:id,anchor,...(direct?{direct:true,host:direct.host}:{})});
    if(draft.done)return display(card(draft.title,draft.start?'已创建并开始':'已保存'));
    const devices=await this.routes.devices();
    const device=host=>devices.find(d=>d.host_id===host);
    if(action?.op==='devices' && !draft.intent)
      return display(card(draft.title,'选择执行设备',devices.map(d=>button(d.name,{op:'device',host:d.host_id}))));
    if(action?.op==='device' && !draft.intent){
      if(!device(action.host))throw Error('设备已解除配对');
      draft.host=action.host;
      this.state.set(key,draft);
    }
    const host=draft.host;
    let project=direct?.project_id||this.routes.project(anchor,host);
    if(!project && device(host)){
      const {projects}=await this.routes.request(host,'snapshot');
      if(action?.op==='project'&&action.host===host&&projects.some(p=>p.id===action.project)){
        this.routes.remember(anchor,host,action.project);
        project=action.project;
      }else{
        return display(card(draft.title,'选择 '+device(host).name+' 上的项目',[
          ...projects.map(p=>button([p.space_name,p.name].filter(Boolean).join(' / '),{op:'project',host,project:p.id})),
          button('换设备',{op:'devices'})]));
      }
    }
    if(action?.op==='mode'&&!draft.intent){
      draft.orchestrate=!!action.orchestrate;
      this.state.set(key,draft);
    }
    if(action?.op==='prefer' && !draft.intent && host===action.host && project && project===action.project){
      this.state.set('preferred:'+anchor,host);
    }
    if(!draft.intent && ['save','start'].includes(action?.op)){
      if(action.host!==host || action.project!==project || !device(host))throw Error('执行设备已变化，请使用最新卡片');
      draft.intent={host,project};
      draft.start=action.op==='start';
      this.state.set(key,draft);
    }
    if(draft.intent){
      const {host,project}=draft.intent;
      if(!draft.topic){
        const path=draft.start?'topics/start':'topics';
        const response=await this.routes.write(host,path,{project_id:project,title:draft.title,orchestrate:!!draft.orchestrate,...(draft.resources?.length?{attachments:await this.upload(host,draft.resources)}:{})},[chat,id,'create']);
        draft.topic=draft.start?response.topic.id:response.id;
      }else if(draft.start){
        // A draft saved by an older connector may already have a Topic.
        await this.routes.write(host,'topics/'+draft.topic+'/run',{},[chat,id,'start']);
      }
      draft.done=true;
      this.state.set(key,draft);
      return display(card(draft.title,draft.start?'已创建并开始':'已保存'));
    }
    return display(card(draft.title,'执行设备 · '+(device(host)?.name||'已解绑')+(draft.orchestrate?' · 指挥执行':' · 直接执行'),[
      ...(!device(host)?[]:[button('创建并开始',{op:'start',host,project}),button('仅保存',{op:'save',host,project})]),
      ...(direct?[]:[button('换设备',{op:'devices'})]),button(draft.orchestrate?'改为直接执行':'改为指挥执行',{op:'mode',orchestrate:!draft.orchestrate}),
      ...(direct||(this.state.get('preferred:'+anchor)||'local')===host?[]:[button('设为群默认设备',{op:'prefer',host,project})])]));
  }
  async sync({project_id:anchor,target:chat},snap,host='local',direct=false){
    const project_id=direct?anchor:this.routes.project(anchor,host);
    const key=id=>qualified(host,id);
    for(const topic of snap.topics.filter(t=>t.project_id===project_id)){
      const ref={topic:topic.id,anchor,host,...(direct?{direct:true}:{})};
      const root=await this.show(chat,'topic:'+key(topic.id),card(topic.title,'回复「@机器人 运行 具体任务」可自定义要求。',[button('运行任务',{op:'run'})]),ref);
      for(const task of snap.tasks.filter(t=>t.topic_id===topic.id)){
        const active=['running','needs_input','waiting_for_approval'].includes(task.status);
        const summary=this.state.get('summary:'+key(task.id))||'';
        const message=await this.show(chat,'task:'+key(task.id),card(task.title,task.status+'\n'+summary+'\n回复此卡并 @机器人 可继续此任务。',
          active?[button('中断',{op:'stop'})]:task.status==='interrupted'?[button('继续执行',{op:'resume'})]:[]),{...ref,task:task.id},root);
        const pendingKey='pending:'+chat+':'+key(task.id);
        const pending=snap.requests.filter(r=>r.task_id===task.id);
        for(const r of pending)await this.show(chat,'request:'+key(r.id),approval(r),{...ref,task:task.id,request:r.id},message);
        for(const old of this.state.get(pendingKey)||[]){
          if(!pending.some(r=>r.id===old))await this.show(chat,'request:'+key(old),card('请求已结束','已处理或已失效。'),{...ref,task:task.id,request:old});
        }
        this.state.set(pendingKey,pending.map(r=>r.id));
      }
    }
  }
}
