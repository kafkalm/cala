import type {WorkspaceApi} from '../../api/workspace';
import {boardTaskStatus,type Snapshot} from '../spaces/boardModel';
import type {DeviceInfo} from '../settings/DeviceIsland';
import {agentDescription,CardExtensions,TaskMetadata} from './CardExtensions';
import {defaultExtensions} from './cardExtensionModel';
import {duration} from '../../i18n/format';
export {duration};
import {uiText} from '../../i18n';
import {useTextSelectionGesture} from '../../ui/useTextSelectionGesture';
import React,{useState} from 'react';
import {SessionDirectory} from './SessionDirectory';
import {taskHeading} from './raceDraft';
import {RaceBadge} from './RaceRoster';
import {RaceRound} from './RaceRound';
import {nodeKey,orderSessions,raceAttention,sessionTree,type BoardRace,type SessionNode} from './raceBoard';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {Collapsible} from '@base-ui/react/collapsible';

import {ListChecks,ArrowRight,CheckCircle2,ChevronDown,ChevronRight,Circle,CircleDashed,Diamond,FilePen,FileText,FolderOpen,ListTodo,Plus,MessageCircleQuestion,Search,ShieldCheck,Terminal,TriangleAlert,UsersRound,Wrench} from 'lucide-react';
import type {SessionTask} from '../session/transcript';
import {formatTaskPreview,previewPlainText,type FormattedPreview,type TaskPreview} from './taskPreview';

export type ExecutionMetrics={
  timing?:{finished_at?:number|null;elapsed_ms?:number|null;running_ms?:number|null;waiting_ms?:number|null;waiting_since?:number|null};
  usage?:{input_tokens?:number|null;output_tokens?:number|null;cached_input_tokens?:number|null;total_tokens?:number|null};
};
export type ExecutionDevice={name:string;state?:string;stale?:boolean;device_type?:string;kind?:DeviceInfo['kind']|null};
export type ExecutionTask=SessionTask&ExecutionMetrics&{worktree?:string|null;raceChild?:boolean;preview?:TaskPreview|null};

function previewIcon(preview:FormattedPreview){
  if(preview.kind==='plan')return ListTodo;
  if(preview.kind!=='tool')return null;
  switch(preview.action){
    case 'run':return Terminal;
    case 'edit':return FilePen;
    case 'read':return FileText;
    case 'search':return Search;
    case 'list':return FolderOpen;
    default:return Wrench;
  }
}

function TaskPreviewLine({preview,compact,className}:{preview:FormattedPreview;compact?:boolean;className?:string}){
  const Icon=previewIcon(preview);
  const full=previewPlainText(preview);
  return <span
    className={className?`execution-task-preview ${className}`:'execution-task-preview'}
    data-kind={preview.kind}
    data-compact={compact||undefined}
    data-muted={preview.muted||undefined}
    title={full}
  >
    {Icon&&<Icon size={12} aria-hidden="true"/>}
    <span className="execution-preview-text">
      {preview.verb&&<span className="execution-preview-verb">{preview.verb} </span>}
      <span className={preview.mono?'execution-preview-code':undefined}>{preview.text}</span>
    </span>
  </span>;
}
function SessionList({nodes,branches,render}:{nodes:SessionNode[];branches:Map<string,SessionNode[]>;render:(node:SessionNode)=>React.ReactNode}){
  const [held,hold]=useState<string[]>();
  const sorted=orderSessions(nodes,branches);
  // Keep rows under the pointer or keyboard stable while the snapshot updates.
  let rows=sorted;
  if(held){
    const remaining=new Map(sorted.map(node=>[nodeKey(node),node]));
    rows=[];
    for(const key of held){
      const node=remaining.get(key);
      if(node)rows.push(node);
      remaining.delete(key);
    }
    rows.push(...remaining.values());
  }
  function edges(el:HTMLElement){
    el.toggleAttribute('data-more-above',el.scrollTop>2);
    el.toggleAttribute('data-more-below',el.scrollHeight-el.clientHeight-el.scrollTop>2);
  }
  const observe=React.useCallback((el:HTMLDivElement|null)=>{
    if(!el)return;
    const observer=new ResizeObserver(()=>edges(el));
    observer.observe(el);
    edges(el);
    return ()=>observer.disconnect();
  },[nodes.length]);
  function pin(){if(!held)hold(rows.map(nodeKey))}
  function release(el:HTMLElement){
    if(!el.scrollTop&&!el.matches(':hover,:focus-within'))hold(undefined);
  }
  return <div ref={observe} className="session-tree" data-scroll
    onMouseEnter={pin} onMouseLeave={e=>release(e.currentTarget)}
    onFocus={pin} onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget)&&!e.currentTarget.scrollTop)hold(undefined)}}
    onScroll={e=>{edges(e.currentTarget);if(e.currentTarget.scrollTop)pin();else release(e.currentTarget)}}>
    {rows.map(render)}
  </div>;
}

