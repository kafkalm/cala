import {uiText} from '../../i18n';
import {scopedKey} from '../../api/mobileCache';
import {workspaceError} from '../../api/workspace';
import type {DraftAttachment} from '../../api/attachments';
import {newId} from '../../ui/newId';
import React,{createContext,useContext,useEffect,useRef,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import type {SessionTask} from './transcript';
export type SendMode='steer'|'queue';
export type QueuedMessage={id:string;task:string;topic:string;hostId:string;prompt:string;attachments?:{id:string;name:string}[];state:'queued'|'sending'|'paused';error?:string};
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
export function SessionMessaging({api,children}:{api:WorkspaceApi;children:React.ReactNode}){
  // Keep unsent files and in-flight replies across task switches within this workspace.
  const [draftFiles]=useState(()=>new Map<string,DraftAttachment[]>());
  const [deliveries]=useState(()=>new Map<string,Delivery>());
  const queueKey=() => scopedKey('cala.session.queue.'+'host');
  const key=queueKey(),ref=useRef(api);ref.current=api;
  const [messages,setMessages]=useState<QueuedMessage[]>(()=>{const saved:QueuedMessage[]=JSON.parse(localStorage.getItem(key)||'[]');return saved.map(m=>m.state==='sending'?{...m,state:'paused',error:uiText('deliveryUnknown')}:m)});
  const current=useRef(messages);current.current=messages;
  function change(fn:(list:QueuedMessage[])=>QueuedMessage[]){if(key!==queueKey())return;const next=fn(current.current);current.current=next;localStorage.setItem(key,JSON.stringify(next));setMessages(next)}
  useEffect(()=>{let cancelled=false,timer:ReturnType<typeof setTimeout>;
    async function drain(){
      const seen=new Set<string>();
      for(const m of current.current){const scope=m.hostId+'/'+m.task;if(seen.has(scope))continue;seen.add(scope);if(m.state!=='queued')continue;
        try{
          const task=await ref.current<SessionTask>('getTask',{id:m.task,hostId:m.hostId});
          if(cancelled||key!==queueKey())return;
          if(!current.current.some(v=>v.id===m.id&&v.state==='queued'))continue;
          if(task.status!=='completed'){if(m.error)change(list=>list.map(v=>v.id===m.id?{...v,error:undefined}:v));continue}
          change(list=>list.map(v=>v.id===m.id?{...v,state:'sending',error:undefined}:v));
          try{await ref.current('reply',{id:m.task,topic:m.topic,hostId:m.hostId,prompt:m.prompt,attachments:m.attachments,expected_idle:true});change(list=>list.filter(v=>v.id!==m.id));}
          catch(e){change(list=>list.map(v=>v.id===m.id?{...v,state:'paused',error:workspaceError(e)}:v));}
        }catch(e){if(!cancelled)change(list=>list.map(v=>v.id===m.id?{...v,error:workspaceError(e)}:v))}
      }
      if(!cancelled)timer=setTimeout(drain,1200);
    }
    void drain();return()=>{cancelled=true;clearTimeout(timer)};
  },[]);
  return <Context.Provider value={{messages,draftFiles,deliveries,add:m=>change(list=>[...list,{...m,id:newId(),state:'queued'}]),remove:id=>change(list=>list.filter(m=>m.id!==id))}}>{children}</Context.Provider>;
}
