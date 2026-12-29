import {RaceChecks,checkText} from './RaceChecks';
import type {WorkspaceApi} from '../../api/workspace';
import React,{useState} from 'react';
import {LoaderCircle} from 'lucide-react';
import {RaceRoster} from './RaceRoster';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText} from '../../i18n';

import {raceLabel} from './RaceFields';
import {entryLabel} from './raceDraft';
import {active,complete,type BoardRace} from './raceBoard';
import type {ExecutionTask, OpenTask} from './TopicExecutionCard';

type Actions={api:WorkspaceApi;hostId:string;refresh:()=>Promise<void>};
type Props=Actions&{round:BoardRace};
export type RowOptions={action?:React.ReactNode;history?:boolean;entry?:number;child?:boolean;adopted?:boolean};
type Row=(task:ExecutionTask,options:RowOptions)=>React.ReactNode;

type Adopted = (id: string, origin: DOMRect) => void;
export function useRaceActions({round:{race,groups,pending},api,hostId,refresh}:Props,onAdopted?:Adopted){
 const [reason,explain]=useState<string>();
 const [busy,setBusy]=useState(''),[confirm,setConfirm]=useState(''),[error,setError]=useState<{id:string;text:string}>();
 async function act(id:string,stop?:ExecutionTask[],confirmed=false,button?:HTMLElement){
  if(busy)return;
  const pane = button?.closest('.comparison-entry,.session-page');
  setBusy(id);setError(undefined);setConfirm('');
  try{
   if(stop){
    for(const t of stop.filter(active))await api('stop',{hostId,id:workspaceRef(t.id).id});
   }else{
    const result=await api<{changed?:boolean;acceptance?:string;original_changed?:boolean}>('adoptRace',{
      hostId,id:race.id,task_id:id,confirm:confirmed,
      ...(!race.commander&&id!=='original'&&{continue_prompt:uiText('continueAdopted')}),
    });
    if(result.changed){explain([(!result.acceptance||result.original_changed)&&uiText('raceChangesNotice'),
      result.acceptance&&checkText(result.acceptance)].filter(Boolean).join(' · '));setConfirm(id);return}
    if (pane?.isConnected) onAdopted?.(id,pane.getBoundingClientRect());
   }
   await refresh();
  }catch(e){setError({id,text:String(e)});await refresh().catch(()=>{})}finally{setBusy('')}
 }
 function choice(i:number,session=false){
  const id=race.roots[i],label=entryLabel(i),group=groups[i];
  if(race.decision)return null;
  const stop=group.some(active);
  if(stop?session:!complete(group))return null;
  const text=uiText(busy===id&&!stop?'adoptingEntry':stop?'stopEntry':!session||race.commander?'chooseResult':'chooseAndContinue',{value:label});
  return <button type="button" className={stop?'race-stop':'settings-primary race-choose'} disabled={!!busy||(!stop&&pending)}
    title={!session&&!stop&&!race.commander?uiText('chooseAndContinue',{value:label}):undefined}
    aria-busy={busy===id || undefined}
    onClick={e=>void act(id,stop?group:undefined,false,e.currentTarget)}>{busy===id&&<LoaderCircle size={14} className="spin"/>}{text}</button>;
 }
 const notice=(id:string)=>error?.id===id?<p role="alert">{error.text}</p>:confirm===id&&<div className="race-warning" role="alert">
   {reason}
   <div><button className="settings-cancel" disabled={!!busy} onClick={()=>setConfirm('')}>{uiText('cancelEdit')}</button>
   <button className="settings-primary race-choose" disabled={pending||!!busy} onClick={e=>void act(confirm,undefined,true,e.currentTarget)}>{uiText('confirmSwitch')} · {entryLabel(race.roots.indexOf(confirm))}</button></div>
 </div>;
 const end=!race.decision&&!pending&&<button className="race-end" disabled={!!busy} onClick={()=>void act('original')}>{busy==='original'&&<LoaderCircle size={14} className="spin"/>}{uiText('endWithoutChoosing')}</button>;
 return {choice,notice,end};
}

export function RaceSessionAction({index,onAdopted,respond,...props}:Props&{index:number;respond?:(text:string)=>void;onAdopted:Adopted}){
 const {choice,notice}=useRaceActions(props,onAdopted);
 const button=choice(index,true),feedback=notice(props.round.race.roots[index]);
 const {race}=props.round;
 return button||feedback||race.acceptance?<div className="race-session-action">
   {race.acceptance&&<RaceChecks {...props} race={race} index={index} feedback={respond}/>}{button}{feedback}</div>:null;
}

type RoundProps=Props&{
  row:Row;
  expansion:Map<string,boolean>;
  onTask:OpenTask;
  onAttention:OpenTask;
};

export function RaceRound({row,onAttention,onTask,expansion,...props}:RoundProps){
 const {race,groups,continuation}=props.round;
 const {choice,notice,end}=useRaceActions(props);
 const label=raceLabel(race.kind)+(race.automatic?' · '+uiText('judgeCommander'):'');
 const winner=continuation==null?undefined:groups[continuation][0];
 return <RaceRoster continuation={winner&&row(winner,{entry:continuation,adopted:true})} round={props.round} label={label} expansion={expansion} onTask={onTask} onAttention={onAttention}>
   {()=><>
     <div className="execution-tasks">{groups.map(([root],i)=>root&&<React.Fragment key={root.id}>
       {row(root,{action:choice(i),history:!!race.decision&&race.decision!==race.roots[i],entry:i})}{notice(race.roots[i])}
     </React.Fragment>)}</div>
     {notice('original')}{end}
   </>}
 </RaceRoster>;
}
