import React,{useState} from 'react';
import {LoaderCircle} from 'lucide-react';
import {RaceRoster} from './RaceRoster';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText} from '../../i18n';
import type {WorkspaceApi} from './AgentPicker';
import {raceLabel} from './RaceFields';
import {entryLabel} from './raceDraft';
import {active,complete,type BoardRace} from './raceBoard';
import type {ExecutionTask} from './TopicExecutionCard';

type Actions={api:WorkspaceApi;hostId:string;refresh:()=>Promise<void>};
type Props=Actions&{round:BoardRace};
type Row=(task:ExecutionTask,action?:React.ReactNode,history?:boolean,entry?:number)=>React.ReactNode;

function useRaceActions({round:{race,groups,pending},api,hostId,refresh}:Props){
 const [busy,setBusy]=useState(''),[confirm,setConfirm]=useState(''),[error,setError]=useState<{id:string;text:string}>();
 async function act(id:string,stop?:ExecutionTask[],confirmed=false){
  if(busy)return;
  setBusy(id);setError(undefined);setConfirm('');
  try{
   if(stop){
    for(const t of stop.filter(active))await api('stop',{hostId,id:workspaceRef(t.id).id});
   }else{
    const result=await api<{changed?:boolean}>('adoptRace',{hostId,id:race.id,task_id:id,confirm:confirmed});
    if(result.changed){setConfirm(id);return}
   }
   await refresh();
  }catch(e){setError({id,text:String(e)});await refresh().catch(()=>{})}finally{setBusy('')}
 }
 function choice(i:number,session=false){
  const id=race.roots[i],label=entryLabel(i),group=groups[i];
  if(race.decision)return race.decision===id&&<span className="race-chosen">{uiText('selected')+label}</span>;
  const stop=group.some(active);
  if(stop?session:!complete(group))return null;
  const text=stop?uiText('stopEntry',{value:label}):uiText('chooseResult',{value:label});
  return <button type="button" className={stop?'race-stop':'race-choose'} disabled={!!busy||(!stop&&pending)}
    onClick={()=>void act(id,stop?group:undefined)}>{busy===id&&<LoaderCircle size={14} className="spin"/>}{text}</button>;
 }
 const notice=(id:string)=>error?.id===id?<p role="alert">{error.text}</p>:confirm===id&&<div className="race-warning" role="alert">
   {uiText('raceChangesNotice')}
   <div><button disabled={!!busy} onClick={()=>setConfirm('')}>{uiText('cancelEdit')}</button>
   <button className="race-choose" disabled={pending||!!busy} onClick={()=>void act(confirm,undefined,true)}>{uiText('confirmSwitch')} · {entryLabel(race.roots.indexOf(confirm))}</button></div>
 </div>;
 const end=!pending&&<button className="race-end" disabled={!!busy} onClick={()=>void act('original')}>{busy==='original'&&<LoaderCircle size={14} className="spin"/>}{uiText('endWithoutChoosing')}</button>;
 return {choice,notice,end};
}

export function RaceSessionAction({index,...props}:Props&{index:number}){
 const {choice,notice}=useRaceActions(props);
 const button=choice(index,true),feedback=notice(props.round.race.roots[index]);
 return button||feedback?<div className="race-session-action">{button}{feedback}</div>:null;
}

type RoundProps=Props&{
  row:Row;
  expansion:Map<string,boolean>;
  onTask:(task:ExecutionTask,element:HTMLElement)=>void;
  onAttention:(task:ExecutionTask,element:HTMLElement)=>void;
};

export function RaceRound({row,onAttention,onTask,expansion,...props}:RoundProps){
 const {race,groups}=props.round;
 const {choice,notice,end}=useRaceActions(props);
 const label=raceLabel(race.kind)+(race.automatic?' · '+uiText('judgeCommander'):'');
 return <RaceRoster round={props.round} label={label} expansion={expansion} onTask={onTask} onAttention={onAttention}>
   {()=><>
     <div className="execution-tasks">{groups.map(([root,...children],i)=>root&&<React.Fragment key={root.id}>
       {row(root,choice(i),false,i)}{notice(race.roots[i])}
       {children.map(t=>row(t))}
     </React.Fragment>)}</div>
     {notice('original')}{end}
   </>}
 </RaceRoster>;
}

function RaceRecord({round:{race,groups},number,row}:{round:BoardRace;number:number;row:Row}){
 const [open,setOpen]=useState(false);
 return <details onToggle={event=>setOpen(event.currentTarget.open)}>
   <summary>{uiText('raceRound',{value:number})} · {race.decision==='original'?uiText('noSelection'):uiText('selected')+entryLabel(race.roots.indexOf(race.decision!))}</summary>
   {open&&groups.flat().map(task=>row(task,null,true))}
 </details>;
}

export function RaceHistory({history,row}:{history:BoardRace[];row:Row}){
 return <details className="race-history"><summary>{uiText('raceHistory')} · {history.length}</summary>
  {history.map((round,i)=><RaceRecord key={round.race.id} round={round} number={i+1} row={row}/>)}
 </details>;
}
