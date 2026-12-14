import type {TopicGit} from '../spaces/boardModel';
import {GitStatus} from '../monitor/MergeQueue';
import {compactNumber,duration} from '../../i18n/format';
export {duration};
import {currentLocale,uiText} from '../../i18n';
import React from 'react';
import {RaceBadge} from './RaceRoster';
import {RaceRound,RaceHistory} from './RaceRound';
import type {BoardRace} from './raceBoard';
import type {WorkspaceApi} from './AgentPicker';
import {Brain,ArrowRight,CheckCircle2,ChevronDown,ChevronRight,Circle,CircleDashed,Clock3,Diamond,Laptop,Monitor,Layers,Plus,MessageCircleQuestion,ShieldCheck,TriangleAlert} from 'lucide-react';
import {AgentIcon,agentNames,effortLabel} from './AgentPicker';
import type {SessionTask} from '../session/transcript';

export type ExecutionMetrics={
  timing?:{finished_at?:number|null;elapsed_ms?:number|null;running_ms?:number|null;waiting_ms?:number|null;waiting_since?:number|null};
  usage?:{input_tokens?:number|null;output_tokens?:number|null;cached_input_tokens?:number|null;total_tokens?:number|null;complete?:boolean};
};
export type ExecutionDevice={name:string;state?:string;stale?:boolean;device_type?:string};
export type ExecutionTask=SessionTask&ExecutionMetrics&{worktree?:string|null;raceChild?:boolean;attention?:{title:string;kind?:string;request_id?:string;since?:number}|null};
export function tokens(n?:number|null){return n==null?'—':compactNumber(n);}
function Metrics({value}:{value:ExecutionMetrics;}){
  const timing=value.timing,usage=value.usage;
  if(timing?.elapsed_ms==null&&usage?.total_tokens==null)return null;
  const usageTitle=[uiText('tokenUsage'),...(usage?.complete===false?[uiText('partialUsage')]:[]),...(usage?.input_tokens!=null?[`${uiText('inputTokens')} · ${usage.input_tokens.toLocaleString(currentLocale())}`]:[]),...(usage?.output_tokens!=null?[`${uiText('outputTokens')} · ${usage.output_tokens.toLocaleString(currentLocale())}`]:[]),...(usage?.cached_input_tokens!=null?[`${uiText('cached')} · ${usage.cached_input_tokens.toLocaleString(currentLocale())}`]:[])].join('\n');
  return <span className="execution-metrics">
    {timing?.elapsed_ms!=null&&<span title={`${uiText('runningTime')} · ${duration(timing.running_ms)}\n${uiText('waiting')} · ${duration(timing.waiting_ms)}`}>
      <Clock3 size={12}/>{duration(timing.elapsed_ms)}
    </span>}
    {usage?.total_tokens!=null&&<span title={usageTitle}>
      <Layers size={12}/>{tokens(usage.total_tokens)}{usage.complete===false?'*':''}
    </span>}
  </span>;
}
export function TopicExecutionCard({title,project,projectHeading,device,tasks,metrics={},activeTask,onTask,onAdd,onAttention,snapshotAt,actions,sources,workerRace,blockAdd,rounds}:{rounds?:{expansion:Map<string,boolean>;current:BoardRace[];history:BoardRace[];api:WorkspaceApi;hostId:string;refresh:()=>Promise<void>};title:string;project?:string;projectHeading?:React.ReactNode;device:ExecutionDevice;tasks:ExecutionTask[];metrics?:ExecutionMetrics & {git?:TopicGit};activeTask:string;onTask:(task:ExecutionTask,trigger:HTMLElement)=>void;onAdd:()=>void;onAttention:(task:ExecutionTask,trigger:HTMLElement)=>void;snapshotAt?:number;actions?:React.ReactNode;sources?:React.ReactNode;workerRace?:(t:ExecutionTask)=>React.ReactNode;blockAdd?:boolean}){
  const DeviceIcon=device.device_type==='laptop'?Laptop:Monitor;
  const visible=rounds?[...tasks,...rounds.current.flatMap(r=>r.groups.flat())]:tasks;
  const done=visible.filter(t=>t.status==='completed').length;
  const repeatCount=rounds?.current.length===1&&rounds.current[0].groups.length===visible.length&&!tasks.length;
  const progress=visible.length>0&&<span className="execution-progress">{done}<span> / {visible.length} {uiText('progressDone')}</span></span>;
  const single=visible.length===1?visible[0]:undefined;
  const sharedTitle=!rounds&&single?.title===title;
  const sameTotals=single&&single.timing?.elapsed_ms===metrics.timing?.elapsed_ms&&
    single.usage?.total_tokens===metrics.usage?.total_tokens&&single.usage?.complete===metrics.usage?.complete;
  function row(task:ExecutionTask,action?:React.ReactNode,history=false,entry?:number){
    const state=task.status==='completed'?'done':['needs_input','waiting_for_approval'].includes(task.status)?'attention':['failed','interrupted'].includes(task.status)?'issue':task.status==='running'?'working':'idle';
    const StateIcon=state==='done'?CheckCircle2:state==='working'?CircleDashed:state==='attention'||state==='issue'?Diamond:Circle;
    const effective=task.session.effective_config||task.session,agent=effective.agent,model=effective.model,effort=effective.reasoning_effort;
    const effortName=effort?effortLabel(effort):'—';
    const waiting=task.attention?.since!=null&&snapshotAt!=null?Math.max(0,snapshotAt-task.attention.since):task.timing?.waiting_ms;
    const label={done:uiText('boardDone'),working:uiText('boardWorking'),attention:uiText('needsYou'),issue:uiText('interrupted'),idle:uiText('ready')}[state];
    const needsAction=state==='attention'||state==='issue';
    const ActionIcon=state==='issue'?TriangleAlert:task.status==='waiting_for_approval'?ShieldCheck:MessageCircleQuestion;
    const actionText=state==='issue'?(task.status==='failed'?uiText('viewFailure'):uiText('viewInterruption')):
      task.attention?.title||(task.status==='waiting_for_approval'?uiText('reviewRequest'):uiText('answerQuestion'));
    const agentInfo=<span className="execution-agent" title={[agentNames[agent]||agent,model,effort&&effortName].filter(Boolean).join(' · ')}>
      <AgentIcon agent={agent} size={14}/><span>{agentNames[agent]||agent}</span>
      {model&&<span className="execution-model" title={model}>{model}</span>}
      {effort&&<span className="execution-effort" title={uiText('reasoningEffort')}><Brain size={12}/>{effortName}</span>}
    </span>;
    const inlineMeta=sharedTitle&&!needsAction&&!task.orchestrate;
    return <div className="execution-task" key={task.id} data-state={state} data-child={task.raceChild||undefined}>
      {(!sharedTitle||!needsAction)&&<div className="execution-task-head">
        <button type="button" className="board-task-link execution-task-link" data-direct={sharedTitle||undefined} data-board-task={task.id} aria-label={entry!=null?task.title+' · '+label:undefined} aria-current={activeTask===task.id||undefined} onClick={e=>onTask(task,e.currentTarget)}>
          <span className="execution-task-title">{entry==null
            ?<><StateIcon size={14} aria-label={sharedTitle?undefined:label}/>{sharedTitle?<><span className="sr-only">{title}</span>{label}</>:<span>{task.title}</span>}</>
            :<><RaceBadge index={entry} status={task.status}/>{task.orchestrate&&<span>· {uiText('commanderRole')}</span>}</>}
          </span>
          {inlineMeta&&<>{agentInfo}<Metrics value={task}/></>}
          {sharedTitle&&<ChevronRight size={15}/>}
        </button>{action}
      </div>}
      {needsAction&&<button type="button" className="execution-attention" data-board-task={sharedTitle?task.id:undefined} aria-label={sharedTitle?title+' · '+actionText:undefined} onClick={e=>onAttention(task,e.currentTarget)}>
        <ActionIcon size={15}/><span>{actionText}</span>{state==='attention'&&waiting!=null&&<span className="execution-wait" title={uiText('waitDuration')}>{duration(waiting)}</span>}<ArrowRight size={14}/>
      </button>}
      {!inlineMeta&&<span className="execution-task-meta">
        {agentInfo}
        {!history&&task.orchestrate&&workerRace?.(task)}
        <Metrics value={task}/>
      </span>}
    </div>;
  }
  return <article className="content-card topic-group execution-card" data-shared-title={sharedTitle||undefined} data-offline={device.state==='offline'||undefined}>
    <button className="execution-add" disabled={blockAdd} aria-label={uiText('addTask')} title={uiText('addTask')} onClick={onAdd}><Plus size={15}/></button>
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
      {rounds?.current.map(round=><RaceRound key={round.race.id} {...rounds} round={round} row={row} onTask={onTask} onAttention={onAttention}/>)}
      {rounds&&rounds.history.length>0&&<RaceHistory history={rounds.history} row={row}/>}
      <div className="execution-tasks">{tasks.map(task=>row(task))}</div>
    </details>
    <footer className="execution-total" data-repeat={repeatCount||undefined}>
      <GitStatus git={metrics.git}/>
      <span className="execution-context">
        {project?<span title={project}>{project}</span>:progress}
        <span title={device.name}><DeviceIcon size={13}/><span>{device.name}</span><i data-state={device.state}/>{(device.stale||device.state&&device.state!=='online')&&<em>{device.state==='unauthorized'?uiText('pairAgain'):device.state==='connecting'?uiText('connectingLabel'):device.state==='offline'?uiText('offlineLabel'):uiText('cached')}</em>}</span></span>
      {visible.length>0&&<div className="execution-summary" data-single={project?Boolean(single):sameTotals||undefined}>
        {project&&progress}
        <Metrics value={metrics}/>
      </div>}
    </footer>
  </article>;
}
