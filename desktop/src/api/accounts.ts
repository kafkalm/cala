import {previewWorkspace} from './previewWorkspace';
export type Account={id:string;name:string;ready?:boolean;status?:{running:boolean}};
export function accountApi<T>(op:string,args?:unknown):Promise<T>{
  return window.calaSpaces?window.calaSpaces<T>(op,args):previewWorkspace<T>(op,args);
}

export async function connections(){
  const [local,{peers}]=await Promise.all([accountApi<{feishu:Account[];slack:Account[]}>('connectionCatalog'),accountApi<{peers:{host_id:string;name:string;state:string}[]}>('peers')]);
  const remotes=await Promise.all(peers.filter(p=>p.state==='online').map(async peer=>{
    try{
      const result=await accountApi<typeof local>('connectionCatalog',{hostId:peer.host_id});
      const qualify=(a:Account)=>({...a,id:peer.host_id+'/'+a.id,name:a.name+' · '+peer.name});
      return {feishu:result.feishu.map(qualify),slack:result.slack.map(qualify)};
    }catch{return {feishu:[],slack:[]}}
  }));
  return {feishu:[...local.feishu,...remotes.flatMap(r=>r.feishu)],slack:[...local.slack,...remotes.flatMap(r=>r.slack)]};
}
