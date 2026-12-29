import type {Account} from '../../api/accounts';
import type {Space,WorkspaceApi} from '../../api/workspace';
import {useCallback,useEffect,useRef,useState} from 'react';

export function radarConnections(accounts:Account[]|undefined,space:Pick<Space,'feishu_connections'|'feishu_account'>,selected:string,projectAccount?:string){
 const choices=(accounts??[]).filter(a=>!space.feishu_connections||space.feishu_connections.includes(a.id));
 const connection=choices.find(a=>a.id===selected)??choices.find(a=>a.id===space.feishu_account)??choices[0];
 return {choices,connection,hasProjectGroup:choices.some(a=>a.id===projectAccount)};
}

export type Finding={id:string;cursor:number;title:string;status:string;topic_id?:string;topic_title?:string;evidence_count:number;source_count:number;source_kinds:string[];latest_at?:number;start_error?:string};
export type Evidence={cursor:number;text:string;url?:string;source_kind:string;target:string;external_id:string;received_at?:number};
export type Radar={analysis_pending:number;analysis_id?:string;analysis_elapsed_ms?:number;project_group_account?:string;project_groups?:{target:string;account:string}[];running:boolean;auto_start:boolean;sources:{id:string;kind:string;target:string;name?:string;avatar?:string;account:string;enabled:boolean;error?:string}[];analysis_errors:{source_id:string;error:string}[]};
export function useDebounced(value:string){const [settled,setSettled]=useState(value);useEffect(()=>{const timer=setTimeout(()=>setSettled(value.trim()),300);return()=>clearTimeout(timer)},[value]);return settled}
// One in-flight page per query. Switching query discards late IPC responses.
export function useRadarPages<T extends {cursor:number}>(api:WorkspaceApi,op:string,args:object,field:'findings'|'evidence',revision=0){
 const key=JSON.stringify(args),apiRef=useRef(api);apiRef.current=api;
 const [loadedKey,setLoadedKey]=useState('');
 const [items,setItems]=useState<T[]>([]),[counts,setCounts]=useState<Record<string,number>>({}),[busy,setBusy]=useState(true),[error,setError]=useState(''),[more,setMore]=useState(true);
 const state=useRef({key:'',loading:false,cursor:undefined as number|undefined,more:true,loaded:0,refreshCount:0});
 const load=useCallback(async()=>{
   const current=state.current;
   if(current.loading||!current.more)return;
   current.loading=true;setBusy(true);setError('');
   try{
     const fresh=current.cursor===undefined;
     const rows:T[]=[];
     let cursor=current.cursor,totals:Record<string,number>|undefined;
     do{
       const result=await apiRef.current<any>(op,{...JSON.parse(key),before:cursor,limit:40});
       if(state.current!==current)return;
       rows.push(...result[field]);
       if(cursor===undefined)totals=result.counts;
       cursor=result.next_cursor??undefined;
     }while(cursor!==undefined&&rows.length<current.refreshCount);
     setItems(old=>{
       if(fresh)return rows;
       const seen=new Set(old.map(row=>row.cursor));
       return [...old,...rows.filter(row=>!seen.has(row.cursor))];
     });
     setLoadedKey(key);
     if(totals)setCounts(totals);
     current.loaded=(fresh?0:current.loaded)+rows.length;
     current.refreshCount=0;
     current.cursor=cursor;current.more=cursor!==undefined;setMore(current.more);
   }catch(e){if(state.current===current)setError(String(e))}
   finally{if(state.current===current){current.loading=false;setBusy(false)}}
 },[key,op,field]);
 useEffect(()=>{
   const previous=state.current;
   const refreshCount=previous.key===key?previous.loaded:0;
   state.current={key,loading:false,cursor:undefined,more:true,loaded:refreshCount,refreshCount};
   if(!refreshCount){setItems([]);setMore(true)}
   void load();
   return()=>{state.current={...state.current}};
 },[key,revision,load]);
 const ready=loadedKey===key;
 // The totals belong to the search, regardless of the selected status.
 const sameSearch=ready||!!loadedKey&&JSON.parse(loadedKey).q===JSON.parse(key).q;
 return {items:ready?items:[],counts:sameSearch?counts:{},busy:!ready&&!error||busy,error,more,load,ready};
}
