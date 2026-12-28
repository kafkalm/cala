import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import DOMPurify from 'dompurify';
import {FileText,Globe,Paperclip,X} from 'lucide-react';
import {AttachmentName,AttachmentThumbnail,focusBesideAttachment,pasteImages,useAttachmentTray} from '../../ui/AttachmentTray';
import {addAttachments,needsFile,type DraftAttachment} from '../../api/attachments';
import {newId} from '../../ui/newId';
type AttachmentProps={
 history?:React.ReactNode;
 files:DraftAttachment[];
 onChange:(files:DraftAttachment[])=>void;
 onError:(message:string)=>void;
 disabled?:boolean;
 children:(pasteImages:React.ClipboardEventHandler<HTMLTextAreaElement>)=>React.ReactNode;
};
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
 files:{name:string}[];
 file?:File;
 notice?:string;
 disabled:boolean;
 onRemove:()=>void;
};
function TopicAttachment({name,files,file,notice,disabled,onRemove}:TopicAttachmentProps){
 const image=file?.type.startsWith('image/');
 const html=file?.type==='text/html'||/\.html?$/i.test(name);
 const Icon=html?Globe:FileText;
 return <div className="creation-attachment" data-image={image||undefined} title={name}>
  <span className="attachment-preview" aria-hidden="true" inert>
   {image&&file?<AttachmentThumbnail file={file}/>:<FilePreview file={file} html={html}/>}
  </span>
  <span className="attachment-caption"><Icon size={14}/><AttachmentName name={name} files={files}/>{notice&&<small>{notice}</small>}</span>
  <button type="button" disabled={disabled} aria-label={uiText('removePrefix')+name} onClick={e=>{focusBesideAttachment(e.currentTarget);onRemove()}}><X size={13}/></button>
 </div>;
}
export function CreationAttachments({history,files,onChange,onError,disabled=false,children}:AttachmentProps){
 const input=useRef<HTMLInputElement>(null);
 const tray=useAttachmentTray(files.length);
 const [tileKeys]=useState(()=>new WeakMap(files.map(item=>[item,newId()] as const)));
 function addFiles(added:File[]){
  const next=addAttachments(files,added);
  if(!next){
   onError(uiText('upTo8Attachments8MiBEach'));
   return;
  }
  for(const item of next)if(!tileKeys.has(item))tileKeys.set(item,newId());
  onChange(next);
 }
 const attachLabel=uiText('addAttachment');
 return <div className="topic-compose-field">
  <div ref={tray} className="topic-attachment-tray">
   {files.map((item,i)=><TopicAttachment key={tileKeys.get(item)}
     file={item.file} files={files} name={item.name} disabled={disabled} notice={needsFile(item)?uiText('selectAgainLabel'):undefined}
     onRemove={()=>onChange(files.filter((_,n)=>n!==i))}/>)}
  </div>
  {children(event=>{if(!disabled)pasteImages(event,addFiles)})}
  <div className="topic-attach-actions">
  <button type="button" className="topic-attach-button" aria-label={attachLabel} title={attachLabel}
    disabled={disabled||(files.length>=8&&!files.some(needsFile))} onClick={()=>input.current?.click()}>
   <Paperclip aria-hidden="true" size={16}/>
  </button>
  {history}</div>
  <input hidden multiple type="file" ref={input} onChange={e=>{const added=Array.from(e.target.files||[]);e.target.value='';addFiles(added)}}/>
 </div>;
}
