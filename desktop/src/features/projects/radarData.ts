import {useCallback,useEffect,useRef,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
export type Finding={id:string;cursor:number;title:string;status:string;topic_id?:string;topic_title?:string;evidence_count:number;source_count:number;source_kinds:string[];latest_at?:number;start_error?:string};
export type Evidence={cursor:number;text:string;url?:string;source_kind:string;target:string;external_id:string;received_at?:number};
export type Radar={running:boolean;auto_start:boolean;sources:{id:string;kind:string;target:string;account:string;enabled:boolean;error?:string}[];analysis_errors:{source_id:string;error:string}[]};
export function useDebounced(value:string){const [settled,setSettled]=useState(value);useEffect(()=>{const timer=setTimeout(()=>setSettled(value.trim()),300);return()=>clearTimeout(timer)},[value]);return settled}
// One in-flight page per query. Switching query discards late IPC responses.
export function useRadarPages<T extends {cursor:number}>(api:WorkspaceApi,op:string,args:object,field:'findings'|'evidence',revision=0){
 const key=JSON.stringify(args),requestKey=JSON.stringify([key,revision]),apiRef=useRef(api);apiRef.current=api;
 const [loadedKey,setLoadedKey]=useState('');
 const [items,setItems]=useState<T[]>([]),[counts,setCounts]=useState<Record<string,number>>({}),[busy,setBusy]=useState(true),[error,setError]=useState(''),[more,setMore]=useState(true);
 const state=useRef({generation:0,loading:false,cursor:undefined as number|undefined,more:true});
 const load=useCallback(async()=>{
  const current=state.current;if(current.loading||!current.more)return;
  current.loading=true;setBusy(true);setError('');
  try{const result=await apiRef.current<any>(op,{...JSON.parse(key),before:current.cursor,limit:40});
   if(state.current!==current)return;
   setItems(old=>{const seen=new Set(old.map(r=>r.cursor));return [...old,...result[field].filter((r:T)=>!seen.has(r.cursor))]});
   setLoadedKey(requestKey);
   if(result.counts)setCounts(result.counts);
   current.cursor=result.next_cursor??undefined;current.more=result.next_cursor!=null;setMore(current.more);
  }catch(e){if(state.current===current)setError(String(e))}finally{if(state.current===current){current.loading=false;setBusy(false)}}
 },[key,op,field,requestKey]);
 useEffect(()=>{state.current={generation:state.current.generation+1,loading:false,cursor:undefined,more:true};setItems([]);setCounts({});setMore(true);void load();return()=>{state.current={...state.current,generation:state.current.generation+1}}},[load]);
 return {items:loadedKey===requestKey?items:[],counts,busy:loadedKey!==requestKey&&!error||busy,error,more,load,ready:loadedKey===requestKey};
}
