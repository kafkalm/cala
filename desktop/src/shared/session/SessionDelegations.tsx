import {ChevronDown, UsersRound} from 'lucide-react';
import {uiText,type MessageKey} from '../../i18n';
import type {SessionTask} from './transcript';

const statusLabels:Record<string,MessageKey>={
  queued:'spaceQueued',running:'running',completed:'boardDone',failed:'taskFailed',interrupted:'interrupted',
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
      aria-current={task.id===current.id||undefined} disabled={task.id===current.id} onClick={()=>openTask(task.id)}>
      <span>{task.orchestrate&&<small>{uiText('commanderRole')}</small>}{task.title}</span><small>{statusLabels[task.status]?uiText(statusLabels[task.status]):task.status}</small>
    </button>)}
  </details>;
}
