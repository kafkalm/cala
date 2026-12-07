import {previewWorkspace} from './previewWorkspace';
export type Account={id:string;name:string;ready?:boolean;status?:{running:boolean}};
export function accountApi<T>(op:string,args?:unknown):Promise<T>{
  return window.calaSpaces?window.calaSpaces<T>(op,args):previewWorkspace<T>(op,args);
}

export async function connections(){
  const result=await accountApi<{feishu:(Account & {key:string;hostId:string;deviceName:string})[];slack:(Account & {key:string;hostId:string;deviceName:string})[]}>('workspaceCatalog');
  const label=(row:Account & {key:string;hostId:string;deviceName:string})=>({...row,id:row.key,name:row.name+(row.hostId?' · '+row.deviceName:'')});
  return {feishu:result.feishu.map(label),slack:result.slack.map(label)};
}
