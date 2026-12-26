import type {WorkspaceApi} from './workspace';
import {workspaceKey} from './workspaceSnapshot';

export type Commander={agent:string;model?:string|null;reasoning_effort?:string;service_tier?:string};

// A new task draft must wait for pending commander changes, including rapid toggles.
const pending=new Map<string,Promise<void>>();

export async function saveProjectExecution(hostId:string,id:string,write:()=>Promise<void>){
  const key=workspaceKey(hostId,id);
  const saving=write();
  pending.set(key,saving);
  try{await saving}
  finally{if(pending.get(key)===saving)pending.delete(key)}
}

export async function readCommander(api:WorkspaceApi,hostId:string,id:string){
  const saving=pending.get(workspaceKey(hostId,id));
  if(saving)await saving;
  return api<Commander|null>('orchestrator',{hostId,id});
}
