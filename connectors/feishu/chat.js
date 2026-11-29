import {randomUUID} from 'node:crypto';
import {card,button,approval,answerText} from './cards.js';
const bindings='/v1/connectors/feishu/bindings';
export class Chat {
  constructor(cala,feishu,state){Object.assign(this,{cala,feishu,state})}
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
  welcome(chat){
    return this.show(chat,'welcome',card('连接 Cala 项目','项目所有者可点击绑定，也可以在 Cala 通过群 ID 绑定：'+chat,[button('绑定 Project',{op:'choose'})]));
  }
  async input(chat,text,parent,id,action){
    const snap=await this.cala('/v1/snapshot');
    const {bindings:all}=await this.cala(bindings);
    const project=all.find(b=>b.kind==='chat'&&b.target===chat)?.project_id;
    const ref=this.state.get('message:'+parent)||{};
    if(ref.chat && ref.chat!==chat)throw Error('此卡属于其他项目群');
    const info=(message,buttons=[])=>this.show(chat,'result:'+id,card('Cala',message,buttons));
    const bind=async p=>{
      if(!snap.projects.some(x=>x.id===p))throw Error('项目不存在');
      if(project && project!==p)throw Error('请先在 Cala 解除原绑定');
      if(all.some(b=>b.kind==='chat'&&b.project_id===p&&b.target!==chat))throw Error('此项目已有群，请先在 Cala 解除绑定');
      await this.cala(bindings,{kind:'chat',project_id:p,target:chat});
      return info('项目已绑定。@我发送目标，即可新建 Topic。同步整个 Space 的所有项目：@我 接入表格 <专用 Base 链接>');
    };
    if(action?.op==='bind')return bind(action.project);
    if(action?.op==='choose'||text==='绑定'){
      return info('选择此群的 Cala 项目',snap.projects.map(p=>button([p.space_name,p.name].filter(Boolean).join(' / '),{op:'bind',project:p.id})));
    }
    if(!project)return this.welcome(chat);
    const topics=snap.topics.filter(t=>t.project_id===project);
    const task=snap.tasks.find(t=>t.id===ref.task&&topics.some(o=>o.id===t.topic_id));
    const topic=topics.find(t=>t.id===ref.topic);
    const req=snap.requests.find(r=>r.id===ref.request&&r.task_id===task?.id);
    if(action && !['run','stop','answer'].includes(action.op))throw Error('未知操作');
    if(text.startsWith('接入表格 ')){
      const url=new URL(text.slice(5).trim());
      const token=url.pathname.match(/^\/base\/([a-zA-Z0-9]+)\/?$/)?.[1];
      if(!token||!url.hostname.endsWith('.feishu.cn'))throw Error('请使用独立 Base 的飞书链接');
      await this.cala(bindings,{kind:'base',space_id:snap.projects.find(p=>p.id===project).space_id,target:token});
      return info('已绑定此 Space 的多维表格，将同步空间内所有项目。');
    }
    if(action?.op==='answer'||text.startsWith('回答 ')){
      if(!req)throw Error('请求已经处理或已失效');
      const response=action? action.response:answerText(req,text.slice(3));
      await this.cala('/v1/tasks/'+task.id+'/requests/'+req.id+'/respond',{response});
      return;
    }
    if(action?.op==='stop'){
      if(!task)throw Error('任务不属于当前项目');
      return this.cala('/v1/tasks/'+task.id+'/stop',{});
    }
    if(action?.op==='run'||text.startsWith('运行 ')){
      if(!topic)throw Error('请回复要运行的 Topic 卡');
      const prompt=action?topic.title:text.slice(3).trim();
      const t=await this.cala('/v1/tasks',{topic_id:topic.id,title:prompt.slice(0,100),prompt});
      return this.cala('/v1/tasks/'+t.id+'/run',{});
    }
    if(task){
      if(!text)throw Error('请输入追加内容');
      return this.cala('/v1/tasks/'+task.id+'/reply',{prompt:text});
    }
    if(!text) return info('请 @我发送目标，或回复 Topic 卡并输入「运行 具体任务」。');
    return this.cala('/v1/topics',{project_id:project,title:text});
  }
  async sync({project_id,target:chat},snap){
    for(const topic of snap.topics.filter(t=>t.project_id===project_id)){
      const ref={topic:topic.id};
      const root=await this.show(chat,'topic:'+topic.id,card(topic.title,'回复「@机器人 运行 具体任务」可自定义要求。',[button('运行任务',{op:'run'})]),ref);
      for(const task of snap.tasks.filter(t=>t.topic_id===topic.id)){
        const active=['running','needs_input','waiting_for_approval'].includes(task.status);
        const summary=this.state.get('summary:'+task.id)||'';
        const message=await this.show(chat,'task:'+task.id,card(task.title,task.status+'\n'+summary+'\n回复此卡并 @机器人 可继续此任务。',
          active?[button('停止',{op:'stop'})]:[]),{...ref,task:task.id},root);
        const key='pending:'+chat+':'+task.id;
        const pending=snap.requests.filter(r=>r.task_id===task.id);
        for(const r of pending)await this.show(chat,'request:'+r.id,approval(r),{...ref,task:task.id,request:r.id},message);
        for(const old of this.state.get(key)||[]){
          if(!pending.some(r=>r.id===old))await this.show(chat,'request:'+old,card('请求已结束','已处理或已失效。'),{...ref,task:task.id,request:old});
        }
        this.state.set(key,pending.map(r=>r.id));
      }
    }
  }
}
