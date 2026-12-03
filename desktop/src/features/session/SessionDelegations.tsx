import React,{useEffect,useRef,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import type {SessionTask} from './transcript';
type Flow={id:string;commander_task_id:string;phase:string;dispatched_task_ids:string[];result?:string|null};
export function SessionDelegations({api,topic,taskId,zh,openTask}:{api:WorkspaceApi;topic:string;taskId:string;zh:boolean;openTask:(id:string)=>void}){
 const ref=useRef(api);ref.current=api;const [flows,setFlows]=useState<Flow[]>([]),[tasks,setTasks]=useState<Record<string,SessionTask>>({}),[error,setError]=useState('');
 useEffect(()=>{let active=true;async function load(){try{const flows=await ref.current<Flow[]>('orchestrations',{topic});const related=flows.filter(f=>f.commander_task_id===taskId||f.dispatched_task_ids.includes(taskId));const ids=[...new Set(related.flatMap(f=>[f.commander_task_id,...f.dispatched_task_ids]))];const tasks=await Promise.all(ids.map(id=>ref.current<SessionTask>('getTask',{id})));if(active){setFlows(related);setTasks(Object.fromEntries(tasks.map(t=>[t.id,t])));setError('')}}catch(e){if(active)setError(String(e))}}void load();const timer=setInterval(load,5000);return()=>{active=false;clearInterval(timer)}},[topic,taskId]);
 if(!flows.length)return null;
 return <details className="session-delegations"><summary>{zh?'协作任务':'Team tasks'} · {flows.reduce((n,f)=>n+f.dispatched_task_ids.length,0)}</summary>{error&&<p role="alert">{error}</p>}{flows.map(flow=><div key={flow.id}><button type="button" onClick={()=>openTask(flow.commander_task_id)}>{zh?'指挥':'Commander'} · {tasks[flow.commander_task_id]?.title||flow.commander_task_id}</button>{flow.dispatched_task_ids.map(id=><button key={id} type="button" aria-current={id===taskId||undefined} onClick={()=>openTask(id)}><span>{tasks[id]?.title||id}</span><small>{tasks[id]?.status}</small></button>)}{flow.result&&<p>{flow.result}</p>}</div>)}</details>;
}
