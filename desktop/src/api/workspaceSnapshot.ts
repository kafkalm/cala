// UI keys are host-qualified; API identifiers always remain native to the executor.
export function workspaceKey(hostId:string,id:string){return hostId?JSON.stringify([hostId,id]):id}
export function workspaceRef(key:string):{hostId:string;id:string}{
  if(key.startsWith('[')){const [hostId,id]=JSON.parse(key);return {hostId,id}}
  return {hostId:'',id:key};
}
