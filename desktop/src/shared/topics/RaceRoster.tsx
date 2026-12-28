import {checkState} from './RaceChecks';
import React,{useId,useLayoutEffect,useRef,useState} from 'react';
import {ChevronRight,Trophy} from 'lucide-react';
import {uiText} from '../../i18n';
import {RollingCount} from '../../ui/RollingCount';
import {raceAgentDescription} from './CardExtensions';
import {boardTaskStatus} from '../spaces/boardModel';
import {TaskPreviewLine} from './TaskPreviewLine';
import {formatTaskPreview,previewState} from './taskPreview';
import {entryLabel} from './raceDraft';
import {complete,raceAttention,racePreview,raceStatus,rosterLayout,type BoardRace} from './raceBoard';
import type {ExecutionTask, OpenTask} from './TopicExecutionCard';


type Props={
  round:BoardRace;
  label:string;
  expansion:Map<string,boolean>;
  onTask:OpenTask;
  onAttention:OpenTask;
  continuation?:React.ReactNode;
  children:()=>React.ReactNode;
};

export function statusText(status:string){
  switch(status){
    case 'waiting_for_approval':return uiText('pendingApproval');
    case 'needs_input':return uiText('pendingInput');
    case 'interrupted':return uiText('interrupted');
    case 'failed':return uiText('taskFailed');
    case 'running':return uiText('boardWorking');
    case 'completed':return uiText('boardDone');
    default:return uiText('spaceQueued');
  }
}

function RaceMark({status}:{status:string}){
  const waiting=status==='needs_input'||status==='waiting_for_approval';
  const issue=status==='failed'||status==='interrupted';
  return <svg className="race-mark" data-status={status} width="14" height="14" viewBox="0 0 16 16"
    fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    {waiting?<rect x="2.8" y="2.8" width="10.4" height="10.4" rx="2" transform="rotate(45 8 8)"/>:<>
      <circle cx="8" cy="8" r="6.35" opacity=".28"/>
      <circle className="race-arc" cx="8" cy="8" r="6.35" pathLength="1"/>
      {issue?<path d="M8 4.8v3.6M8 11v.2"/>:<path className="race-check" d="M5 8l2 2 4-4" pathLength="1"/>}
    </>}
  </svg>;
}

// Both views use the same badge geometry so the actual session label can travel between them.
export function RaceBadge({index,status}:{index:number;status:string}){
  return <span className="race-badge" data-entry={index}>
    <RaceMark status={status}/><span className="race-entry-label">{entryLabel(index)}</span>
  </span>;
}

function RaceCount({count,total}:{count:number;total:number}){
  return <span className="race-count" aria-label={count+'/'+total+' '+uiText('progressDone')}>
    <RollingCount className="race-digits" value={count}/>/<span>{total}</span>
  </span>;
}

function measure(panel:HTMLElement,columns:number){
  const bounds=panel.getBoundingClientRect();
  const points=Array.from(panel.querySelectorAll<HTMLElement>(':scope > :not([inert]) .race-badge')).slice(0,columns).map(node=>{
    const box=node.getBoundingClientRect();
    return {node,x:box.left-bounds.left,y:box.top-bounds.top};
  });
  return {height:bounds.height,points};
}

function useRacePanel(id:string,count:number,expansion:Map<string,boolean>,decided:boolean){
  const [expanded,setExpanded]=useState(()=>expansion.get(id)??(!decided&&count<=3));
  const [moving,setMoving]=useState(false);
  const panel=useRef<HTMLDivElement>(null);
  const bar=useRef<HTMLButtonElement>(null);
  const before=useRef<ReturnType<typeof measure>|null>(null);
  const [width,setWidth]=useState(5*44);
  const layout=rosterLayout(count,width);
  useLayoutEffect(()=>{
    const element=bar.current!;
    const observer=new ResizeObserver(()=>setWidth(element.clientWidth));
    observer.observe(element);
    return ()=>observer.disconnect();
  },[]);
  function toggle(){
    bar.current?.focus({preventScroll:true});
    const animate=!window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    before.current=animate?measure(panel.current!,layout.columns):null;
    setMoving(animate);
    expansion.set(id,!expanded);
    setExpanded(!expanded);
  }
  useLayoutEffect(()=>{
    const from=before.current;
    if(!from)return;
    before.current=null;
    const el=panel.current!;
    const to=measure(el,layout.columns);
    const duration=expanded?410:285;
    const easing='cubic-bezier(.22, 1, .36, 1)';
    const animations=[el.animate([{height:from.height+'px'},{height:to.height+'px'}],{duration,easing})];
    for(const [i,point] of to.points.entries()){
      const origin=from.points[i];
      if(!origin)continue;
      const dx=origin.x-point.x,dy=origin.y-point.y;
      // The bottom badge must move first on collapse to stay ahead of the shrinking clip.
      const delay=expanded?i*17:(to.points.length-i-1)*9;
      animations.push(point.node.animate([
        {transform:'translate('+dx+'px,'+dy+'px)'},{transform:'none'}
      ],{duration:duration-delay,delay,easing,fill:'backwards'}));
    }
    animations[0].onfinish=()=>setMoving(false);
    // Retarget from the live, interpolated positions on a rapid second click.
    return ()=>animations.forEach(animation=>animation.cancel());
  },[expanded]);
  return {expanded,moving,bar,panel,toggle,...layout};
}

