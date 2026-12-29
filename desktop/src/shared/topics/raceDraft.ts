import type {AgentSelection} from './AgentPicker';
import type {SessionTask,SessionChoice} from '../session/transcript';
import {workspaceRef} from '../../api/workspaceSnapshot';

export type RaceKind='individual'|'team'|'worker';
export type RaceEntry={prompt?:string;agent:AgentSelection;worker:AgentSelection};
export type CheckSummary={state:string;passed:number;version:string};
export type Acceptance={total:number;checks:Record<string,CheckSummary>};
export type Race={acceptance?:Acceptance;id:string;kind:RaceKind;roots:string[];decision:string|null;commander:string|null;automatic:boolean;needs_decision?:boolean};

export function entryLabel(index:number):string{
 const prefix=index<26?'':entryLabel(Math.floor(index/26)-1);
 return prefix+String.fromCharCode(65+index%26);
}

// Older rounds used the parent Topic title after the entry letter.
export function taskHeading(task:SessionTask,index?:number,topic?:{title:string;entry_task_id?:string|null}){
  if(index==null&&(task.title!==topic?.title||workspaceRef(task.id).id!==topic.entry_task_id))return task.title;
  const prefix=index==null?'':entryLabel(index)+' · ';
  const stored=task.title.startsWith(prefix)?task.title.slice(prefix.length):task.title;
  const first=task.prompt_heading??task.prompt?.trim().split('\n',1)[0].trim();
  return first&&!first.startsWith('Cala attachment: ')?Array.from(first.slice(0,128)).slice(0,64).join(''):stored;
}

export function entriesFor(agent:AgentSelection,lead:AgentSelection|null,installed:string[]):RaceEntry[]{
  const first=lead??agent;
  const other=installed.find(id=>id!==first.agent);
  return [{agent:first,worker:agent},{agent:other?{agent:other}:first,worker:agent}];
}

export function selection(config?:SessionChoice):AgentSelection|undefined{
  if(!config)return;
  return {agent:config.agent,model:config.model??undefined,provider_id:config.provider_id??undefined,
    permission_mode:config.permission_mode,reasoning_effort:config.reasoning_effort??undefined,service_tier:config.service_tier??undefined,context_window:config.context_window};
}

export const hasOpenTopicRace=(races:Race[]=[])=>races.some(r=>!r.commander&&!r.decision);
export const latestAdoption=(races:Race[])=>races.findLast(r=>!r.commander&&r.decision&&r.decision!=='original');

// A later round can change the execution mode without changing the original Topic.
export function raceDefaults(tasks:SessionTask[],races:Race[],orchestrate=false,commander?:string){
  const adopted=latestAdoption(races);
  const id=commander??adopted?.decision;
  const root=id?tasks.find(t=>workspaceRef(t.id).id===id):tasks.find(t=>t.orchestrate)??tasks.at(-1);
  const lead=root?.orchestrate?root:undefined;
  const leadId=lead&&workspaceRef(lead.id).id;
  const worker=leadId?tasks.find(t=>!t.orchestrate&&t.orchestration_id===leadId):root;
  return {
    orchestrate:adopted?adopted.kind==='team':orchestrate||!!lead,
    agent:selection(lead?.worker_config??worker?.session.effective_config??worker?.session),
    lead:selection(lead?.session.effective_config??lead?.session),
  };
}
