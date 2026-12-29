import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {scopedKey} from '../../api/offline';
import {workspaceError} from '../../api/workspace';
import type {DraftAttachment} from '../../api/attachments';
import {accepted,reconcile} from './delivery';
import {newId} from '../../ui/newId';
import React,{createContext,useContext,useEffect,useRef,useState} from 'react';

import {compactError} from './ContextWindow';
import type {MessageReference} from './references';
import type {SessionTask} from './transcript';
// Only a finished receipt can settle a delivery interrupted by a reload.
export async function deliveryStatus(api:WorkspaceApi,id:string,hostId:string){
  if(!id || id==='pending')return;
  try{
    const receipt=await api<{state:string;status?:number}>('operation',{id,hostId});
    if(receipt.state==='finished')return receipt.status;
  }catch{ /* Offline, legacy Core or expired receipt. Keep the draft. */ }
}

export type SendMode='steer'|'queue';
export type QueuedMessage={id:string;task:string;topic:string;hostId:string;prompt:string;attachments?:{id:string;name:string}[];references?:MessageReference[];state:'queued'|'sending'|'paused';error?:string;restoreFrom?:string;receipt?:string};
const modeKey='cala.session.sendMode';
export function useSendMode(){const [mode,set]=useState<SendMode>(()=>localStorage.getItem(modeKey)==='queue'?'queue':'steer');useEffect(()=>{const sync=()=>set(localStorage.getItem(modeKey)==='queue'?'queue':'steer');window.addEventListener('cala:send-mode',sync);window.addEventListener('storage',sync);return()=>{window.removeEventListener('cala:send-mode',sync);window.removeEventListener('storage',sync)}},[]);return [mode,(mode:SendMode)=>{localStorage.setItem(modeKey,mode);set(mode);window.dispatchEvent(new Event('cala:send-mode'))}] as const}
type Delivery={sent:Promise<string|undefined>;ready:Promise<void>};
const Context=createContext<{
  messages:QueuedMessage[];
  draftFiles:Map<string,DraftAttachment[]>;
  deliveries:Map<string,Delivery>;
  add:(message:Omit<QueuedMessage,'id'|'state'>)=>void;
  remove:(id:string)=>void;
}>({messages:[],draftFiles:new Map(),deliveries:new Map(),add:()=>{},remove:()=>{}});
export const useSessionQueue=()=>useContext(Context);
function rejected(message:QueuedMessage,error:string):QueuedMessage{
  if(/^HTTP 409\b.*(?:Session compaction in progress|Task is still active)/.test(error)){
    return {...message,id:newId(),state:'queued',receipt:undefined,error:undefined};
  }
  return {...message,state:'paused',receipt:/^HTTP 4/.test(error)?undefined:message.id,
    error:message.prompt.trim()==='/compact'?compactError(error):error};
}
export function SessionMessaging({api,children}:{api:WorkspaceApi;children:React.ReactNode}){
  // Keep unsent files and in-flight replies across task switches within this workspace.
  const [draftFiles]=useState(()=>new Map<string,DraftAttachment[]>());
  const [deliveries]=useState(()=>new Map<string,Delivery>());
  const wake=useRef(()=>{});
  const queueKey=() => scopedKey('cala.session.queue.'+'host');
  const key=queueKey(),ref=useRef(api);ref.current=api;
  const [messages,setMessages]=useState<QueuedMessage[]>(()=>{const saved:QueuedMessage[]=JSON.parse(localStorage.getItem(key)||'[]');return saved.map(m=>m.state==='sending'?{...m,state:'paused',error:uiText('deliveryUnknown')}:m)});
  const current=useRef(messages);current.current=messages;
  function change(fn:(list:QueuedMessage[])=>QueuedMessage[]){if(key!==queueKey())return;const next=fn(current.current);localStorage.setItem(key,JSON.stringify(next));current.current=next;setMessages(next)}
  useEffect(()=>{let cancelled=false,timer:ReturnType<typeof setTimeout>;
    let draining=false,again=false;
    wake.current=()=>{
      if(!current.current.length)return;
      if(draining){again=true;return}
      clearTimeout(timer);
      timer=setTimeout(drain,0);
    };
    async function drain(){
      draining=true;
      const seen=new Set<string>();
      for(const m of current.current){const scope=m.hostId+'/'+m.task;if(seen.has(scope))continue;seen.add(scope);
        if(m.receipt) {
          const result=await reconcile(ref.current,m.hostId,m.task,m.receipt);
          if(cancelled||key!==queueKey())return;
          if(result) change(list=>list.flatMap(v=>{
            if(v.id!==m.id||v.receipt!==m.receipt)return [v];
            return result.error?[rejected(v,result.error)]:[];
          }));
          continue;
        }
        if(m.state!=='queued'||localStorage.getItem(scopedKey('delivery.'+(m.hostId?JSON.stringify([m.hostId,m.task]):m.task))))continue;
        try{
          const task=await ref.current<SessionTask>('getTask',{id:m.task,hostId:m.hostId});
          if(cancelled||key!==queueKey())return;
          if(!current.current.some(v=>v.id===m.id&&v.state==='queued'))continue;
          if(task.status!=='completed'&&task.status!==m.restoreFrom){if(m.error)change(list=>list.map(v=>v.id===m.id?{...v,error:undefined}:v));continue}
          change(list=>list.map(v=>v.id===m.id?{...v,state:'sending',receipt:m.id,error:undefined}:v));
          try{
            const result=await ref.current<{id:string;status:string}>('reply',{id:m.task,topic:m.topic,hostId:m.hostId,prompt:m.prompt,attachments:m.attachments,references:m.references,expected_idle:true,idempotencyKey:m.id});
            if(!accepted(result,m.task))throw Error(uiText('deliveryUnknown'));
            change(list=>list.filter(v=>v.id!==m.id));
          }
          catch(e){
            const error=workspaceError(e);
            change(list=>list.map(v=>v.id===m.id?rejected(v,error):v));
          }
        }catch(e){
          if(!cancelled){
            const next=current.current.map(v=>v.id===m.id?{...v,state:'paused' as const,error:workspaceError(e)}:v);
            current.current=next;setMessages(next);
          }
        }
      }
      draining=false;
      if(!cancelled)timer=setTimeout(drain,again?0:1200);
      again=false;
    }
    for(const message of current.current){
      if(message.state!=='paused'||message.receipt)continue;
      void deliveryStatus(ref.current,message.id,message.hostId).then(status=>{
        if(cancelled||!status||status>=300)return;
        change(list=>list.filter(m=>m.id!==message.id));
        wake.current();
      });
    }
    void drain();return()=>{cancelled=true;wake.current=()=>{};clearTimeout(timer)};
  },[]);
  return <Context.Provider value={{messages,draftFiles,deliveries,add:m=>{change(list=>[...list,{...m,id:newId(),state:m.error?'paused':'queued'}]);wake.current()},remove:id=>change(list=>list.filter(m=>m.id!==id))}}>{children}</Context.Provider>;
}
