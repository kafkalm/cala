import {boardTaskStatus} from '../spaces/boardModel';
import {useId,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {useVirtualizer,defaultRangeExtractor} from '@tanstack/react-virtual';
import {ChevronRight,Circle,CircleDashed,CheckCircle2,Diamond,List,Search,X} from 'lucide-react';
import {currentLocale,uiText} from '../../i18n';
import {Modal} from '../../ui/Modal';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {useSelectionMotion} from '../../ui/useSelectionMotion';
import {agentDescription} from './CardExtensions';
import {entryLabel,taskHeading} from './raceDraft';
import {raceLabel} from './RaceFields';
import {statusText} from './RaceRoster';
import {sessionOrder,compareSessionOrder,sessionState,type BoardRace} from './raceBoard';
import type {ExecutionTask, OpenTask} from './TopicExecutionCard';


type Props={title:string;topic:{title:string;entry_task_id?:string|null};tasks:ExecutionTask[];races:BoardRace[];onTask:OpenTask;onAttention:OpenTask};

export function SessionDirectory(props:Props){
  const [open,setOpen]=useState(false);
  const trigger=useRef<HTMLButtonElement>(null);
  return <>
    <button ref={trigger} className="session-directory-trigger" aria-haspopup="dialog" onClick={()=>setOpen(true)}>
      <List size={15}/>{uiText('allSessions')} <span>{props.tasks.length}</span><ChevronRight size={15}/>
    </button>
    {open&&<Modal className="session-directory" finalFocus={trigger} aria-label={props.title} onClose={()=>setOpen(false)}>
      <SessionResults {...props} close={()=>setOpen(false)} select={(task,event)=>{
        const openSession=sessionState(task)==='attention'?props.onAttention:props.onTask;
        setOpen(false);
        openSession(task,trigger.current!,event);
      }}/>
    </Modal>}
  </>;
}

export function directoryRows(topic:Props['topic'],tasks:ExecutionTask[],races:BoardRace[]){
  const parents=new Map(tasks.map(t=>[workspaceRef(t.id).id,t.title]));
  const contestants=new Map<string,{path:string;index?:number}>();
  for(const {race,groups} of races){
    groups.forEach((group,i)=>{
      const path=raceLabel(race.kind)+' / '+entryLabel(i);
      group.forEach((t,n)=>contestants.set(t.id,{path,index:n===0?i:undefined}));
    });
  }
  return tasks.map(task=>{
    const race=contestants.get(task.id);
    const parent=task.parent_task_id?parents.get(task.parent_task_id):!task.orchestrate&&task.orchestration_id?parents.get(task.orchestration_id):undefined;
    const agent=agentDescription(task);
    const context=[race?.path,parent||(!race&&task.orchestrate?uiText('collaborate'):''),agent.modelEffort].filter(Boolean).join(' · ');
    const name=taskHeading(task,race?.index,topic);
    const text=[name,context,agent.title,task.title].join(' ').toLocaleLowerCase();
    return {task,name,context,agent,text,state:sessionState(task),...sessionOrder(task)};
  }).sort(compareSessionOrder);
}

function SessionResults({title,topic,tasks,races,close,select}:Pick<Props,'title'|'topic'|'tasks'|'races'>&{close:()=>void;select:(task:ExecutionTask,event?:React.MouseEvent)=>void}){
  const [query,setQuery]=useState(''),[filter,setFilter]=useState('all'),[selected,setSelected]=useState('');
  const input=useRef<HTMLInputElement>(null),list=useRef<HTMLDivElement>(null),id=useId();
  const tabs=useSelectionMotion<HTMLDivElement>(filter,'[aria-pressed=true]');
  const locale=currentLocale();
  const rows=useMemo(()=>directoryRows(topic,tasks,races),[topic,tasks,races,locale]);
  const term=query.trim().toLocaleLowerCase();
  const matches=term?rows.filter(row=>row.text.includes(term)):rows;
  const results=filter==='all'?matches:matches.filter(row=>row.state===filter);
  const active=Math.max(0,results.findIndex(row=>row.task.id===selected));
  const virtual=useVirtualizer({
    count:results.length,getScrollElement:()=>list.current,estimateSize:()=>54,overscan:5,
    getItemKey:i=>results[i].task.id,
    rangeExtractor:range=>{
      const indices=defaultRangeExtractor(range);
      if(active<indices[0])indices.unshift(active);
      if(active>indices[indices.length-1])indices.push(active);
      return indices;
    }
  });
  useLayoutEffect(()=>{list.current?.scrollTo({top:0})},[query,filter]);
  function move(index:number){
    if(!results.length)return;
    const next=(index+results.length)%results.length;
    setSelected(results[next].task.id);
    virtual.scrollToIndex(next,{align:'auto'});
  }
  return <>
    <header><h2 title={title}>{title}</h2><button onClick={close} aria-label={uiText('dismissProject')}><X size={17}/></button></header>
    <label className="directory-search"><Search size={16}/>
      <input ref={input} aria-label={uiText('searchSessions')} placeholder={uiText('searchSessions')} value={query}
        role="combobox" aria-expanded="true" aria-controls={id} aria-autocomplete="list"
        aria-activedescendant={results.length?id+'-'+active:undefined}
        onChange={e=>{setQuery(e.target.value);setSelected('')}}
        onKeyDown={e=>{
          if(e.nativeEvent.isComposing)return;
          if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();move(active+(e.key==='ArrowDown'?1:-1))}
          if(e.key==='Enter'&&results[active]){e.preventDefault();select(results[active].task)}
        }}/>
      {query&&<button aria-label={uiText('clearSearch')} onClick={()=>{setQuery('');setSelected('');input.current?.focus()}}><X size={14}/></button>}
    </label>
    <div className="directory-tabs" ref={tabs}>
      {([['all','all'],['attention','sessionsAttention'],['working','sessionsWorking']] as const).map(([key,label])=>
        <button key={key} aria-pressed={filter===key} onClick={()=>{
          setFilter(key);setSelected('');
          if(matchMedia('(pointer:fine)').matches)input.current?.focus();
        }}>{uiText(label)} <span>{key==='all'?matches.length:matches.filter(row=>row.state===key).length}</span></button>)}
    </div>
    <div className="directory-results" ref={list} role="listbox" id={id} aria-label={uiText('allSessions')}>
      <div style={{height:virtual.getTotalSize(),position:'relative'}}>
        {virtual.getVirtualItems().map(({index,start})=>{
          const {task,name,agent,context,state}=results[index];
          const status=boardTaskStatus(task);
          const label=task.attention?.kind==='unknown'&&!task.attention.dismissed?uiText('pendingVerification'):statusText(status);
          const Icon=state==='attention'?Diamond:status==='completed'?CheckCircle2:status==='running'?CircleDashed:Circle;
          return <button key={task.id} id={id+'-'+index} role="option" aria-selected={index===active}
            data-state={state} data-status={status} style={{transform:'translateY('+start+'px)'}}
            title={[name,context,agent.title,label].filter(Boolean).join(' · ')}
            tabIndex={-1} onClick={e=>select(task,e)}>
            <Icon size={15}/><span><strong>{name}</strong>{context&&<small>{context}</small>}</span>
            <span>{state==='attention'?label:agent.name}</span>
          </button>;
        })}
      </div>
    </div>
    {!results.length&&<p role="status">{uiText('noResults')}</p>}
  </>;
}
