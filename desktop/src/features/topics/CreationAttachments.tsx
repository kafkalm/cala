import React,{useRef,useState} from 'react';
import {Paperclip,X} from 'lucide-react';
import type {WorkspaceApi} from './AgentPicker';
export function useCreationAttachments(api:WorkspaceApi,hostId:string){
 const [files,setFiles]=useState<File[]>([]);
 const uploaded=useRef(new Map<File,{id:string;name:string}>());
 const scope=useRef(hostId);if(scope.current!==hostId){uploaded.current.clear();scope.current=hostId}
 async function upload(){return Promise.all(files.map(async file=>{const existing=uploaded.current.get(file);if(existing)return existing;const data=await new Promise<string>((resolve,reject)=>{const r=new FileReader();r.onload=()=>resolve(String(r.result).split(',')[1]);r.onerror=()=>reject(r.error);r.readAsDataURL(file)});const result=await api<{id:string;name:string}>('uploadAttachment',{hostId,name:file.name,data});uploaded.current.set(file,result);return result}))}
 return {files,setFiles,upload};
}
export function CreationAttachments({files,onChange,zh,disabled=false,extraCount=0}:{files:File[];onChange:(files:File[])=>void;zh:boolean;disabled?:boolean;extraCount?:number}){
 const input=useRef<HTMLInputElement>(null),[error,setError]=useState('');
 return <div className="creation-attachments"><button type="button" className="settings-button" disabled={disabled} onClick={()=>input.current?.click()}><Paperclip size={16}/>{zh?'附件':'Attach'}</button><input hidden multiple type="file" ref={input} onChange={e=>{const added=Array.from(e.target.files||[]);e.target.value='';if(extraCount+files.length+added.length>8||added.some(f=>f.size>8*1024*1024)){setError(zh?'最多 8 个附件，每个不超过 8 MiB。':'Up to 8 attachments, 8 MiB each.');return}setError('');onChange([...files,...added])}}/>{files.map((file,i)=><span className="creation-attachment" key={i}><span title={file.name}>{file.name}</span><button type="button" disabled={disabled} aria-label={(zh?'移除 ':'Remove ')+file.name} onClick={()=>onChange(files.filter((_,n)=>n!==i))}><X size={14}/></button></span>)}{error&&<p role="alert">{error}</p>}</div>
}
