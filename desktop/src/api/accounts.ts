import {workspaceApi} from './workspace';
export type Account={brand?:'feishu'|'lark';id:string;name:string;deviceName?:string;ready?:boolean;status?:{running:boolean}};
export function accountApi<T>(op:string,args?:unknown):Promise<T>{
  return workspaceApi<T>(op,args);
}

export async function connections(){
  const result=await accountApi<{feishu:(Account & {key:string;hostId:string;deviceName:string})[];slack:(Account & {key:string;hostId:string;deviceName:string})[]}>('workspaceCatalog');
  const account=(row:Account & {key:string;hostId:string})=>({...row,id:row.key,deviceName:row.hostId?row.deviceName:undefined});
  return {feishu:result.feishu.map(account),slack:result.slack.map(account)};
}