function RacePreview({task,index,root,onTask}:{task:ExecutionTask;index:number;root:ExecutionTask;onTask:OpenTask}){
  const status=boardTaskStatus(task);
  const state=previewState(status);
  const preview=formatTaskPreview(task,state,task.attention?.title);
  const agent=raceAgentDescription(task);
  const name=[task!==root&&task.title,agent.name,agent.modelEffort].filter(Boolean).join(' · ');
  return <button type="button" className="race-preview" data-state={state} data-board-task={task.id}
    aria-label={[entryLabel(index),name,statusText(status),preview?.text].filter(Boolean).join(' · ')}
    onClick={e=>onTask(task,e.currentTarget,e)}>
    <span className="execution-task-title">
      <RaceBadge index={index} status={status}/>
      <span className="execution-task-name" title={agent.full}>{name}</span>
      <ChevronRight size={14} className="session-open" aria-hidden="true"/>
    </span>
    {preview?<TaskPreviewLine preview={preview}/>:<span className="execution-task-preview">{statusText(status)}</span>}
  </button>;
}

export function RaceRoster({round:{race,groups,parent},label,expansion,onTask,onAttention,continuation,children}:Props){
  const total=groups.length;
  const {expanded,moving,bar,panel,toggle,columns,visible,more}=useRacePanel(race.id+(race.decision?':done':''),total,expansion,!!race.decision);
  const panelId=useId();
  const [hover,setHover]=useState<number>();
  const [focus,setFocus]=useState<number>();
  const latest=!race.decision&&(!expanded||moving)?racePreview(groups,hover??focus):undefined;
  const highlight=latest?.index;
  const attention=groups.map(raceAttention);
  const alert=race.decision?undefined:raceAttention(attention.filter(t=>t!=null));
  const alertStatus=alert&&boardTaskStatus(alert);
  const {acceptance}=race;
  const passed=acceptance?race.roots.filter(root=>checkState(acceptance,root)==='passed').length:0;
  const showGrid=total>3&&!race.decision;
  const result=race.decision==='original'?uiText('noSelection'):race.decision?uiText('selected')+entryLabel(race.roots.indexOf(race.decision)):null;
  return <div className="race-round" data-decided={!!race.decision||undefined} data-expanded={expanded}>
    {parent&&<button type="button" className="fork-origin" onClick={e=>onTask(parent,e.currentTarget,e)}>{uiText('forkFrom')} · {parent.title}<ChevronRight size={14}/></button>}
    <button type="button" className="race-bar" ref={bar} aria-expanded={expanded} aria-controls={panelId}
      onClick={()=>{setHover(undefined);setFocus(undefined);toggle()}}>
      <Trophy size={14}/><strong>{label}</strong>
      {result?<span className="race-result">{result}</span>:!expanded&&!showGrid?
        <span className="race-letters">{groups.map((_,i)=><span key={i}>{entryLabel(i)}</span>)}</span>:
        <RaceCount count={groups.filter(complete).length} total={total}/>}
      <ChevronRight size={15}/>
    </button>
    {acceptance&&groups[0]?.[0]&&<button type="button" className="check-summary" onClick={e=>onTask(groups[0][0],e.currentTarget,e,true)}>
      {uiText('acceptance')} · {uiText('criteriaPassed')} {passed}/{total}<ChevronRight size={14}/></button>}
    <div className="race-panel" ref={panel} id={panelId} data-moving={moving||undefined}>
      {(!expanded||moving)&&<div inert={expanded}>
        {showGrid&&<div className="race-grid" style={{'--columns':columns} as React.CSSProperties}
          onPointerLeave={()=>setHover(undefined)}
          onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))setFocus(undefined)}}>
          {highlight!=null&&highlight<visible&&<span className="race-highlight" style={{transform:'translate('+highlight%columns*100+'%,'+Math.floor(highlight/columns)*100+'%)'}}/>}
          {groups.slice(0,visible).map((group,i)=>{
            const root=group[0],status=raceStatus(group,attention[i]);
            const name=root&&raceAgentDescription(root).full;
            const role=race.kind==='worker'?uiText('workerRole'):race.kind==='team'?uiText('commanderRole'):uiText('agentLabel');
            return <button key={race.roots[i]} className="race-cell" type="button" disabled={!root}
              aria-label={[entryLabel(i),role,name,statusText(status)].filter(Boolean).join(' · ')}
              data-first={i%columns===0||undefined} data-later={i>=columns||undefined}
              data-board-task={root?.id} data-status={status}
              onPointerEnter={e=>{if(e.pointerType==='mouse')setHover(i)}}
              onFocus={e=>{if(e.currentTarget.matches(':focus-visible')){setHover(undefined);setFocus(i)}}}
              onClick={e=>onTask(root,e.currentTarget,e)}>
              <RaceBadge index={i} status={status}/>
            </button>;
          })}
          {more>0&&<button type="button" className="race-cell race-more" data-later aria-label={more===1?uiText('showOneRaceEntry'):uiText('showRaceEntries',{value:more})}
            onPointerEnter={()=>setHover(undefined)} onFocus={()=>setFocus(undefined)}
            onClick={toggle}>+{more}</button>}
        </div>}
        {continuation}
        {latest&&<RacePreview {...latest} root={groups[latest.index][0]} onTask={onTask}/>}
        {alert&&alertStatus&&<button type="button" className="race-alert" data-status={alertStatus}
          onClick={e=>onAttention(alert,e.currentTarget,e)}>
          <RaceMark status={alertStatus}/>{entryLabel(attention.indexOf(alert))}
          <span>{alert.attention?.title||(alertStatus==='failed'||alertStatus==='interrupted'?alert.preview?.text:null)||statusText(alertStatus)}</span><ChevronRight size={14}/>
        </button>}
      </div>}
      {(expanded||moving)&&<div inert={!expanded}>{children()}</div>}
    </div>
  </div>;
}