export function TopicExecutionCard({title,projectHeading,topic,order=defaultExtensions,zones,api,refresh,tasks,activeTask,onTask,onAdd,onAttention,snapshotAt,actions,blockAdd,rounds,expansion}:{expansion:Map<string,boolean>;rounds?:{ordinary:ExecutionTask[];current:BoardRace[];history:BoardRace[]};title:string;projectHeading?:React.ReactNode;topic:Snapshot['topics'][number];order?:string[];zones?:import('./cardExtensionModel').ZoneMap;api:WorkspaceApi;refresh:()=>Promise<void>;tasks:ExecutionTask[];activeTask:string;onTask:(task:ExecutionTask,trigger:HTMLElement)=>void;onAdd:()=>void;onAttention:(task:ExecutionTask,trigger:HTMLElement)=>void;snapshotAt?:number;actions:React.ReactNode;blockAdd?:boolean}){
  const titleSelection=useTextSelectionGesture();
  // Native details toggles before its queued toggle event. Only restore on
  // mount so a render between them cannot write back an older preference.
  const [initiallyOpen]=useState(()=>expansion.get(topic.id)??true);
  const visible=rounds?[...rounds.ordinary,...rounds.current.flatMap(r=>r.groups.flat())]:tasks;
  const progress=visible.length>1?visible.filter(task=>boardTaskStatus(task)==='completed').length+'/'+visible.length:null;
  const single=visible.length===1?visible[0]:undefined;
  const sharedTitle=!rounds&&!single?.orchestrate&&single?.title===title;
  const races=rounds?[...rounds.current,...rounds.history]:[];
  const {top,branches,large}=sessionTree(tasks,races);
  function renderNode(node:SessionNode,child=false,history=false):React.ReactNode{
    if('task' in node)return row(node.task,null,history,undefined,child);
    const {round}=node;
    return <RaceRound key={round.race.id+(round.race.decision?':done':'')} api={api} hostId={workspaceRef(topic.id).hostId}
      refresh={refresh} expansion={expansion} round={round} row={row} onTask={onTask} onAttention={onAttention}/>;
  }
  function row(task:ExecutionTask,action?:React.ReactNode,history=false,entry?:number,child=false):React.ReactNode{
    const name=taskHeading(task,entry,topic);
    const status=boardTaskStatus(task);
    const state=status==='completed'?'done':['needs_input','waiting_for_approval'].includes(status)?'attention':['failed','interrupted'].includes(task.status)?'issue':status==='running'?'working':'idle';
    const StateIcon=state==='done'?CheckCircle2:state==='working'?CircleDashed:state==='attention'||state==='issue'?Diamond:Circle;
    const waiting=task.attention?.since!=null&&snapshotAt!=null?Math.max(0,snapshotAt-task.attention.since):task.timing?.waiting_ms;
    const label={done:uiText('boardDone'),working:uiText('boardWorking'),attention:uiText('needsYou'),issue:uiText('interrupted'),idle:uiText('ready')}[state];
    const needsAction=state==='attention'||state==='issue';
    const ActionIcon=state==='issue'?TriangleAlert:task.status==='waiting_for_approval'?ShieldCheck:MessageCircleQuestion;
    const actionText=state==='issue'?(task.status==='failed'?uiText('viewFailure'):uiText('viewInterruption')):
      task.attention?.kind==='unknown'?uiText('pendingVerification'):task.attention?.title||(task.status==='waiting_for_approval'?uiText('reviewRequest'):uiText('answerQuestion'));
    const team=branches.get(workspaceRef(task.id).id);
    const agent=agentDescription(task);
    const titleText=entry==null?name:task.title;
    const inline=large&&needsAction&&!team&&entry==null&&!child;
    const preview=formatTaskPreview(task,state,needsAction?actionText:undefined);
    const showLinkPreview=Boolean(preview)&&(!needsAction||inline);
    const link=<button type="button" className="board-task-link execution-task-link" data-direct={sharedTitle||undefined} data-has-preview={showLinkPreview||undefined} data-board-task={task.id} title={titleText} aria-label={entry!=null?task.title+' · '+label:undefined} aria-current={activeTask===task.id||undefined} onClick={e=>onTask(task,e.currentTarget)}>
      <span className={sharedTitle?'execution-direct-head':'execution-task-title'}>
        {sharedTitle?<>
          <span className="execution-task-title">
            <StateIcon size={14} aria-hidden="true"/>
            <span className="sr-only">{title} · </span>
            <span className="execution-direct-status">{label}</span>
          </span>
          <ChevronRight size={14} aria-hidden="true"/>
        </>:<>
          {entry!=null?<RaceBadge index={entry} status={task.status}/>:team?<UsersRound size={15} aria-label={uiText('collaborate')+' · '+label}/>:<StateIcon size={14} aria-label={label}/>}
          <span className="execution-task-name">{name}</span>
          {!team&&!child&&entry==null&&!(large&&needsAction)&&order.includes('agent')&&<span className="session-agent" title={agent.title}>{agent.name}</span>}
        </>}
      </span>
      {showLinkPreview&&preview&&<TaskPreviewLine preview={preview} compact={!sharedTitle}/>}
    </button>;
    const attention=needsAction&&!inline&&<button type="button" className="execution-attention" data-board-task={sharedTitle?task.id:undefined} aria-label={sharedTitle?title+' · '+actionText:undefined} onClick={e=>onAttention(task,e.currentTarget)}>
      <span className="execution-attention-head">
        <ActionIcon size={15}/><span>{actionText}</span>{state==='attention'&&waiting!=null&&<span className="execution-wait" title={uiText('waitDuration')}>{duration(waiting)}</span>}<ArrowRight size={14}/>
      </span>
      {preview&&<TaskPreviewLine preview={preview} compact={state==='attention'} className="execution-attention-detail"/>}
    </button>;
    const metadata=entry!=null&&<span className="execution-task-meta"><TaskMetadata task={task} order={order}/></span>;
    if(!team||(entry!=null&&!team.length))return <div className="execution-task" key={task.id} data-state={state} data-child={child||undefined}>
      {(!sharedTitle||!needsAction)&&<div className="execution-task-head">{link}
        {inline&&<button className="session-request-link" title={actionText} aria-label={name+' · '+actionText} onClick={e=>onAttention(task,e.currentTarget)}>
          <span>{state==='issue'?label:task.attention?.kind==='unknown'?actionText:task.status==='waiting_for_approval'?uiText('pendingApproval'):uiText('pendingInput')}</span>
        </button>}{action}</div>}
      {attention}{metadata}
    </div>;
    const workers=team.flatMap(node=>'task' in node?[node.task]:node.round.race.decision?[]:node.round.groups.flat());
    const pending=history?undefined:raceAttention(workers);
    const completed=workers.filter(t=>t.status==='completed').length;
    return <Collapsible.Root className="execution-task session-team" key={task.id} data-state={state}
      defaultOpen={expansion.get(task.id)??false} onOpenChange={open=>{if(open)expansion.set(task.id,true);else expansion.delete(task.id)}}>
      <div className="execution-task-head">
        {link}
        <Collapsible.Trigger className="session-toggle" aria-label={uiText('teamTasks')+' · '+titleText}>
          {!!workers.length&&<span>{completed}/{workers.length}</span>}<ChevronRight size={15}/>
        </Collapsible.Trigger>
        {action}
      </div>
      {attention}{metadata}
      {pending&&<button className="execution-attention session-pending" onClick={e=>onAttention(pending,e.currentTarget)}>
        <span className="execution-attention-head"><Diamond size={14}/><span>{pending.attention?.title||pending.title}</span><ArrowRight size={14}/></span>
      </button>}
      <Collapsible.Panel className="session-branch">
        {entry==null&&<span className="execution-task-meta"><TaskMetadata task={task} order={order}/></span>}
        <div className="session-children">{orderSessions(team,branches).map(node=>renderNode(node,true,history))}</div>
      </Collapsible.Panel>
    </Collapsible.Root>;
  }
  return <article className="content-card topic-group execution-card" data-shared-title={sharedTitle||undefined} data-offline={topic.device?.state==='offline'||undefined}>
    <button className="execution-add" disabled={blockAdd} aria-label={uiText('addTask')} title={uiText('addTask')} onClick={onAdd}><Plus size={15}/></button>
    {actions}
    <details open={initiallyOpen} onToggle={event=>{
      if(event.currentTarget.open)expansion.delete(topic.id);
      else expansion.set(topic.id,false);
    }}>
      <summary className="execution-heading" onPointerDown={titleSelection.onPointerDown}
        onClick={event=>{if(titleSelection.didSelectText(event))event.preventDefault()}}>
        {progress&&<span className="card-task-progress" title={progress+' '+uiText('progressDone')}>
          <ListChecks size={14} aria-hidden="true"/>{progress}
        </span>}
        {projectHeading}
        <span className="execution-title"><ChevronDown size={14}/><strong title={title}>{title}</strong></span>
      </summary>
      <CardExtensions topic={topic} tasks={visible} order={order} zones={zones} api={api} refresh={refresh}>
        {large?<SessionList nodes={top} branches={branches} render={node=>renderNode(node)}/>:
          <div className="session-tree">{top.map(node=>renderNode(node))}</div>}
        {large&&<SessionDirectory {...{title,topic,tasks,races,onTask,onAttention}}/>}
      </CardExtensions>
    </details>
  </article>;
}
