import {replyChange, sessionDrag} from '../session/replyReview';
import type {TopicMenuAnchor} from './TopicActions';
import type {WorkspaceApi} from '../../api/workspace';
import {GitActions,type GitSelection} from './GitActions';
import {isUnread,boardTaskStatus,gitSessions,latestSession,type Snapshot} from '../spaces/boardModel';
import type {DeviceInfo} from '../settings/DeviceIsland';
import {AgentIcon} from './AgentPicker';
import {raceAgentDescription,CardExtensions,TaskMetadata} from './CardExtensions';
import {defaultExtensions} from './cardExtensionModel';
import {duration} from '../../i18n/format';
export {duration};
import {uiText} from '../../i18n';
import {useTextSelectionGesture} from '../../ui/useTextSelectionGesture';
import React,{useState} from 'react';
import {SessionDirectory} from './SessionDirectory';
import {taskHeading} from './raceDraft';
import {RaceBadge} from './RaceRoster';
import {RaceRound,type RowOptions} from './RaceRound';
import {nodeKey,orderSessions,raceAttention,sessionDeletion,sessionTree,type BoardRace,type SessionNode} from './raceBoard';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {Collapsible} from '@base-ui/react/collapsible';

import {MoreHorizontal,ListChecks,ListTree,ArrowRight,CheckCircle2,ChevronDown,ChevronRight,Circle,CircleDashed,Diamond,Plus,MessageCircleQuestion,ShieldCheck,TriangleAlert,UsersRound} from 'lucide-react';
import type {SessionTask} from '../session/transcript';
import {TaskPreviewLine} from './TaskPreviewLine';
import {formatTaskPreview,previewState,type TaskPreview} from './taskPreview';

export type ExecutionMetrics={
  timing?:{started_at?:number|null;last_response_at?:number|null;finished_at?:number|null;elapsed_ms?:number|null;running_ms?:number|null;waiting_ms?:number|null;waiting_since?:number|null};
  usage?:{input_tokens?:number|null;output_tokens?:number|null;cached_input_tokens?:number|null;total_tokens?:number|null};
};
export type ExecutionDevice={name:string;state?:string;stale?:boolean;device_type?:string;kind?:DeviceInfo['kind']|null};
export type OpenTask = (task: ExecutionTask, trigger: HTMLElement, event?: React.MouseEvent, checks?: boolean) => void;
export type ExecutionTask=SessionTask&ExecutionMetrics&{worktree?:string|null;raceChild?:boolean;preview?:TaskPreview|null};

function SessionList({nodes,branches,render,large}:{large:boolean;nodes:SessionNode[];branches:Map<string,SessionNode[]>;render:(node:SessionNode)=>React.ReactNode}){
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
    if(!el||!large)return;
    const measure=()=>{
      if(!el.clientHeight)return;
      edges(el);
    }
    const observer=new ResizeObserver(measure);
    observer.observe(el);
    // A preview can grow while the container stays at its height limit.
    for(const child of el.children)observer.observe(child);
    measure();
    return ()=>observer.disconnect();
  },[nodes.length,large]);
  function pin(){if(!held)hold(rows.map(nodeKey))}
  function release(el:HTMLElement){
    if(!el.scrollTop&&!el.matches(':hover,:focus-within'))hold(undefined);
  }
  return <div ref={observe} className="session-tree" data-scroll={large||undefined}
    onMouseEnter={pin} onMouseLeave={e=>release(e.currentTarget)}
    onFocus={pin} onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget)&&!e.currentTarget.scrollTop)hold(undefined)}}
    onScroll={e=>{edges(e.currentTarget);if(e.currentTarget.scrollTop)pin();else release(e.currentTarget)}}>
    {rows.map(render)}
  </div>;
}

