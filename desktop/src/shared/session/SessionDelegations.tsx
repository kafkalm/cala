import {useState} from 'react';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {AgentIcon,agentNames} from '../topics/AgentPicker';
import {ChevronDown, ChevronRight, UsersRound} from 'lucide-react';
import {uiText,type MessageKey} from '../../i18n';
import type {ForkSource,SessionTask} from './transcript';

const statusLabels:Record<string,MessageKey>={
  unknown:'unknown',queued:'spaceQueued',running:'running',completed:'boardDone',failed:'taskFailed',interrupted:'interrupted',
  waiting_for_approval:'pendingApproval',needs_input:'pendingInput',cancelled:'cancelled',
};
export function SessionDelegations({tasks,current,openTask}:{
  tasks:SessionTask[];current:SessionTask;openTask:(id:string)=>void;
}){
  const root=current.orchestration_id;
  if(!root)return null;
  const team=tasks.filter(task=>task.orchestration_id===root);
  const workers=team.filter(task=>!task.orchestrate);
  if(!workers.length)return null;
  return <details className="session-delegations">
    <summary><UsersRound size={15} aria-hidden="true"/>{uiText('teamTasks')}<span className="item-count">{workers.length}</span><ChevronDown size={14} aria-hidden="true"/></summary>
    {[...team.filter(task=>task.orchestrate),...workers].map(task=><button key={task.id} type="button"
      aria-current={workspaceRef(task.id).id===current.id||undefined} disabled={workspaceRef(task.id).id===current.id} onClick={()=>openTask(task.id)}>
      <span>{task.orchestrate&&<small>{uiText('commanderRole')}</small>}{task.title}</span><small>{statusLabels[task.status]?uiText(statusLabels[task.status]):task.status}</small>
    </button>)}
  </details>;
}

export type RelatedSessions={tasks:SessionTask[];openTask:(id:string)=>void;onAdd?:(source?:ForkSource)=>void};

export function ChildSessions({ids,tasks,openTask,selected}:RelatedSessions&{ids:string[];selected?:string}){
  const rows=tasks.filter(t=>ids.includes(workspaceRef(t.id).id));
  return <ChildGroup count={ids.length} completed={rows.filter(t=>t.status==='completed').length}>
    {!rows.length&&<div role="status">{uiText('collaborate')}…</div>}
    {rows.map(task=>{
      const agent=task.session.agent;
      return <button type="button" key={task.id} aria-current={selected===task.id||undefined} onClick={()=>openTask(task.id)}>
        <AgentIcon agent={agent} size={16}/><strong>{agentNames[agent]||agent}</strong>
        <span title={task.title}>{task.title}</span>
        <small data-status={task.status}>{statusLabels[task.status]?uiText(statusLabels[task.status]):task.status}</small>
        <ChevronRight size={14}/>
      </button>
    })}
  </ChildGroup>;
}

function ChildGroup({count,completed,children}:{count:number;completed:number;children:React.ReactNode}){
  const [expanded,setExpanded]=useState<boolean>();
  const open=count===1||(expanded??completed!==count);
  return <div className="child-sessions">
    {count>1&&<button type="button" aria-expanded={open} onClick={()=>setExpanded(!open)}>
      <strong>{uiText('collaborate')}</strong><span>{completed}/{count}</span>
      <ChevronDown size={15}/>
    </button>}
    {open&&<div>{children}</div>}
  </div>;
}
