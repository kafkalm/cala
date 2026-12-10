import React,{useEffect,useRef,useState} from 'react';
import DOMPurify from 'dompurify';
import {FileText,Globe,Image as ImageIcon,Paperclip,X} from 'lucide-react';
import {newId} from '../../ui/newId';
import type {WorkspaceApi} from './AgentPicker';
export function useCreationAttachments(api:WorkspaceApi,hostId:string){
 const [files,setFiles]=useState<File[]>([]);
 const uploaded=useRef(new WeakMap<File,{id:string;name:string}>());
 const scope=useRef(hostId);
 if(scope.current!==hostId){uploaded.current=new WeakMap();scope.current=hostId}
 async function upload(){
   const cache=uploaded.current;
   const settled=await Promise.allSettled(files.map(async file=>{
     const existing=cache.get(file);
     if(existing)return existing;
     const data=await new Promise<string>((resolve,reject)=>{
       const reader=new FileReader();
       reader.onload=()=>resolve(String(reader.result).split(',')[1]);
       reader.onerror=()=>reject(reader.error);
       reader.readAsDataURL(file);
     });
     const result=await api<{id:string;name:string}>('uploadAttachment',{hostId,name:file.name,data});
     cache.set(file,result);
     return result;
   }));
   return settled.map(result=>{
     if(result.status==='rejected')throw result.reason;
     return result.value;
   });
 }
 return {files,setFiles,upload};
}
type AttachmentProps={
 files:File[];
 onChange:(files:File[])=>void;
 zh:boolean;
 disabled?:boolean;
 extraCount?:number;
 draftFiles?:React.ReactNode;
 children?:(pasteImages:React.ClipboardEventHandler<HTMLTextAreaElement>)=>React.ReactNode;
};
function AttachmentThumbnail({file}:{file:File}){
 const [src,setSrc]=useState('');
 useEffect(()=>{
  const url=URL.createObjectURL(file);
  setSrc(url);
  return ()=>URL.revokeObjectURL(url);
 },[file]);
 return src?<img src={src} alt="" onError={()=>setSrc('')}/>:<ImageIcon size={17}/>;
}
function FilePreview({file,html}:{file?:File;html:boolean}){
 const [content,setContent]=useState('');
 useEffect(()=>{
  setContent('');
  if(!file)return;
  const text=html||file.type.startsWith('text/')||/\.(md|markdown|txt|json|csv|ya?ml|toml|log|py|tsx?|jsx?|rs|go|sh)$/i.test(file.name);
  if(!text)return;
  let current=true;
  void file.slice(0,html?256*1024:2048).text().then(value=>{
   if(!current)return;
   if(html){
    const markup=DOMPurify.sanitize(value,{WHOLE_DOCUMENT:true,USE_PROFILES:{html:true},FORBID_TAGS:['meta','link','base','form']});
    const policy='<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:">';
    setContent('<!doctype html>'+policy+markup);
   }else setContent(value.trim());
  }).catch(()=>{});
  return ()=>{current=false};
 },[file,html]);
 if(content&&html)return <iframe className="attachment-page" sandbox="" referrerPolicy="no-referrer" tabIndex={-1} title={file?.name} srcDoc={content}/>;
 if(content)return <span className="attachment-excerpt">{content}</span>;
 return <FileText size={23}/>;
}
type TopicAttachmentProps={
 name:string;
 file?:File;
 notice?:string;
 zh:boolean;
 disabled:boolean;
 onRemove:()=>void;
};
export function TopicAttachment({name,file,notice,zh,disabled,onRemove}:TopicAttachmentProps){
 const image=file?.type.startsWith('image/');
 const html=file?.type==='text/html'||/\.html?$/i.test(name);
 const Icon=html?Globe:FileText;
 return <div className="creation-attachment" data-image={image||undefined} title={name}>
  <span className="attachment-preview" aria-hidden="true" inert>
   {image&&file?<AttachmentThumbnail file={file}/>:<FilePreview file={file} html={html}/>}
  </span>
  <span className="attachment-caption"><Icon size={14}/><span>{name}</span>{notice&&<small>{notice}</small>}</span>
  <button type="button" disabled={disabled} aria-label={(zh?'移除 ':'Remove ')+name} onClick={onRemove}><X size={13}/></button>
 </div>;
}
export function CreationAttachments({files,onChange,zh,disabled=false,extraCount=0,draftFiles,children}:AttachmentProps){
 const input=useRef<HTMLInputElement>(null),[error,setError]=useState('');
 const tileKeys=useRef(new WeakMap<File,string>());
 function addFiles(added:File[]){
  if(extraCount+files.length+added.length>8||added.some(file=>file.size>8*1024*1024)){
   setError(zh?'最多 8 个附件，每个不超过 8 MiB。':'Up to 8 attachments, 8 MiB each.');
   return;
  }
  setError('');
  for(const file of added)tileKeys.current.set(file,newId());
  onChange([...files,...added]);
 }
 function pasteImages(event:React.ClipboardEvent<HTMLTextAreaElement>){
  const clipboard=event.clipboardData;
  const files=clipboard.files.length?Array.from(clipboard.files):Array.from(clipboard.items)
   .filter(item=>item.kind==='file')
   .map(item=>item.getAsFile())
   .filter((file):file is File=>file!==null);
  const images=files.filter(file=>file.type.startsWith('image/'));
  if(!images.length||disabled)return;
  // Let the textarea insert any accompanying plain text at the current selection.
  if(!clipboard.getData('text/plain'))event.preventDefault();
  addFiles(images);
 }
 const attachLabel=zh?'添加附件':'Add attachment';
 const picker=<>
  <button type="button" className={children?'topic-attach-button':'settings-button'} aria-label={children?attachLabel:undefined} title={children?attachLabel:undefined} disabled={disabled} onClick={()=>input.current?.click()}>
   <Paperclip aria-hidden="true" size={16}/>{!children&&(zh?'附件':'Attach')}
  </button>
  <input hidden multiple type="file" ref={input} onChange={e=>{const added=Array.from(e.target.files||[]);e.target.value='';addFiles(added)}}/>
 </>;
 const chips=files.map((file,i)=>{
  const remove=()=>onChange(files.filter((_,n)=>n!==i));
  if(children)return <TopicAttachment key={tileKeys.current.get(file)??i} file={file} name={file.name} zh={zh} disabled={disabled} onRemove={remove}/>;
  return <span className="creation-attachment" key={i}>
   <span title={file.name}>{file.name}</span>
   <button type="button" disabled={disabled} aria-label={(zh?'移除 ':'Remove ')+file.name} onClick={remove}><X size={13}/></button>
  </span>;
 });
 return <>{children?<div className="topic-compose-field">
  <div className="topic-attachment-tray">{chips}{draftFiles}</div>
  {children(pasteImages)}
  {picker}
 </div>:<div className="creation-attachments">{picker}{chips}</div>}
 {error&&<p className="topic-create-error" role="alert">{error}</p>}</>;
}
