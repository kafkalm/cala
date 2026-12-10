import React from 'react';
import type {SessionTask} from './transcript';

export function SessionDelegations({tasks,current,zh,openTask}:{
  tasks:SessionTask[];current:SessionTask;zh:boolean;openTask:(id:string)=>void;
}){
  const root=current.orchestration_id;
  if(!root)return null;
  const team=tasks.filter(task=>task.orchestration_id===root);
  const workers=team.filter(task=>!task.orchestrate);
  if(!workers.length)return null;
  return <details className="session-delegations">
    <summary>{zh?'协作任务':'Team tasks'} · {workers.length}</summary>
    {[...team.filter(task=>task.orchestrate),...workers].map(task=><button key={task.id} type="button"
      aria-current={task.id===current.id||undefined} disabled={task.id===current.id} onClick={()=>openTask(task.id)}>
      <span>{task.orchestrate?(zh?'指挥 · ':'Commander · '):''}{task.title}</span><small>{task.status}</small>
    </button>)}
  </details>;
}
