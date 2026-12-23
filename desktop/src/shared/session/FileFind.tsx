import { matches } from '../shortcuts';
import {literal, renderedMatches} from '../../ui/textMatches';
import {useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {ArrowDown,ArrowUp,Search,X} from 'lucide-react';
import {uiText} from '../../i18n';

export type SourceFind={positions:number[];length:number;index:number};

export function useFileFind(active:boolean,mode:string,text:string,patch?:unknown){
  const [open,setOpen]=useState(false);
  const [query,setQuery]=useState('');
  const [index,setIndex]=useState(0);
  const [ranges,setRanges]=useState<Range[]>([]);
  const button=useRef<HTMLButtonElement>(null);
  const input=useRef<HTMLInputElement>(null);
  const code=mode==='edit'||mode==='source';
  const term=open&&active?query:'';
  const positions=useMemo(()=>{
    if(!code||!term)return [];
    const body=text.replace(/\r\n?/g,'\n');
    return Array.from(body.matchAll(literal(term)),m=>m.index);
  },[code,term,text]);
  useLayoutEffect(()=>{
    const panel=button.current?.closest('.tool-panel');
    const root=panel?.querySelector<HTMLElement>(mode==='diff'?'.file-diff':'.tool-document-scroll');
    setRanges(!code&&term&&root?renderedMatches(root,term,'button,.file-hunk,.patch-line>i,.patch-line b,.message-code-bar'):[]);
  },[code,mode,term,patch,text]);
  const count=code?positions.length:ranges.length;
  const current=Math.min(index,Math.max(0,count-1));
  const source=useMemo(()=>code&&term?{positions,length:term.length,index:current}:undefined,[positions,term,code,current]);
  useLayoutEffect(()=>{
    if(code||!term||!ranges.length||!CSS.highlights)return;
    const other=new Highlight();
    for(const r of ranges)other.add(r);
    CSS.highlights.set('cala-file-match',other);
    return ()=>{CSS.highlights.delete('cala-file-match')};
  },[code,term,ranges]);
  useLayoutEffect(()=>{
    const hit=ranges[current];
    if(code||!term||!hit||!CSS.highlights)return;
    const mark=new Highlight(hit);
    mark.priority=1;
    CSS.highlights.set('cala-file-current',mark);
    const scroller=hit.startContainer.parentElement?.closest<HTMLElement>('.tool-document-scroll,.file-diff');
    if(scroller){
      const box=hit.getBoundingClientRect(),pane=scroller.getBoundingClientRect();
      if(box.top<pane.top||box.bottom>pane.bottom)scroller.scrollTop+=box.top-pane.top-pane.height/2;
      if(box.left<pane.left||box.right>pane.right)scroller.scrollLeft+=box.left-pane.left-pane.width/2;
    }
    return ()=>{CSS.highlights.delete('cala-file-current')};
  },[code,term,ranges,current]);
  function show(){
    setOpen(true);
    input.current?.select();
  }
  function close(){
    setOpen(false);
    const editor=button.current?.closest('.tool-panel')?.querySelector<HTMLElement>('.file-code:not([hidden]) .cm-content');
    (editor??button.current)?.focus({preventScroll:true});
  }
  useEffect(()=>{
    if(!active)return;
    const key=(e:KeyboardEvent)=>{
      if(e.isComposing||document.querySelector('.base-dialog,.base-popup[data-open]'))return;
      if(matches('find',e)){
        if(e.defaultPrevented || (e.target instanceof Element && e.target.closest('.session-chat-pane')))return;
        e.preventDefault();show();
      }else if(open&&e.key==='Escape'&&button.current?.closest('.tool-panel')?.contains(e.target as Node)){
        e.preventDefault();e.stopPropagation();close();
      }
    };
    window.addEventListener('keydown',key,true);
    return ()=>window.removeEventListener('keydown',key,true);
  },[active,open]);
  const move=(step:number)=>{if(count)setIndex((current+step+count)%count)};
  const label=uiText('findInFile');
  const trigger=<button type="button" className="file-find-trigger" aria-label={label} title={label}
    ref={button} aria-expanded={open} onClick={open?close:show}><Search size={15}/></button>;
  const bar=open&&<FindBar {...{label,input,query,count,current,move,close}}
    change={value=>{setQuery(value);setIndex(0)}}/>;
  return {source,trigger,bar,show};
}

export function FindBar({label,input,query,count,current,move,close,change,pending}:{
  label:string;input:React.RefObject<HTMLInputElement|null>;query:string;count:number;current:number;
  move:(step:number)=>void;close:()=>void;change:(query:string)=>void;pending?:boolean;
}){
  return <div className="file-find files-field" role="search" aria-label={label}>
    <Search size={14}/>
    <input ref={input} autoFocus aria-label={label} placeholder={label} value={query}
      onChange={e=>change(e.target.value)}
      onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing&&e.nativeEvent.keyCode!==229){e.preventDefault();move(e.shiftKey?-1:1)}}}/>
    <output aria-live="polite">{pending?'…':query&&(count?current+1+'/'+count:'0/0')}</output>
    <button type="button" disabled={!count} aria-label={uiText('previousMatch')} onClick={()=>move(-1)}><ArrowUp size={15}/></button>
    <button type="button" disabled={!count} aria-label={uiText('nextMatch')} onClick={()=>move(1)}><ArrowDown size={15}/></button>
    <button type="button" aria-label={uiText('closeNamed',{name:label})} onClick={close}><X size={15}/></button>
  </div>;
}
