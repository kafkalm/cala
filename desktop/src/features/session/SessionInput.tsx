import React,{useEffect,useId,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {CornerDownLeft,FileText,Folder,LoaderCircle,Sparkles} from 'lucide-react';
import {uiText} from '../../i18n';
import {frontmatter} from './frontmatter';
import {continuation,insertChoice,skillChoices,tokenAt,type Choice} from './completion';
import type {WorkspaceApi} from '../topics/AgentPicker';

type Props={
  composer:React.RefObject<HTMLTextAreaElement|null>;api:WorkspaceApi;taskId:string;agent:string;
  turn?:string;draft:string;setDraft:(value:string)=>void;send:()=>void;compact?:boolean;
  disabled:boolean;label:string;paste:React.ClipboardEventHandler<HTMLTextAreaElement>;
};
type Files={entries:{path:string;directory:boolean}[];cursor?:string};

async function readSkills(api:WorkspaceApi,id:string){
  const {headers}=await api<{headers:string[]}>('sessionSkills',{id});
  const found=new Map<string,{name:string;detail:string}>();
  for(const header of headers){
    const fields=frontmatter(header)?.fields;
    const name=fields?.find(field=>field.key==='name')?.value.trim();
    if(!name||found.has(name))continue;
    found.set(name,{name,detail:fields?.find(field=>field.key==='description')?.value.replace(/\s+/g,' ')||''});
  }
  return [...found.values()];
}

function useChoices(api:WorkspaceApi,id:string,agent:string,token:ReturnType<typeof tokenAt>){
  const call=useRef(api);call.current=api;
  const [reload,retry]=React.useReducer(n=>n+1,0);
  const [error,setError]=useState(false);
  const [skills,setSkills]=useState<Awaited<ReturnType<typeof readSkills>>>();
  const loadedAt=useRef(0);
  const [files,setFiles]=useState<Choice[]>();
  const query=token?.query||'';
  const file=token?.mark==='@';
  const lookup=!token?'':file?'@'+query:'skills';
  useLayoutEffect(()=>{
    setError(false);
    setFiles(undefined);
    if(!lookup)return;
    let stale=false;
    const request=call.current;
    if(lookup==='skills'){
      if(Date.now()-loadedAt.current<30000)return;
      readSkills(request,id).then(rows=>{
        if(!stale){loadedAt.current=Date.now();setSkills(rows)}
      }).catch(()=>{if(!stale)setError(true)});
      return ()=>{stale=true};
    }
    const q=lookup.slice(1).replace(/^"/,'');
    const timer=setTimeout(async()=>{
      let cursor:string|undefined;
      try{
        const rows:Choice[]=[];
        const search=q&&!q.endsWith('/')?{mode:'name',q}:{path:q.replace(/\/$/,'')};
        do{
          const page:Files=await request('sessionFiles',cursor?{id,cursor}:{id,...search});
          cursor=page.cursor;
          if(stale)return;
          for(const {path,directory} of page.entries){
            const split=path.lastIndexOf('/')+1;
            const target=path+(directory?'/':'');
            rows.push({name:path.slice(split),detail:path.slice(0,split),directory,insert:'@'+(/\s/.test(target)?JSON.stringify(target).slice(0,directory?-1:undefined):target)});
          }
          if(rows.length)setFiles(rows.slice(0,200));
        }while(cursor&&rows.length<200);
        if(!rows.length)setFiles([]);
      }catch{if(!stale)setError(true)}
      finally{if(cursor)void request('sessionFiles',{id,cursor,cancel:true}).catch(()=>{})}
    },q?120:0);
    return ()=>{stale=true;clearTimeout(timer)};
  },[id,agent,lookup,reload]);
  const choices=useMemo(()=>file?files:skills&&token?skillChoices(skills,query,agent):undefined,[files,skills,query,agent,!!token,file]);
  return {choices,error,retry};
}

export function SessionInput({composer,api,taskId,agent,turn,draft,setDraft,send,compact,disabled,label,paste}:Props){
  const id=useId(),list=useRef<HTMLDivElement>(null);
  const [caret,setCaret]=useState(-1),[dismissed,dismiss]=useState(false),[composing,compose]=useState(false);
  const compositionEnd=useRef(-Infinity),nextCaret=useRef<number|null>(null);
  const [selected,select]=useState(0);
  const [prediction,setPrediction]=useState<{turn:string;text:string}>();
  const call=useRef(api);call.current=api;
  useEffect(()=>{
    if(!turn)return;
    let stale=false;
    call.current<{text:string|null}>('sessionPrediction',{id:taskId,turn}).then(({text})=>{
      if(!stale&&text)setPrediction({turn,text});
    }).catch(()=>{}); // Suggestions never interrupt sending.
    return ()=>{stale=true};
  },[taskId,turn]);
  const active=!dismissed&&!composing&&caret>=0;
  const token=active?tokenAt(draft,caret):undefined;
  const ghost=active&&!token&&caret===draft.length&&prediction&&prediction.turn===turn?continuation(draft,prediction.text):'';
  const {choices,error,retry}=useChoices(api,taskId,agent,token);
  const current=error?undefined:choices?.[selected];
  const [limit,setLimit]=useState(40);
  useLayoutEffect(()=>{
    const pos=nextCaret.current;
    if(pos===null)return;
    nextCaret.current=null;
    const field=composer.current!;
    field.focus({preventScroll:true});
    field.setSelectionRange(pos,pos);
    if(pos===draft.length)field.scrollTop=field.scrollHeight;
  },[draft,composer,dismissed]);
  useLayoutEffect(()=>{
    if(token&&current)list.current?.querySelector('[aria-selected=true]')?.scrollIntoView({block:'nearest'});
  },[selected,!!current,token?.query]);
  function position(field:HTMLTextAreaElement){
    setCaret(field===document.activeElement&&field.selectionStart===field.selectionEnd?field.selectionEnd:-1);
  }
  function accept(choice?:Choice){
    const result=choice&&token?insertChoice(draft,token,choice):{value:draft+ghost,caret:draft.length+ghost.length};
    nextCaret.current=result.caret;
    setDraft(result.value);setCaret(result.caret);select(0);
    dismiss(!choice?.directory);
  }
  return <>
    {token&&<Popover.Root open modal={false}>
      <Popover.Portal container={composer.current?.closest<HTMLElement>('.workspace-app')}>
        <Popover.Positioner anchor={composer.current?.form} className="compose-positioner" side="top" align="start" sideOffset={8}>
          <Popover.Popup initialFocus={false} finalFocus={false} className="compose-suggestions" data-compact={compact} id={id} role="listbox" ref={list} aria-label={label}
            onMouseDown={e=>e.preventDefault()}
            onScroll={e=>{const el=e.currentTarget;if(el.scrollTop+el.clientHeight>=el.scrollHeight-80&&choices&&choices.length>limit)setLimit(limit+40)}}>
            {error?<button type="button" tabIndex={-1} onClick={retry}>{uiText('retry')}</button>:
              !choices?<span role="status"><LoaderCircle size={15}/>{uiText('loading')}</span>:
              !choices.length?<span role="status">{uiText('noResults')}</span>:
              choices.slice(0,limit).map((item,i)=>{
                const Icon=token.mark!=='@'?Sparkles:item.directory?Folder:FileText;
                return <button type="button" key={item.insert} id={id+'-'+i} role="option" aria-selected={i===selected} tabIndex={-1}
                  title={[item.name,item.detail].filter(Boolean).join(' · ')}
                  onMouseMove={()=>select(i)} onClick={()=>accept(item)}>
                  <Icon size={16}/><b>{token.mark==='@'?'':token.mark}{item.name}</b>
                  {item.detail&&<small>{item.detail}</small>}{i===selected&&<CornerDownLeft size={14}/>}
                </button>
              })}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>}
    <div className="compose-field">
      <textarea ref={composer} disabled={disabled} rows={compact?1:2} aria-label={label} placeholder={label} value={draft}
        aria-autocomplete="both" aria-describedby={ghost?id+'-next':undefined} aria-controls={token?id:undefined} aria-activedescendant={token&&current?id+'-'+selected:undefined}
        onFocus={e=>{position(e.currentTarget);dismiss(false)}} onBlur={()=>setCaret(-1)}
        onSelect={e=>position(e.currentTarget)} onPaste={paste}
        onCompositionStart={()=>compose(true)} onCompositionEnd={e=>{compositionEnd.current=e.timeStamp;compose(false);position(e.currentTarget)}}
        onChange={e=>{setDraft(e.target.value);position(e.currentTarget);dismiss(false);select(0);setLimit(40)}}
        onKeyDown={e=>{
          if(composing||e.nativeEvent.isComposing||e.nativeEvent.keyCode===229){e.stopPropagation();return}
          const plain=!e.shiftKey&&!e.altKey&&!e.ctrlKey&&!e.metaKey;
          if(e.key==='Escape'&&(token||ghost)){
            e.preventDefault();e.stopPropagation();dismiss(true);return;
          }
          if(e.key==='Enter'&&Math.abs(e.timeStamp-compositionEnd.current)<50){e.preventDefault();return}
          if(plain&&token&&error&&e.key==='Enter'){e.preventDefault();if(!e.repeat)retry();return}
          if(plain&&token&&choices?.length&&['ArrowDown','ArrowUp'].includes(e.key)){
            e.preventDefault();
            const i=(selected+(e.key==='ArrowDown'?1:-1)+choices.length)%choices.length;
            select(i);setLimit(n=>Math.max(n,i+1));return;
          }
          if(plain&&((token&&current&&(e.key==='Enter'||e.key==='Tab'))||(ghost&&e.key==='Tab'))){
            e.preventDefault();if(!e.repeat)accept(token?current:undefined);return;
          }
          if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();if(!e.repeat&&!(token&&!choices&&!error))send()}
        }}/>
      {ghost&&<div className="compose-ghost">
        <span aria-hidden="true">{draft}</span><span id={id+'-next'} className="compose-tail" onMouseDown={e=>e.preventDefault()} onClick={()=>accept()}>{ghost}<kbd>{compact?'↹':'Tab'}</kbd></span>
      </div>}
    </div>
  </>
}
