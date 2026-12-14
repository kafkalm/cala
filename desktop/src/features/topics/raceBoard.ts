import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText} from '../../i18n/catalog.cjs';
import {entryLabel,type Race} from './raceDraft';
import type {ExecutionTask} from './TopicExecutionCard';

export const active=(task:ExecutionTask)=>['queued','running','waiting_for_approval','needs_input'].includes(task.status);
export const complete=(group:ExecutionTask[])=>group.length>0&&group.every(t=>t.status==='completed');
export type BoardRace={race:Race;groups:ExecutionTask[][];pending:boolean};

// Worker races have their own worktrees, even when their tasks share a Commander.
export function raceBoard(tasks:ExecutionTask[],races:Race[]){
 const byId=new Map(tasks.map(t=>[workspaceRef(t.id).id,t]));
 const roots=new Set(races.flatMap(r=>r.roots));
 const children=new Map<string,ExecutionTask[]>();
 const ordinary:ExecutionTask[]=[];
 for(const [id,t] of byId){
   if(roots.has(id))continue;
   const parent=t.orchestration_id;
   if(!parent||!roots.has(parent)){ordinary.push(t);continue}
   if(!children.has(parent))children.set(parent,[]);
   children.get(parent)!.push({...t,raceChild:true});
 }
 const openWorkers=new Set(races.filter(r=>!r.decision&&r.commander).map(r=>r.commander));
 const current:BoardRace[]=[],history:BoardRace[]=[];
 for(const race of races){
   const groups=race.roots.map((id,i)=>{
     const task=byId.get(id);
     if(!task)return [];
     const title=entryLabel(i)+(race.kind==='team'?' · '+uiText('commanderRole'):'');
     const rows=[{...task,title},...children.get(id)||[]];
     if(id===race.decision&&race.kind!=='worker')
       ordinary.push({...task,title:title+uiText('selectedSuffix')},...rows.slice(1));
     return rows;
   });
   const pending=groups.some(g=>g.some(active))||race.roots.some(id=>openWorkers.has(id));
   (race.decision?history:current).push({race,groups,pending});
 }
 return {ordinary,current,history};
}
