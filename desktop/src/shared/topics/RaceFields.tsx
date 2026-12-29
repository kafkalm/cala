import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {useRef} from 'react';
import {Switch} from '@base-ui/react/switch';
import {useSelectionMotion} from '../../ui/useSelectionMotion';
import {Popover} from '@base-ui/react/popover';
import {Info,Plus,X} from 'lucide-react';
import {AgentPicker,type AgentOptions,type AgentSelection} from './AgentPicker';
import {entryLabel,type RaceEntry,type RaceKind} from './raceDraft';
export type {Race} from './raceDraft';

export type RaceSource={id:string;title:string;prompt?:string;promptTask?:string;orchestrate?:boolean;commander?:string;lead?:AgentSelection;agent?:AgentSelection};
export const raceLabel=(kind:RaceKind)=>kind==='worker'?uiText('workerRace'):
  uiText('race')+' · '+uiText(kind==='team'?'collaborate':'solo');

export function RaceInfo({kind}:{kind:RaceKind}){
 const hint=uiText(kind==='worker'?'workerRaceHint':kind==='team'?'teamRaceHint':'individualRaceHint');
 const label=uiText('aboutRace');
 return <Popover.Root><Popover.Trigger type="button" className="race-info" aria-label={label}><Info size={15}/></Popover.Trigger>
 <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" side="top" sideOffset={5} collisionPadding={12}>
  <Popover.Popup className="base-popup race-hint" aria-label={label}>{hint}</Popover.Popup>
 </Popover.Positioner></Popover.Portal></Popover.Root>
}

type ExecutionProps={kind:RaceKind;racing:boolean;busy:boolean;existing:boolean;change:(kind:RaceKind,racing:boolean)=>void};
export function ExecutionOptions({kind,racing,busy,existing,change}:ExecutionProps){
 const modes=useSelectionMotion<HTMLDivElement>(kind,'[aria-pressed=true]');
 if(kind==='worker')return null;
 return <div className="execution-options">
   <div ref={modes} className="race-segments" role="group" aria-label={uiText('executionMode')}>
     <button type="button" disabled={busy} aria-pressed={kind==='individual'} onClick={()=>change('individual',racing)}>{uiText('solo')}</button>
     <button type="button" disabled={busy} aria-pressed={kind==='team'} onClick={()=>change('team',racing)}>{uiText('collaborate')}</button>
   </div>
   {!existing&&<div className="race-toggle">
     <label htmlFor="topic-race">{uiText('race')}</label>
     <RaceInfo kind={kind}/>
     <Switch.Root id="topic-race" className="topic-switch" aria-label={uiText('race')} checked={racing} disabled={busy} onCheckedChange={checked=>change(kind,checked)}>
       <Switch.Thumb/>
     </Switch.Root>
   </div>}
 </div>
}

type Props={acceptance?:React.ReactNode;fork?:boolean;options:AgentOptions;kind:RaceKind;entries:RaceEntry[];update:(rows:RaceEntry[])=>void;busy:boolean;api:WorkspaceApi;hostId:string;automatic:boolean;judge:(value:boolean)=>void};
export function RaceFields({acceptance,fork,options,kind,entries,update,busy,api,hostId,automatic,judge}:Props){
 const team=kind==='team',worker=kind==='worker';
 const roster=useRef<HTMLDivElement>(null);
 function addEntry(){
   update([...entries,{...entries[0],prompt:undefined}]);
   requestAnimationFrame(()=>roster.current?.lastElementChild?.scrollIntoView({block:'nearest'}));
 }
 function removeEntry(index:number){
   // Move focus before the dialog sees the focused remove button disappear.
   const next=roster.current?.children[Math.min(index,entries.length-2)];
   next?.querySelector<HTMLButtonElement>('.combined-agent-trigger')?.focus({preventScroll:true});
   update(entries.filter((_,n)=>n!==index));
 }
 const add=uiText('addEntry',{value:entryLabel(entries.length)});
 const entryName=(i:number)=>(worker?uiText('workerRole'):uiText('agentLabel'))+' '+entryLabel(i);
 const pick=(index:number,key:'agent'|'worker',label:string)=><AgentPicker openAbove options={options} label={label} value={entries[index][key]} api={api} hostId={hostId} disabled={busy}
  onChange={choice=>update(entries.map((entry,i)=>i===index?{...entry,[key]:choice}:entry))}/>;
 return <div className="race-fields">
 <div ref={roster} className={team?'race-teams':'race-agents'}>
 {entries.map((_,i)=><div className={'race-entry'+(team?' is-team':'')} key={i} role="group" aria-label={entryLabel(i)}>
 {team?<strong>{entryLabel(i)}</strong>:<span className="race-letter" aria-hidden>{entryLabel(i)}</span>}
 {pick(i,'agent',team?uiText('commanderRole'):entryName(i))}
 {team&&pick(i,'worker',uiText('workerRole'))}
 {entries.length>2&&<button className="race-remove" type="button" disabled={busy} onClick={()=>removeEntry(i)} aria-label={uiText('removePrefix')+entryLabel(i)}><X size={15}/></button>}
 {fork&&<textarea rows={1} className="branch-prompt" disabled={busy} value={entries[i].prompt??''}
   aria-label={entryLabel(i)+' · '+uiText('branchPrompt')} placeholder={uiText('branchPrompt')}
   onChange={e=>update(entries.map((entry,n)=>n===i?{...entry,prompt:e.target.value}:entry))}/>}
 </div>)}
 </div>
 <div className="race-tools"><button type="button" className="race-add" disabled={busy} onClick={addEntry}><Plus size={16}/>{add}</button>{acceptance}</div>
 {worker&&<div className="race-judge"><span>{uiText('raceJudge')}</span><div className="race-segments"><button type="button" disabled={busy} aria-pressed={!automatic} onClick={()=>judge(false)}>{uiText('judgeMe')}</button><button type="button" disabled={busy} aria-pressed={automatic} onClick={()=>judge(true)}>{uiText('judgeCommander')}</button></div></div>}
 </div>
}
