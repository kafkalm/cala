// UI keys are host-qualified; API identifiers always remain native to the executor.
export function workspaceKey(hostId:string,id:string){return hostId?JSON.stringify([hostId,id]):id}
export function workspaceRef(key:string):{hostId:string;id:string}{
  if(key.startsWith('[')){const [hostId,id]=JSON.parse(key);return {hostId,id}}
  return {hostId:'',id:key};
}
export function mergeWorkspace(local:any,hosts:any[],spaceId:string){
  const result={...local,projects:[...local.projects],topics:[...local.topics],tasks:[...local.tasks],requests:[...(local.requests||[])],unavailable:[] as any[]};
  for(const entry of hosts.slice(1)){
    const hostId=entry.peer.host_id,raw=entry.snapshot;
    const projects=raw?.projects.filter((p:any)=>p.space_id===spaceId)||[];
    const projectIds=new Set(projects.map((p:any)=>p.id));
    const topics=raw?.topics.filter((t:any)=>projectIds.has(t.project_id))||[];
    const topicIds=new Set(topics.map((t:any)=>t.id));
    const snap=raw?{...raw,projects,topics,tasks:raw.tasks.filter((t:any)=>topicIds.has(t.topic_id))}:null;
    if(!snap){result.unavailable.push(entry.peer);continue}
    const key=(id:string)=>workspaceKey(hostId,id);
    result.projects.push(...snap.projects.map((p:any)=>({...p,id:key(p.id),hostId})));
    result.topics.push(...snap.topics.map((t:any)=>({...t,id:key(t.id),project_id:key(t.project_id),hostId,snapshot_at:snap.snapshot_at,device:{...t.device,name:entry.peer.name||t.device?.name,state:entry.peer.state,stale:entry.stale}})));
    result.tasks.push(...snap.tasks.map((t:any)=>({...t,id:key(t.id),topic_id:key(t.topic_id)})));
    const taskIds=new Set(snap.tasks.map((task:any)=>task.id));
    result.requests.push(...(raw.requests||[]).filter((request:any)=>taskIds.has(request.task_id))
      .map((request:any)=>({...request,task_id:key(request.task_id)})));
  }
  return result;
}
