import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {scopedKey} from '../../api/offline';
import {workspaceError} from '../../api/workspace';
import type {DraftAttachment} from '../../api/attachments';
import {newId} from '../../ui/newId';
import React,{createContext,useContext,useEffect,useRef,useState} from 'react';

import {compactError} from './ContextWindow';
import type {SessionTask} from './transcript';
export type SendMode='steer'|'queue';
export type QueuedMessage={id:string;task:string;topic:string;hostId:string;prompt:string;attachments?:{id:string;name:string}[];state:'queued'|'sending'|'paused';error?:string;restoreFrom?:string};
const modeKey='cala.session.sendMode';
export function useSendMode(){const [mode,set]=useState<SendMode>(()=>localStorage.getItem(modeKey)==='queue'?'queue':'steer');useEffect(()=>{const sync=()=>set(localStorage.getItem(modeKey)==='queue'?'queue':'steer');window.addEventListener('cala:send-mode',sync);window.addEventListener('storage',sync);return()=>{window.removeEventListener('cala:send-mode',sync);window.removeEventListener('storage',sync)}},[]);return [mode,(mode:SendMode)=>{localStorage.setItem(modeKey,mode);set(mode);window.dispatchEvent(new Event('cala:send-mode'))}] as const}
type Delivery={sent:Promise<string|undefined>;ready:Promise<void>};
const Context=createContext<{
  messages:QueuedMessage[];
  draftFiles:Map<string,DraftAttachment[]>;
  deliveries:Map<string,Delivery>;
  restore:(hostId:string,id:string)=>Promise<boolean>;
  add:(message:Omit<QueuedMessage,'id'|'state'>)=>void;
  remove:(id:string)=>void;
}>({messages:[],draftFiles:new Map(),deliveries:new Map(),restore:async()=>false,add:()=>{},remove:()=>{}});
export const useSessionQueue=()=>useContext(Context);
export function SessionMessaging({api,children}:{api:WorkspaceApi;children:React.ReactNode}){
  // Keep unsent files and in-flight replies across task switches within this workspace.
  const [draftFiles]=useState(()=>new Map<string,DraftAttachment[]>());
  const [deliveries]=useState(()=>new Map<string,Delivery>());
  const [restores]=useState(()=>new Map<string,Promise<boolean>>());
  const wake=useRef(()=>{});
  function restore(hostId:string,id:string) {
    const scope=hostId+'/'+id;
    const pending=restores.get(scope);
    if(pending)return pending;
    const ready=ref.current<boolean>('restoreSession',{id,hostId}).catch(error=>{
      const message=workspaceError(error);
      if(message.includes('HTTP 404'))return false;
      change(list=>list.map(m=>m.hostId===hostId&&m.task===id&&m.state==='queued'
        ?{...m,state:'paused',error:message}:m));
      throw error;
    }).finally(()=>{
      restores.delete(scope);
      wake.current();
    });
    restores.set(scope,ready);
    return ready;
  }
  const queueKey=() => scopedKey('cala.session.queue.'+'host');
  const key=queueKey(),ref=useRef(api);ref.current=api;
  const [messages,setMessages]=useState<QueuedMessage[]>(()=>{const saved:QueuedMessage[]=JSON.parse(localStorage.getItem(key)||'[]');return saved.map(m=>m.state==='sending'?{...m,state:'paused',error:uiText('deliveryUnknown')}:m)});
  const current=useRef(messages);current.current=messages;
  function change(fn:(list:QueuedMessage[])=>QueuedMessage[]){if(key!==queueKey())return;const next=fn(current.current);current.current=next;localStorage.setItem(key,JSON.stringify(next));setMessages(next)}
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
      for(const m of current.current){const scope=m.hostId+'/'+m.task;if(seen.has(scope))continue;seen.add(scope);if(m.state!=='queued'||restores.has(scope))continue;
        try{
          const task=await ref.current<SessionTask>('getTask',{id:m.task,hostId:m.hostId});
          if(cancelled||key!==queueKey())return;
          if(!current.current.some(v=>v.id===m.id&&v.state==='queued'))continue;
          if(restores.has(scope))continue;
          if(task.status!=='completed'&&task.status!==m.restoreFrom){if(m.error)change(list=>list.map(v=>v.id===m.id?{...v,error:undefined}:v));continue}
          change(list=>list.map(v=>v.id===m.id?{...v,state:'sending',error:undefined}:v));
          try{await ref.current('reply',{id:m.task,topic:m.topic,hostId:m.hostId,prompt:m.prompt,attachments:m.attachments,expected_idle:true});change(list=>list.filter(v=>v.id!==m.id));}
          catch(e){
            const error=workspaceError(e);
            const busy=/^HTTP 409\b.*(?:Session compaction in progress|Task is still active)/.test(error);
            change(list=>list.map(v=>v.id!==m.id?v:busy?{...v,state:'queued'}:
              {...v,state:'paused',error:m.prompt.trim()==='/compact'?compactError(error):error}));
          }
        }catch(e){if(!cancelled)change(list=>list.map(v=>v.id===m.id?{...v,error:workspaceError(e)}:v))}
      }
      draining=false;
      if(!cancelled)timer=setTimeout(drain,again?0:1200);
      again=false;
    }
    void drain();return()=>{cancelled=true;wake.current=()=>{};clearTimeout(timer)};
  },[]);
  return <Context.Provider value={{messages,draftFiles,deliveries,restore,add:m=>{change(list=>[...list,{...m,id:newId(),state:'queued'}]);wake.current()},remove:id=>change(list=>list.filter(m=>m.id!==id))}}>{children}</Context.Provider>;
}
