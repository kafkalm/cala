import {useEffect,useState} from 'react';
import {ChevronRight,ListChecks,Undo2} from 'lucide-react';
import {workspaceError,type WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import type {Criterion} from './Criteria';
import {entryLabel,type Acceptance,type Race} from './raceDraft';

type Report = {
  criteria:Criterion[];
  state?:string;
  results:{state?:string;evidence?:string;reason?:string}[];
};
type Props = {
  race:Race;
  index:number;
  hostId:string;
  api:WorkspaceApi;
  feedback?:(text:string)=>void;
};

export function checkText(state?:string){
  switch(state){
    case 'checking': return uiText('criteriaChecking');
    case 'failed': return uiText('criteriaFailed');
    case 'passed': return uiText('criteriaPassed');
    case 'stale': return uiText('criteriaStale');
    case 'interrupted': return uiText('interrupted');
    case 'review': return uiText('criteriaInsufficient');
    case undefined:return uiText('spaceQueued');
    default:return uiText('criteriaReview');
  }
}

export function checkState(plan:Acceptance,root:string){
  return plan.checks[root]?.state??'checking';
}

export function RaceChecks({race,index,hostId,api,feedback}:Props){
  const [open,show]=useState(false),[data,setData]=useState<Report>(),[error,fail]=useState('');
  const [retry,reload]=useState(0);
  const plan=race.acceptance,id=race.id,root=race.roots[index],check=plan?.checks[root];
  useEffect(()=>{
    if(!open)return;
    let live=true;
    fail('');setData(undefined);
    api<Report>('raceChecks',{hostId,id,root})
      .then(result=>{if(live)setData(result)})
      .catch(e=>{if(live)fail(workspaceError(e))});
    return ()=>{live=false};
  },[api,hostId,id,root,open,check?.version,check?.state,retry]);
  if(!plan)return null;
  const failures=data?.results.flatMap((r,i)=>r.state==='failed'||r.state==='review'
    ?[[data.criteria[i].description,r.evidence].join('\n')]:[]);
  return <div className="race-checks">
    <button type="button" aria-expanded={open} onClick={()=>show(!open)}>
      <ListChecks size={16}/>{uiText('acceptance')} {check?.passed??0}/{plan.total} · {checkText(check?.state)}<ChevronRight size={15}/>
    </button>
    {open&&<div className="check-content">
      {error&&<p role="alert">{error} <button onClick={()=>reload(n=>n+1)}>{uiText('retry')}</button></p>}
      {!data&&!error&&uiText('loading')}
      {data?.results[0]?.reason&&<p role="alert">{data.results[0].evidence||checkText(data.results[0].reason)}</p>}
      {data?.criteria.map((item,i)=>{
        const result=data.results[i],state=result?.state??data.state;
        return <div className="check-result" data-state={state} key={i}>
          <div><span>{item.description}</span><small>{checkText(state)}</small></div>
          {result?.state&&<p>{result.evidence}</p>}
        </div>;
      })}
      {!!failures?.length&&feedback&&<button type="button" onClick={()=>{feedback(failures.join('\n\n'));show(false)}}>
        <Undo2 size={15}/>{uiText('criteriaFeedback',{value:entryLabel(index)})}
      </button>}
    </div>}
  </div>
}
