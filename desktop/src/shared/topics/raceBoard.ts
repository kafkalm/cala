import {boardTaskStatus,type PendingTask,type indexBoard} from '../spaces/boardModel';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText} from '../../i18n/catalog.cjs';
import {entryLabel,taskHeading,latestAdoption,type Race} from './raceDraft';
import type {ExecutionTask} from './TopicExecutionCard';

export const active=(task:ExecutionTask)=>['queued','running','waiting_for_approval','needs_input'].includes(task.status);
export const complete=(group:ExecutionTask[])=>group.length>0&&group.every(t=>t.status==='completed');
export type BoardRace={race:Race;groups:ExecutionTask[][];pending:boolean};

// A child waiting for the user matters more than its Commander's current activity.
export function raceAttention(group:ExecutionTask[]){
  return group.find(t=>t.status==='waiting_for_approval'||t.status==='needs_input')
    ??group.find(t=>t.status==='failed'||t.status==='interrupted');
}

export function raceStatus(group:ExecutionTask[],attention:ExecutionTask|undefined){
  return attention?.status ??
    (complete(group)?'completed':group.some(t=>t.status==='running')?'running':'queued');
}

// Four rows at most, with the last cell reserved for overflow only when needed.
export function rosterLayout(count:number,width:number){
  const columns=Math.max(1,Math.min(count,5,Math.floor(width/44)));
  const capacity=columns*4;
  const visible=count>capacity?capacity-1:count;
  return {columns,visible,more:count-visible};
}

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
 const adopted=latestAdoption(races);
 const current:BoardRace[]=[],history:BoardRace[]=[];
 for(const race of races){
   const groups=race.roots.map((id,i)=>{
     const task=byId.get(id);
     if(!task)return [];
     const title=entryLabel(i)+' · '+taskHeading(task,i)+(race.kind==='team'?' · '+uiText('commanderRole'):'');
     const rows=[{...task,title},...children.get(id)||[]];
     if(id===race.decision&&race.kind!=='worker'){
       if(race===adopted)ordinary.push({...task,title:title+uiText('selectedSuffix')},...rows.slice(1));
       else if(!complete(rows)||openWorkers.has(id))ordinary.push(...rows);
     }
     return rows;
   });
   const pending=groups.some(g=>g.some(active))||race.roots.some(id=>openWorkers.has(id));
   (race.decision?history:current).push({race,groups,pending});
 }
 return {ordinary,current,history};
}

export function pendingRaces({cards,topicsById,tasksByTopic,projectsById}:ReturnType<typeof indexBoard>){
  const items:PendingTask[]=[];
  for(const card of cards){
    const topic=topicsById.get(card.id)!;
    if(topic.status!=='needs_you'||!topic.races?.length)continue;
    const {current}=raceBoard(tasksByTopic.get(card.id)??[],topic.races);
    for(const {race,groups,pending} of current){
      if(!(race.needs_decision??(!pending&&!race.automatic)))continue;
      const index=Math.max(0,groups.findIndex(complete));
      const target=groups[index]?.[0];
      if(!target)continue;
      items.push({
        key:JSON.stringify([topic.id,race.id]),id:target.id,topicId:topic.id,
        title:taskHeading(target,index,topic),
        topicTitle:topic.title,kind:'pendingRace',device:topic.device,
        project:projectsById.get(topic.project_id)?.name??topic.project_id,
      });
    }
  }
  return items;
}

export type SessionNode={task:ExecutionTask}|{round:BoardRace};

// Use the first contestant's position for a round, even after adoption.
// A worker race belongs to its commander, never to the adjacent team.
export function sessionTree(tasks:ExecutionTask[],rounds:BoardRace[]){
  const roots=new Map(rounds.flatMap(round=>round.race.roots.map(id=>[id,round] as const)));
  const placed=new Set<BoardRace>();
  const top:SessionNode[]=[];
  const branches=new Map<string,SessionNode[]>();
  for(const task of tasks){
    if(task.parent_task_id&&!branches.has(task.parent_task_id))branches.set(task.parent_task_id,[]);
    if(task.orchestrate)branches.set(workspaceRef(task.id).id,[]);
  }
  for(const task of tasks){
    const round=roots.get(workspaceRef(task.id).id);
    if(round&&placed.has(round))continue;
    if(round)placed.add(round);
    const parent=round?round.race.commander:task.orchestrate?null:task.parent_task_id??task.orchestration_id;
    const list=parent?branches.get(parent)??top:top;
    list.push(round?{round}:{task});
  }
  const large=top.length>4||Array.from(branches.values()).some(nodes=>nodes.length>4);
  return {top,branches,large};
}

export function sessionState(task:ExecutionTask){
  if(task.race_state==='inactive')return 'done';
  const status=boardTaskStatus(task);
  if(['needs_input','waiting_for_approval','failed','interrupted'].includes(status))return 'attention';
  if(status==='running')return 'working';
  return active(task)?'working':'done';
}

export function sessionRank(task:ExecutionTask){
  const state=sessionState(task);
  if(state==='attention')return task.status==='waiting_for_approval'||boardTaskStatus(task)==='needs_input'?0:1;
  return state==='working'?(task.status==='running'?2:3):4;
}

export const nodeKey=(node:SessionNode)=>'task' in node?node.task.id:node.round.race.id;

// A team inherits its most urgent child's position. Keep live race controls in view.
export function orderSessions(nodes:SessionNode[],branches:Map<string,SessionNode[]>){
  if(nodes.length<=4)return nodes;
  function rank(node:SessionNode):number{
    if('round' in node){
      const {race,groups}=node.round;
      if(!race.decision)return -1;
      const winner=groups[race.roots.indexOf(race.decision)]?.[0];
      return winner?rank({task:winner}):4;
    }
    const {task}=node;
    let value=sessionRank(task);
    if(task.orchestrate){
      for(const child of branches.get(workspaceRef(task.id).id)??[])value=Math.min(value,rank(child));
    }
    return value;
  }
  const sorted=nodes.map((node,index)=>({node,index,rank:rank(node)}))
    .sort((a,b)=>a.rank-b.rank||b.index-a.index);
  return sorted.map(item=>item.node);
}
