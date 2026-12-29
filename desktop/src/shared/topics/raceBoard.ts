import {boardTaskStatus,isUnread,type PendingTask,type indexBoard} from '../spaces/boardModel';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText} from '../../i18n/catalog.cjs';
import {entryLabel,taskHeading,latestAdoption,type Race} from './raceDraft';
import type {ExecutionTask} from './TopicExecutionCard';

export const active=(task:ExecutionTask)=>['queued','running','waiting_for_approval','needs_input'].includes(task.status);
export const complete=(group:ExecutionTask[])=>group.length>0&&group.every(t=>t.status==='completed');
export type BoardRace={race:Race;parent?:ExecutionTask;groups:ExecutionTask[][];pending:boolean;continuation?:number};

// A child waiting for the user matters more than its Commander's current activity.
export function raceAttention(group:ExecutionTask[]){
  let request:ExecutionTask|undefined,issue:ExecutionTask|undefined;
  for(const task of group){
    if(task.race_state==='inactive')continue;
    const status=boardTaskStatus(task);
    if(status==='waiting_for_approval'||status==='needs_input'){
      if(!request||(task.attention?.since??Infinity)<(request.attention?.since??Infinity))request=task;
    }else if(status==='failed'||status==='interrupted')issue??=task;
  }
  return request??issue;
}

export function raceStatus(group:ExecutionTask[],attention:ExecutionTask|undefined){
  if(attention)return boardTaskStatus(attention);
  if(group.some(t=>boardTaskStatus(t)==='running'))return 'running';
  return complete(group)?'completed':'queued';
}

// Compare visible output across contestants, independently of the request shortcut.
export function racePreview(groups:ExecutionTask[][],highlight?:number){
  let latest:ExecutionTask|undefined,index=-1;
  for(const [i,group] of groups.entries()){
    if(highlight!=null&&highlight!==i)continue;
    for(const task of group){
      if(highlight==null&&sessionState(task)==='attention')continue;
      if(!latest||(task.preview?.event_id??0)>(latest.preview?.event_id??0)||
        (!latest.preview?.event_id&&!task.preview?.event_id&&sessionRank(task)<sessionRank(latest))){
        latest=task;
        index=i;
      }
    }
  }
  return latest&&{task:latest,index};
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
   let continuation:number|undefined;
   const groups=race.roots.map((id,i)=>{
     const task=byId.get(id);
     if(!task)return [];
     const title=entryLabel(i)+' · '+taskHeading(task,i)+(race.kind==='team'?' · '+uiText('commanderRole'):'');
     const rows=[{...task,title},...children.get(id)||[]];
     if(id===race.decision&&race.kind!=='worker'){
       if(race===adopted||!complete(rows)||openWorkers.has(id)){
         continuation=i;
         if(race===adopted)ordinary.push({...task,title:title+uiText('selectedSuffix')},...rows.slice(1));
         else ordinary.push(...rows);
       }
     }
     return rows;
   });
   const pending=groups.some(g=>g.some(active))||race.roots.some(id=>openWorkers.has(id));
   (race.decision?history:current).push({race,groups,pending,continuation,parent:byId.get(groups[0]?.[0]?.fork_from??'')});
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

// The board only decides whether a preview is needed. Core resolves the complete tree.
export function sessionDeletion(task:ExecutionTask,tasks:ExecutionTask[],rounds:BoardRace[]){
  const id=workspaceRef(task.id).id;
  if(!id||task.orchestration_id||task.orchestrate||task.race_state||
    !['queued','completed','failed','interrupted'].includes(task.status)||
    rounds.some(({race})=>race.roots.includes(id)))return false;
  return tasks.some(t=>t.parent_task_id===id||t.fork_from===id)?'tree':'single';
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
    const parent=round?round.race.commander:task.parent_task_id??(task.orchestrate?null:task.orchestration_id);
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
  if(isUnread(task))return 2;
  return state==='working'?(task.status==='running'?3:4):5;
}

export function pickTopicSession(tasks:ExecutionTask[],entryTaskId?:string|null){
  const candidates=tasks.filter(t=>t.race_state!=='inactive');
  const pool=candidates.length?candidates:tasks;
  if(!pool.length)return undefined;
  let best=pool[0],bestRank=sessionRank(best);
  for(let i=1;i<pool.length;i++){
    const task=pool[i],rank=sessionRank(task);
    if(rank<bestRank){best=task;bestRank=rank;continue}
    if(rank>bestRank)continue;
    if(rank===0){
      if((task.attention?.since??Infinity)<(best.attention?.since??Infinity))best=task;
    }else if(rank>=5){
      const taskEntry=entryTaskId&&workspaceRef(task.id).id===entryTaskId;
      const bestEntry=entryTaskId&&workspaceRef(best.id).id===entryTaskId;
      if(taskEntry&&!bestEntry)best=task;
      else if(!bestEntry&&(task.timing?.finished_at??0)>(best.timing?.finished_at??0))best=task;
    }else if((task.preview?.event_id??0)>(best.preview?.event_id??0)){
      best=task;
    }
  }
  return best;
}

export function siblingRailStatus(tasks:ExecutionTask[],activeTaskId:string):'attention'|'unread'|undefined{
  let unread=false;
  for(const task of tasks){
    if(task.id===activeTaskId||task.race_state==='inactive')continue;
    if(sessionState(task)==='attention')return 'attention';
    if(isUnread(task))unread=true;
  }
  return unread?'unread':undefined;
}

export const nodeKey=(node:SessionNode)=>'task' in node?node.task.id:node.round.race.id;

// Only a turn boundary changes recency. Reading a reply, token deltas and
// tool previews must not move a session while the user is scanning it.
type SessionOrder = {rank:number; at:number};
export function sessionOrder(task:ExecutionTask):SessionOrder {
  const {timing}=task;
  return {
    rank:sessionRank(task),
    at:timing?.finished_at ?? timing?.waiting_since ?? task.attention?.since ??
      timing?.last_response_at ?? timing?.started_at ?? 0,
  };
}

export function compareSessionOrder(a:SessionOrder,b:SessionOrder){
  // Decisions and requests stay pinned. Status breaks ties for legacy snapshots.
  return Math.min(a.rank,2)-Math.min(b.rank,2) || b.at-a.at || a.rank-b.rank;
}

// A collapsed team occupies the position of its highest-priority member.
// Order rounds as units, never rearrange the contestants inside a round.
export function orderSessions(nodes:SessionNode[],branches:Map<string,SessionNode[]>){
  if(nodes.length<2)return nodes;
  function first(a:SessionOrder,b:SessionOrder){
    return compareSessionOrder(a,b)<=0?a:b;
  }
  function position(node:SessionNode):SessionOrder{
    if('round' in node){
      const {race,groups,pending}=node.round;
      if(race.decision){
        const winner=groups[race.roots.indexOf(race.decision)]?.[0];
        return winner?position({task:winner}):{rank:5,at:0};
      }
      const best=groups.flat().map(sessionOrder).reduce(first,{rank:3,at:0});
      return (race.needs_decision??(!pending&&!race.automatic))?{rank:-1,at:best.at}:best;
    }
    let best=sessionOrder(node.task);
    for(const child of branches.get(workspaceRef(node.task.id).id)??[])best=first(best,position(child));
    return best;
  }
  return nodes.map(node=>({node,...position(node)})).sort(compareSessionOrder).map(item=>item.node);
}
