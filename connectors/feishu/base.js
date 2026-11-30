import {randomUUID} from 'node:crypto';
import {qualified,Routes} from '../shared/routes.js';
import {phase} from './cards.js';

const title={field_name:'标题',type:1};
const text=name=>({field_name:name,type:1});
const stages=['待我处理','进行中','待跟进','已完成','待开始'];
export class Base {
  constructor(feishu,cala,state,installation='feishu'){Object.assign(this,{feishu,cala,state});this.routes=new Routes(cala,state,installation)}
  async pages(path){
    const rows=[];let cursor;
    do{
      const r=await this.feishu(path+'?page_size=100'+(cursor?'&page_token='+encodeURIComponent(cursor):''));
      rows.push(...(r.items||[]));cursor=r.has_more&&r.page_token;
    }while(cursor);
    return rows;
  }
  async schema(token){
    const key='schema:'+token;
    if(this.state.get(key))return this.state.get(key);
    const root='/bitable/v1/apps/'+token+'/tables';
    const tables=await this.pages(root);
    const table=async(name,fields)=>{
      const existing=tables.find(t=>t.name===name);
      if(existing){
        const actual=await this.pages(root+'/'+existing.table_id+'/fields');
        if(fields.some(f=>!actual.some(a=>a.field_name===f.field_name&&a.type===f.type)))
          throw Error(name+' 字段不匹配，请使用专用空白 Base');
        return existing.table_id;
      }
      return (await this.feishu(root,{table:{name,fields}})).table_id;
    };
    const topics=await table('Cala Topics',[title,text('Cala ID'),{field_name:'阶段',type:3,property:{options:stages.map(name=>({name}))}}]);
    const tasks=await table('Cala Tasks',[title,text('Cala ID'),text('状态'),{field_name:'Topic',type:18,property:{table_id:topics}}]);
    const views=root+'/'+topics+'/views';
    if(!(await this.pages(views)).some(v=>v.view_name==='项目看板'))
      await this.feishu(views,{view_name:'项目看板',view_type:'kanban'});
    await this.feishu('/drive/v1/files/'+token+'/subscribe?file_type=bitable',{},'POST');
    this.state.set(key,{topics,tasks});
    return {topics,tasks};
  }
  async upsert(token,table,id,fields){
    const key=['record',token,table,id].join(':');
    const last=this.state.get(key);
    if(last?.record && JSON.stringify(last.fields)===JSON.stringify(fields))return last.record;
    const path='/bitable/v1/apps/'+token+'/tables/'+table+'/records';
    const nonce=last?.nonce||randomUUID();
    this.state.set(key,{...last,nonce});
    const result=last?.record?await this.feishu(path+'/'+last.record,{fields},'PUT'):
      await this.feishu(path+'?client_token='+nonce,{fields});
    const record=result.record.record_id;
    this.state.set(key,{record,fields,nonce});
    this.state.set('topicref:'+token+':'+table+':'+record,id);
    return record;
  }
  async sync(binding,snapshot,host='local',mapping){
    const {target,project_id}=binding, schema=await this.schema(target);
    const projects=new Map((snapshot.projects||[]).filter(p=>p.space_id===binding.space_id).map(p=>[p.id,p.name]));
    if(binding.space_id && !this.state.get('project-field:'+target)){
      const fields='/bitable/v1/apps/'+target+'/tables/'+schema.topics+'/fields';
      if(!(await this.pages(fields)).some(f=>f.field_name==='Project'))await this.feishu(fields,text('Project'));
      this.state.set('project-field:'+target,true);
    }
    for(const topic of snapshot.topics.filter(t=>mapping?t.project_id===mapping.project:binding.space_id?projects.has(t.project_id):t.project_id===project_id)){
      const id=qualified(host,topic.id);
      this.state.set('project:'+target+':'+id,topic.project_id);
      if(mapping)this.state.set('source:'+target+':'+id,{host,project:topic.project_id,topic:topic.id,anchor:mapping.anchor});
      const tasks=snapshot.tasks.filter(t=>t.topic_id===topic.id);
      const fields={'标题':topic.title,'Cala ID':id,'阶段':phase(tasks)};
      if(binding.space_id)fields.Project=mapping?.name||projects.get(topic.project_id);
      const record=await this.upsert(target,schema.topics,id,fields);
      for(const task of tasks)await this.upsert(target,schema.tasks,qualified(host,task.id),{'标题':task.title,'Cala ID':qualified(host,task.id),'状态':task.status,'Topic':[record]});
    }
  }
  async edited(binding,event){
    const token=binding.target, schema=await this.schema(token);
    if(event.table_id!==schema.topics)return;
    for(const action of event.action_list||[]){
      if(!['record_added','record_edited'].includes(action.action))continue;
      const record=action.record_id;
      const path='/bitable/v1/apps/'+token+'/tables/'+schema.topics+'/records/'+record;
      const {record:{fields}}=await this.feishu(path);
      const name=typeof fields['标题']==='string'?fields['标题']:fields['标题']?.map(x=>x.text).join('');
      if(!name?.trim())continue;
      const ref='topicref:'+token+':'+schema.topics+':'+record;
      let id=this.state.get(ref);
      if(!id){
        if(fields['Cala ID'])continue;
        id=(await this.cala('/v1/topics',{project_id:binding.project_id,title:name})).id;
        this.state.set(ref,id);
      }else{
        const key=['record',token,schema.topics,id].join(':');
        const old=this.state.get(key);
        const source=this.state.get('source:'+token+':'+id);
        if(source && this.routes.project(source.anchor,source.host)!==source.project)throw Error('项目映射已变更');
        if(source && old?.fields?.['标题'] && old.fields['标题']!==name){
          await this.routes.write(source.host,'topics/'+source.topic,{project_id:source.project,previous:old.fields['标题'],title:name},[token,record,event.event_id||event.revision||event.action_list,old.fields['标题'],name],'PATCH');
        }else if(!source && old?.fields?.['标题'] && old.fields['标题']!==name)
          await this.cala('/v1/topics/'+id,{project_id:this.state.get('project:'+token+':'+id)||binding.project_id,previous:old.fields['标题'],title:name},'PATCH');
      }
      this.state.set(['record',token,schema.topics,id].join(':'),{record});
    }
  }
}
