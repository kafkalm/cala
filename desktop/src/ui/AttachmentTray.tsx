import {useLayoutEffect,useRef,useState} from 'react';
import {Image as ImageIcon} from 'lucide-react';

export function AttachmentThumbnail({file}:{file:File}){
  const [src,setSrc]=useState('');
  useLayoutEffect(()=>{
    const url=URL.createObjectURL(file);
    setSrc(url);
    return ()=>URL.revokeObjectURL(url);
  },[file]);
  return src?<img src={src} alt="" draggable={false} onError={()=>setSrc('')}/>:<ImageIcon size={17}/>;
}

// Share the same clipboard handling across Topic, Task and session inputs.
export function pasteImages(event:React.ClipboardEvent<HTMLTextAreaElement>,add:(images:File[])=>void){
  const clipboard=event.clipboardData;
  const files=clipboard.files.length?Array.from(clipboard.files):Array.from(clipboard.items)
    .filter(item=>item.kind==='file')
    .map(item=>item.getAsFile())
    .filter((file):file is File=>file!==null);
  const images=files.filter(file=>file.type.startsWith('image/'));
  if(!images.length)return;
  // Let the textarea insert any accompanying plain text at the current selection.
  if(!clipboard.getData('text/plain'))event.preventDefault();
  add(images);
}

// Let the shared part shrink first so numbered revisions stay distinguishable.
const characters=new Intl.Segmenter();
export function AttachmentName({name,files,notice}:{name:string;files:{name:string}[];notice?:string}){
  const others=files.filter(f=>f.name!==name);
  let split=0,previous=0;
  if(others.length)for(const {segment,index} of characters.segment(name)){
    const prefix=name.slice(0,index+segment.length);
    if(!others.some(f=>f.name.startsWith(prefix))){
      if(index>=6)split=previous;
      break;
    }
    previous=index;
  }
  return <span className="attachment-name" title={name}>
    {split>0&&<span className="attachment-prefix">{name.slice(0,split)}</span>}
    <span>{name.slice(split)}</span>
    {notice&&<span className="attachment-notice">{notice}</span>}
  </span>;
}

// Reveal new files inside the tray, without scrolling the dialogue or conversation.
export function useAttachmentTray(count:number){
  const tray=useRef<HTMLDivElement>(null),previous=useRef(count);
  useLayoutEffect(()=>{
    const el=tray.current;
    if(el&&count>previous.current)el.scrollTo({
      left:el.scrollWidth,top:el.scrollHeight,
      behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'instant':'smooth',
    });
    previous.current=count;
  },[count]);
  return tray;
}

export function focusBesideAttachment(button:HTMLButtonElement){
  const item=button.parentElement!;
  // The next tile will occupy the removed tile's visible slot.
  const target=item.nextElementSibling?.querySelector('button')??
    item.previousElementSibling?.querySelector('button')??
    button.form?.querySelector<HTMLButtonElement>('.topic-attach-button,.session-attach');
  target?.focus({preventScroll:true});
}