export function TopicExecutionCard({title,projectHeading,schedules,topic,order=defaultExtensions,zones,api,refresh,tasks,activeTask,onTask,onAdd,onAttention,onOpenFullscreen,snapshotAt,actions,rounds,expansion}:{expansion:Map<string,boolean>;rounds?:{ordinary:ExecutionTask[];current:BoardRace[];history:BoardRace[]};title:string;projectHeading?:React.ReactNode;schedules?:React.ReactNode;topic:Snapshot['topics'][number];order?:string[];zones?:import('./cardExtensionModel').ZoneMap;api:WorkspaceApi;refresh:()=>Promise<void>;tasks:ExecutionTask[];activeTask:string;onTask:OpenTask;onAdd:(source?:ExecutionTask)=>void;onAttention:OpenTask;onOpenFullscreen?:(trigger:HTMLElement)=>void;snapshotAt?:number;actions:(anchor:TopicMenuAnchor|undefined,close:()=>void,canReview:boolean)=>React.ReactNode}){
  const [anchor,setAnchor]=useState<TopicMenuAnchor>();
  function openTopicMenu(event:React.MouseEvent<HTMLElement>){
    const {currentTarget:card,target,clientX,clientY}=event;
    if(event.defaultPrevented||!card.closest('.desktop-app')||!(target instanceof Element)||!card.contains(target))return;
    const selection=window.getSelection();
    if(selection?.type==='Range'&&selection.containsNode(target,true))return;
    if(target.closest('input,textarea,[contenteditable=true],a')||card.querySelector('.topic-more[aria-disabled=true]'))return;
    event.preventDefault();
    setAnchor({contextElement:card,getBoundingClientRect:()=>new DOMRect(clientX,clientY,0,0)});
  }
  const titleSelection=useTextSelectionGesture();
  const titleToggle=React.useRef<{timer:number;open:boolean}>(null);
  function clickHeading(event:React.MouseEvent<HTMLElement>){
    const selecting=titleSelection.didSelectText(event);
    if(selecting)event.preventDefault();
    if(!onOpenFullscreen||!event.detail||!(event.target instanceof Element&&event.target.matches('.execution-title > strong')))return;
    event.preventDefault();
    const heading=event.currentTarget;
    const details=heading.closest('details')!;
    // Only defer clicks on the title text. The chevron and keyboard stay immediate.
    if(event.detail===2&&titleToggle.current){
      clearTimeout(titleToggle.current.timer);
      // The OS double-click interval can be longer than the single-click delay.
      details.open=titleToggle.current.open;
      window.getSelection()?.removeAllRanges();
      onOpenFullscreen(heading);
    }else if(!selecting){
      const open=details.open;
      titleToggle.current={open,timer:window.setTimeout(()=>{details.open=!open},280)};
    }
  }
  const [selection,select]=useState<GitSelection>();
  const selected=selection&&tasks.find(task=>task.id===selection.id);
  const canFork=selected?.status==='completed'&&selected.race_state!=='inactive'&&topic.device?.state!=='offline';
  const shared=gitSessions(tasks);
  const checkout=topic.git&&topic.git.state!=='checking'&&topic.git.state!=='unknown'?shared:[];
  const finishedSessions=checkout.filter(task=>task.status==='completed');
  const finishedIds=new Set(finishedSessions.map(task=>task.id));
  const receiver=latestSession(finishedSessions);
  const onGit=receiver?(anchor:HTMLButtonElement)=>select({anchor,id:receiver.id,whole:true}):undefined;
  // Native details toggles before its queued toggle event. Only restore on
  // mount so a render between them cannot write back an older preference.
  const [initiallyOpen]=useState(()=>expansion.get(topic.id)??true);
  const visible=rounds?[...rounds.ordinary,...rounds.current.flatMap(r=>r.groups.flat())]:tasks;
  const hasUnread=visible.some(isUnread);
  const progress=visible.length>1&&!(rounds?.current.length===1&&!rounds.ordinary.length)?visible.filter(task=>boardTaskStatus(task)==='completed').length+'/'+visible.length:null;
  const single=visible.length===1?visible[0]:undefined;
  const sharedTitle=!rounds&&!single?.orchestrate&&single?.title===title;
  const races=rounds?[...rounds.current,...rounds.history]:[];
  const {top,branches,large}=sessionTree(tasks,races);
  function renderNode(node:SessionNode,child=false,history=false):React.ReactNode{
    if('task' in node)return row(node.task,{history,child});
    const {round}=node;
    return <RaceRound key={round.race.id+(round.race.decision?':done':'')} api={api} hostId={workspaceRef(topic.id).hostId}
      refresh={refresh} expansion={expansion} round={round} row={row} onTask={onTask} onAttention={onAttention}/>;
  }
  function row(task:ExecutionTask,{action,history=false,entry,child,adopted}:RowOptions):React.ReactNode{
    const agent=raceAgentDescription(task);
    const status=boardTaskStatus(task);
    const unread=isUnread(task);
    const state=previewState(status);
    const StateIcon=state==='done'?CheckCircle2:state==='working'?CircleDashed:state==='attention'||state==='issue'?Diamond:Circle;
    const waiting=task.attention?.since!=null&&snapshotAt!=null?Math.max(0,snapshotAt-task.attention.since):task.timing?.waiting_ms;
    const label={done:uiText('boardDone'),working:uiText('boardWorking'),attention:uiText('needsYou'),issue:uiText('interrupted'),idle:uiText('ready')}[state];
    const needsAction=state==='attention'||state==='issue';
    const ActionIcon=state==='issue'?TriangleAlert:task.status==='waiting_for_approval'?ShieldCheck:MessageCircleQuestion;
    const actionText=state==='issue'?(task.status==='failed'?uiText('viewFailure'):uiText('viewInterruption')):
      task.attention?.manual?uiText('replyLater'):task.attention?.kind==='unknown'?uiText('pendingVerification'):task.attention?.title||(task.status==='waiting_for_approval'?uiText('reviewRequest'):uiText('answerQuestion'));
    const team=branches.get(workspaceRef(task.id).id);
    const identity=[agent.name,agent.modelEffort].filter(Boolean).join(' · ');
    const name=adopted?label:entry!=null&&!task.fork_from?identity:taskHeading(task,entry,topic);
    const titleText=entry==null?name:task.title+' · '+agent.full;
    const preview=formatTaskPreview(task,state,needsAction?actionText:undefined);
    const canMenu=!history&&task.race_state!=='inactive';
    function openGit(anchor:HTMLElement){select({anchor,id:task.id,whole:false})}
    function contextMenu(e:React.MouseEvent<HTMLElement>){
      if(e.defaultPrevented)return;
      e.preventDefault();
      openGit((e.target as Element).closest('button')||e.currentTarget);
    }
    const more=canMenu&&<button type="button" className="session-git-more" aria-haspopup="menu"
      aria-label={uiText('sessionActions')+' · '+titleText} onClick={e=>openGit(e.currentTarget)}>
      <MoreHorizontal size={16}/>
    </button>;
    const change=canMenu&&topic.device?.state!=='offline'&&replyChange(task);
    const drag=change?{
      draggable:true,
      onDragStart:(event:React.DragEvent)=>{
        event.dataTransfer.effectAllowed='move';
        event.dataTransfer.setData(sessionDrag(!!change.dismissed),task.id);
        const card=event.currentTarget.closest('.execution-card')!;
        const {left,top}=card.getBoundingClientRect();
        event.currentTarget.setAttribute('data-dragging','');
        event.dataTransfer.setDragImage(card,event.clientX-left,event.clientY-top);
      },
      onDragEnd:(event:React.DragEvent)=>event.currentTarget.removeAttribute('data-dragging'),
    }:undefined;
    const showAgent=entry==null?order.includes('agent'):adopted||task.fork_from;
    const modelLabel=agent.model&&agent.model!=='default'?agent.model:agent.name;
    const agentLabel=showAgent&&<span className="session-agent" title={agent.full}>
      <AgentIcon agent={agent.agent} size={14}/>
      {agent.model&&agent.model!=='default'&&<span className="sr-only">{agent.name} · </span>}
      <span className="session-agent-model">{modelLabel}</span>
      {agent.effortName&&<span className="session-agent-effort">{agent.effortName}</span>}
    </span>;
    const metadata=!sharedTitle&&tasks.length>1&&<span className="execution-task-meta"><TaskMetadata task={task} order={order}/></span>;
    const link=<button {...drag} type="button" className="board-task-link execution-task-link" data-direct={sharedTitle||undefined} data-has-preview={!!preview||undefined} data-board-task={task.id} title={titleText} aria-label={entry!=null?titleText+' · '+label:undefined} aria-current={activeTask===task.id||undefined}
      onKeyDown={e=>{if(e.key==='ContextMenu'||(e.shiftKey&&e.key==='F10')){e.preventDefault();openGit(e.currentTarget)}}}
      onClick={e=>(needsAction?onAttention:onTask)(task,e.currentTarget,e)}>
      {sharedTitle?<span className="execution-direct-head">
        <span className="execution-task-title">
          <StateIcon size={14} aria-hidden="true"/>
          <span className="sr-only">{title} · </span>
          <span className="execution-direct-status">{label}</span>
        </span>
        {agentLabel}
        {!canMenu&&<ChevronRight size={14} aria-hidden="true"/>}
      </span>:<span className="execution-task-title">
        {entry!=null&&!adopted?<RaceBadge index={entry} status={status}/>:needsAction?<ActionIcon size={14} aria-label={label}/>:team?<UsersRound size={15} aria-label={uiText('collaborate')+' · '+label}/>:<StateIcon size={14} aria-label={label}/>}
        <span className="execution-task-name">{name}</span>
        {visible.length>1&&unread&&<span className="activity-dot" role="img" aria-label={uiText('unread')}/>}
        {agentLabel}
        {!canMenu&&!action&&<ChevronRight className="session-open" size={14} aria-hidden="true"/>}
      </span>}
      {needsAction&&<span className="execution-request">
        <span>{state==='issue'&&preview?preview.text:actionText}</span>
        {state==='attention'&&waiting!=null&&<span className="execution-wait">{duration(waiting)}</span>}
        <ArrowRight size={13}/>
      </span>}
      {preview&&(!needsAction||state==='attention')&&<TaskPreviewLine preview={preview} compact={needsAction}/>}
      {metadata}
    </button>;
    const attention=sharedTitle&&needsAction&&<button type="button" {...drag} className="execution-attention" data-board-task={task.id} aria-label={title+' · '+actionText} onClick={e=>onAttention(task,e.currentTarget,e)}>
      <span className="execution-attention-head">
        <ActionIcon size={15}/><span>{actionText}</span>{state==='attention'&&waiting!=null&&<span className="execution-wait" title={uiText('waitDuration')}>{duration(waiting)}</span>}<ArrowRight size={14}/>
      </span>
      {preview&&<TaskPreviewLine preview={preview} compact={state==='attention'} className="execution-attention-detail"/>}
    </button>;
    if(!team||!team.length)return <div className="execution-task" onContextMenu={contextMenu} key={task.id} data-state={state} data-unread={unread||undefined} data-child={child||undefined} data-entry={entry!=null&&!adopted||undefined}>
      {!attention&&<div className="execution-task-head">{link}{more}{action}</div>}
      {attention}
    </div>;
    const workers=team.flatMap(node=>'task' in node?[node.task]:node.round.race.decision?[]:node.round.groups.flat());
    const pending=history?undefined:raceAttention(workers);
    const completed=workers.filter(t=>t.status==='completed').length;
    const teamState=pending?(boardTaskStatus(pending)==='failed'||boardTaskStatus(pending)==='interrupted'?'issue':'attention'):
      workers.some(t=>['running','queued'].includes(boardTaskStatus(t)))?'working':
      workers.length>0&&completed===workers.length?'done':'idle';
    return <Collapsible.Root onContextMenu={contextMenu} className="execution-task session-team" data-entry={entry!=null&&!adopted||undefined} key={task.id} data-state={state} data-unread={unread||undefined}
      defaultOpen={expansion.get(task.id)??false} onOpenChange={open=>{if(open)expansion.set(task.id,true);else expansion.delete(task.id)}}>
      <div className="execution-task-head">{link}{more}{action}</div>
      <Collapsible.Trigger className="session-toggle" data-team-state={teamState} aria-label={uiText('subSessions')+' · '+titleText}>
        <ListTree size={13} className="session-toggle-icon" aria-hidden="true"/>
        <span className="session-toggle-label">{uiText('subSessions')}</span>
        {!!workers.length&&<span className="session-toggle-count">{completed}/{workers.length}</span>}
        <ChevronDown size={15} className="session-toggle-chevron" aria-hidden="true"/>
      </Collapsible.Trigger>
      {pending&&<button type="button" className="execution-attention session-pending" onClick={e=>onAttention(pending,e.currentTarget,e)}>
        <span className="execution-attention-head"><Diamond size={14}/><span>{pending.attention?.title||pending.title}</span><ArrowRight size={14}/></span>
      </button>}
      <Collapsible.Panel className="session-branch">
        <div className="session-children">{orderSessions(team,branches).map(node=>renderNode(node,true,history))}</div>
      </Collapsible.Panel>
    </Collapsible.Root>;
  }
  return <article onContextMenu={openTopicMenu} className="content-card topic-group execution-card" data-unread={hasUnread||undefined} data-shared-title={sharedTitle||undefined} data-offline={topic.device?.state==='offline'||undefined}>
    <button className="execution-add" aria-label={uiText('addTask')} title={uiText('addTask')} onClick={()=>onAdd()}><Plus size={15}/></button>
    {actions(anchor,()=>setAnchor(undefined),shared.length>0)}
    <details open={initiallyOpen} onToggle={event=>{
      if(event.currentTarget.open)expansion.delete(topic.id);
      else expansion.set(topic.id,false);
    }}>
      <summary className="execution-heading" onPointerDown={titleSelection.onPointerDown}
        onClick={clickHeading}>
        {projectHeading}
        <span className="execution-topic-name">
          <span className="execution-title">
            <ChevronDown size={14}/><strong title={title}>{title}</strong>
            {hasUnread&&<span className="execution-unread-beacon" role="img" aria-label={uiText('unread')}/>}
          </span>
          {schedules}
          {progress&&<span className="card-task-progress" title={progress+' '+uiText('progressDone')}>
            <ListChecks size={14} aria-hidden="true"/>{progress}
          </span>}
        </span>
      </summary>
      <CardExtensions onGit={onGit} topic={topic} tasks={visible} order={order} zones={zones} api={api} refresh={refresh}>
        <SessionList nodes={top} branches={branches} large={large} render={node=>renderNode(node)}/>
        {large&&<SessionDirectory {...{title,topic,tasks,races,onTask,onAttention}}/>}
      </CardExtensions>
    </details>
    {selection&&selected&&<GitActions key={selected.id} deleteScope={!selection.whole&&topic.device?.state!=='offline'&&sessionDeletion(selected,tasks,races)}
      onFork={canFork?()=>{select(undefined);onAdd(selected)}:undefined} session={selected} selection={selection} name={taskHeading(selected,undefined,topic)} git={finishedIds.has(selected.id)?topic.git:undefined} api={api} refresh={refresh}
      enabled={finishedIds.has(selected.id)&&topic.device?.state!=='offline'}
      running={checkout.filter(t=>t.status==='running').length} close={()=>select(undefined)}/>}
  </article>;
}
