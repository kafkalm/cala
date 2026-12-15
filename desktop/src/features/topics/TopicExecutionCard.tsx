import type {Snapshot} from '../spaces/boardModel';
import {CardExtensions,TaskMetadata} from './CardExtensions';
import {defaultExtensions} from './cardExtensionModel';
import {duration} from '../../i18n/format';
export {duration};
import {uiText} from '../../i18n';
import React from 'react';
import {taskHeading} from './raceDraft';
import {RaceBadge} from './RaceRoster';
import {RaceRound,RaceHistory} from './RaceRound';
import type {BoardRace} from './raceBoard';
import type {WorkspaceApi} from './AgentPicker';
import {ArrowRight,CheckCircle2,ChevronDown,ChevronRight,Circle,CircleDashed,Diamond,Plus,MessageCircleQuestion,ShieldCheck,TriangleAlert} from 'lucide-react';
import type {SessionTask} from '../session/transcript';

export type ExecutionMetrics={
  timing?:{finished_at?:number|null;elapsed_ms?:number|null;running_ms?:number|null;waiting_ms?:number|null;waiting_since?:number|null};
  usage?:{input_tokens?:number|null;output_tokens?:number|null;cached_input_tokens?:number|null;total_tokens?:number|null;complete?:boolean};
};
export type ExecutionDevice={name:string;state?:string;stale?:boolean;device_type?:string};
export type ExecutionTask=SessionTask&ExecutionMetrics&{worktree?:string|null;raceChild?:boolean;attention?:{title:string;kind?:string;request_id?:string;since?:number}|null};
export function TopicExecutionCard({title,projectHeading,topic,order=defaultExtensions,api,refresh,tasks,activeTask,onTask,onAdd,onAttention,snapshotAt,actions,onSources,workerRace,blockAdd,rounds}:{rounds?:{expansion:Map<string,boolean>;current:BoardRace[];history:BoardRace[];api:WorkspaceApi;hostId:string;refresh:()=>Promise<void>};title:string;projectHeading?:React.ReactNode;topic:Snapshot['topics'][number];order?:string[];api:WorkspaceApi;refresh:()=>Promise<void>;tasks:ExecutionTask[];activeTask:string;onTask:(task:ExecutionTask,trigger:HTMLElement)=>void;onAdd:()=>void;onAttention:(task:ExecutionTask,trigger:HTMLElement)=>void;snapshotAt?:number;actions?:React.ReactNode;onSources:()=>void;workerRace?:(t:ExecutionTask)=>React.ReactNode;blockAdd?:boolean}){
  const visible=rounds?[...tasks,...rounds.current.flatMap(r=>r.groups.flat())]:tasks;
  const single=visible.length===1?visible[0]:undefined;
  const sharedTitle=!rounds&&single?.title===title;
  function row(task:ExecutionTask,action?:React.ReactNode,history=false,entry?:number){
    const name=taskHeading(task,entry,topic);
    const state=task.status==='completed'?'done':['needs_input','waiting_for_approval'].includes(task.status)?'attention':['failed','interrupted'].includes(task.status)?'issue':task.status==='running'?'working':'idle';
    const StateIcon=state==='done'?CheckCircle2:state==='working'?CircleDashed:state==='attention'||state==='issue'?Diamond:Circle;
    const waiting=task.attention?.since!=null&&snapshotAt!=null?Math.max(0,snapshotAt-task.attention.since):task.timing?.waiting_ms;
    const label={done:uiText('boardDone'),working:uiText('boardWorking'),attention:uiText('needsYou'),issue:uiText('interrupted'),idle:uiText('ready')}[state];
    const needsAction=state==='attention'||state==='issue';
    const ActionIcon=state==='issue'?TriangleAlert:task.status==='waiting_for_approval'?ShieldCheck:MessageCircleQuestion;
    const actionText=state==='issue'?(task.status==='failed'?uiText('viewFailure'):uiText('viewInterruption')):
      task.attention?.title||(task.status==='waiting_for_approval'?uiText('reviewRequest'):uiText('answerQuestion'));
    const perTask=!single||history;
    return <div className="execution-task" key={task.id} data-state={state} data-child={task.raceChild||undefined}>
      {(!sharedTitle||!needsAction)&&<div className="execution-task-head">
        <button type="button" className="board-task-link execution-task-link" data-direct={sharedTitle||undefined} data-board-task={task.id} title={entry==null?name:task.title} aria-label={entry!=null?task.title+' · '+label:undefined} aria-current={activeTask===task.id||undefined} onClick={e=>onTask(task,e.currentTarget)}>
          <span className="execution-task-title">{entry==null
            ?<><StateIcon size={14} aria-label={sharedTitle?undefined:label}/>{sharedTitle?<><span className="sr-only">{title}</span>{label}</>:<span className="execution-task-name">{name}</span>}</>
            :<><RaceBadge index={entry} status={task.status}/><span className="execution-task-name">{name}{task.orchestrate&&' · '+uiText('commanderRole')}</span></>}
          </span>
          {sharedTitle&&<ChevronRight size={15}/>}
        </button>{action}
      </div>}
      {needsAction&&<button type="button" className="execution-attention" data-board-task={sharedTitle?task.id:undefined} aria-label={sharedTitle?title+' · '+actionText:undefined} onClick={e=>onAttention(task,e.currentTarget)}>
        <ActionIcon size={15}/><span>{actionText}</span>{state==='attention'&&waiting!=null&&<span className="execution-wait" title={uiText('waitDuration')}>{duration(waiting)}</span>}<ArrowRight size={14}/>
      </button>}
      {(perTask||task.orchestrate)&&<span className="execution-task-meta">
        {perTask&&<TaskMetadata task={task} order={order}/>}
        {!history&&task.orchestrate&&workerRace?.(task)}
      </span>}
    </div>;
  }
  return <article className="content-card topic-group execution-card" data-shared-title={sharedTitle||undefined} data-offline={topic.device?.state==='offline'||undefined}>
    <button className="execution-add" disabled={blockAdd} aria-label={uiText('addTask')} title={uiText('addTask')} onClick={onAdd}><Plus size={15}/></button>
    {actions}
    <details open>
      <summary className="execution-heading" onClick={event=>{
        const selection=window.getSelection();
        if(event.detail>0&&selection?.type==='Range'&&event.currentTarget.contains(selection.anchorNode))event.preventDefault();
      }}>
        {projectHeading}
        <span className="execution-title"><ChevronDown size={14}/><strong title={title}>{title}</strong></span>
      </summary>
      <CardExtensions topic={topic} tasks={visible} order={order} api={api} refresh={refresh} onSources={onSources}/>
      {rounds?.current.map(round=><RaceRound key={round.race.id} {...rounds} round={round} row={row} onTask={onTask} onAttention={onAttention}/>)}
      {rounds&&rounds.history.length>0&&<RaceHistory history={rounds.history} row={row}/>}
      <div className="execution-tasks">{tasks.map(task=>row(task))}</div>
    </details>
  </article>;
}
