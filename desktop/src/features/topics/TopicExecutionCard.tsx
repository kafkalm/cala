import type {TopicGit} from '../spaces/boardModel';
import {GitStatus} from '../monitor/MergeQueue';
import React from 'react';
import {Brain,ArrowRight,CheckCircle2,ChevronDown,Circle,CircleDashed,Clock3,Diamond,Laptop,Monitor,Layers,Plus,MessageCircleQuestion,ShieldCheck,TriangleAlert} from 'lucide-react';
import {AgentIcon,agentNames,effortLabel} from './AgentPicker';
import type {SessionTask} from '../session/transcript';

export type ExecutionMetrics={
  timing?:{finished_at?:number|null;elapsed_ms?:number|null;running_ms?:number|null;waiting_ms?:number|null;waiting_since?:number|null};
  usage?:{input_tokens?:number|null;output_tokens?:number|null;cached_input_tokens?:number|null;total_tokens?:number|null;complete?:boolean};
};
export type ExecutionDevice={name:string;state?:string;stale?:boolean;device_type?:string};
export type ExecutionTask=SessionTask&ExecutionMetrics&{attention?:{title:string;kind?:string;request_id?:string;since?:number}|null};
export function duration(ms?:number|null){
  if(ms==null)return '—';
  const seconds=Math.floor(ms/1000),minutes=Math.floor(seconds/60),hours=Math.floor(minutes/60);
  return hours?`${hours}h ${minutes%60}m`:minutes?`${minutes}m ${seconds%60}s`:`${seconds}s`;
}
const compactNumber=new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:1});
export function tokens(n?:number|null){return n==null?'—':compactNumber.format(n).toLowerCase();}
function Metrics({value,zh}:{value:ExecutionMetrics;zh:boolean}){
  const timing=value.timing,usage=value.usage;
  if(timing?.elapsed_ms==null&&usage?.total_tokens==null)return null;
  const usageTitle=[zh?'Token 用量':'Token usage',...(usage?.complete===false?[zh?'部分统计':'Partial usage']:[]),...(usage?.input_tokens!=null?[`Input · ${usage.input_tokens.toLocaleString()}`]:[]),...(usage?.output_tokens!=null?[`Output · ${usage.output_tokens.toLocaleString()}`]:[]),...(usage?.cached_input_tokens!=null?[`Cached · ${usage.cached_input_tokens.toLocaleString()}`]:[])].join('\n');
  return <span className="execution-metrics">
    {timing?.elapsed_ms!=null&&<span title={`${zh?'运行':'Running'} · ${duration(timing.running_ms)}\n${zh?'等待':'Waiting'} · ${duration(timing.waiting_ms)}`}>
      <Clock3 size={12}/>{duration(timing.elapsed_ms)}
    </span>}
    {usage?.total_tokens!=null&&<span title={usageTitle}>
      <Layers size={12}/>{tokens(usage.total_tokens)}{usage.complete===false?'*':''}
    </span>}
  </span>;
}
export function TopicExecutionCard({title,project,projectHeading,device,tasks,metrics={},activeTask,zh,onTask,onAdd,onAttention,snapshotAt,actions,sources}:{title:string;project?:string;projectHeading?:React.ReactNode;device:ExecutionDevice;tasks:ExecutionTask[];metrics?:ExecutionMetrics & {git?:TopicGit};activeTask:string;zh:boolean;onTask:(task:ExecutionTask,trigger:HTMLElement)=>void;onAdd:()=>void;onAttention:(task:ExecutionTask,trigger:HTMLElement)=>void;snapshotAt?:number;actions?:React.ReactNode;sources?:React.ReactNode}){
  const DeviceIcon=device.device_type==='laptop'?Laptop:Monitor;
  const done=tasks.filter(t=>t.status==='completed').length;
  const progress=tasks.length>0&&<span className="execution-progress">{done}<span> / {tasks.length} {zh?'已完成':'tasks'}</span></span>;
  const single=tasks.length===1?tasks[0]:undefined;
  const sameTotals=single&&single.timing?.elapsed_ms===metrics.timing?.elapsed_ms&&
    single.usage?.total_tokens===metrics.usage?.total_tokens&&single.usage?.complete===metrics.usage?.complete;
  return <article className="content-card topic-group execution-card" data-offline={device.state==='offline'||undefined}>
    <button className="execution-add" aria-label={zh?'添加 Task':'Add Task'} title={zh?'添加 Task':'Add Task'} onClick={onAdd}><Plus size={15}/></button>
    {actions}
    <details open>
      <summary className="execution-heading" onClick={event=>{
        const selection=window.getSelection();
        if(event.detail>0&&selection?.type==='Range'&&event.currentTarget.contains(selection.anchorNode))event.preventDefault();
      }}>
        {projectHeading}
        <span className="execution-title"><ChevronDown size={14}/><strong>{title}</strong></span>
      </summary>
      {sources}
      <div className="execution-tasks">{tasks.map(task=>{
        const state=task.status==='completed'?'done':['needs_input','waiting_for_approval'].includes(task.status)?'attention':['failed','interrupted'].includes(task.status)?'issue':task.status==='running'?'working':'idle';
        const StateIcon=state==='done'?CheckCircle2:state==='working'?CircleDashed:state==='attention'||state==='issue'?Diamond:Circle;
        const effective=task.session.effective_config||task.session,agent=effective.agent,model=effective.model,effort=effective.reasoning_effort;
        const effortName=effort?effortLabel(effort,zh):'—';
        const waiting=task.attention?.since!=null&&snapshotAt!=null?Math.max(0,snapshotAt-task.attention.since):task.timing?.waiting_ms;
        const label=zh?{done:'已完成',working:'工作中',attention:'需要你',issue:'执行中断',idle:'待运行'}[state]:{done:'Done',working:'Working',attention:'Needs you',issue:'Interrupted',idle:'Ready'}[state];
        const needsAction=state==='attention'||state==='issue';
        const ActionIcon=state==='issue'?TriangleAlert:task.status==='waiting_for_approval'?ShieldCheck:MessageCircleQuestion;
        const sharedTitle=projectHeading&&single&&needsAction&&task.title===title;
        const actionText=state==='issue'?(task.status==='failed'?(zh?'查看失败':'View failure'):(zh?'查看中断':'View interruption')):
          task.attention?.title||(task.status==='waiting_for_approval'?(zh?'查看确认事项':'Review request'):(zh?'回答问题':'Answer question'));
        return <div className="execution-task" key={task.id} data-state={state}>
          {!sharedTitle&&<button type="button" className="board-task-link execution-task-link" data-board-task={task.id} aria-current={activeTask===task.id||undefined} onClick={e=>onTask(task,e.currentTarget)}>
            <span className="execution-task-title"><StateIcon size={14} aria-label={label}/><span>{task.title}</span></span>
          </button>}
          {needsAction&&<button type="button" className="execution-attention" data-board-task={sharedTitle?task.id:undefined} onClick={e=>onAttention(task,e.currentTarget)}>
            <ActionIcon size={15}/><span>{actionText}</span>{state==='attention'&&waiting!=null&&<span className="execution-wait" title={zh?'等待时长':'Waiting'}>{duration(waiting)}</span>}<ArrowRight size={14}/>
          </button>}
          <span className="execution-task-meta">
            <span className="execution-agent" title={[agentNames[agent]||agent,model,effort&&effortName].filter(Boolean).join(' · ')}>
              <AgentIcon agent={agent} size={14}/><span>{agentNames[agent]||agent}</span>
              {model&&<span className="execution-model" title={model}>{model}</span>}
              {effort&&<span className="execution-effort" title={zh?'推理强度':'Reasoning effort'}><Brain size={12}/>{effortName}</span>}
            </span>
            <Metrics value={task} zh={zh}/>
          </span>
        </div>;
      })}</div>
    </details>
    <footer className="execution-total">
      <GitStatus git={metrics.git} zh={zh}/>
      <span className="execution-context">
        {project?<span title={project}>{project}</span>:progress}
        <span title={device.name}><DeviceIcon size={13}/><span>{device.name}</span><i data-state={device.state}/>{(device.stale||device.state&&device.state!=='online')&&<em>{device.state==='unauthorized'?(zh?'需重新配对':'Pair again'):device.state==='connecting'?(zh?'连接中':'Connecting'):device.state==='offline'?(zh?'离线':'Offline'):(zh?'缓存':'Cached')}</em>}</span></span>
      {tasks.length>0&&<div className="execution-summary" data-single={project?Boolean(single):sameTotals||undefined}>
        {project&&progress}
        <Metrics value={metrics} zh={zh}/>
      </div>}
    </footer>
  </article>;
}
