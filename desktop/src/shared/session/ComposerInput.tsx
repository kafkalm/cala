import {fileDragType,fileReference,insertFiles,type FileEntry} from './fileActions';
import { matches } from '../shortcuts';
import type {WorkspaceApi} from '../../api/workspace';
import React,{useEffect,useId,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {ArrowRightToLine,CornerDownLeft,Eraser,FileText,Folder,GitBranch,LoaderCircle,Sparkles} from 'lucide-react';
import {uiText} from '../../i18n';
import {frontmatter} from './frontmatter';
import {commandChoice,continuation,insertChoice,skillChoices,tokenAt,type Choice,type NativeCommand} from './completion';

type ProjectContext={optional?:boolean;id:string;hostId:string;providerId?:string};
type Props={
  composer:React.RefObject<HTMLTextAreaElement|null>;api:WorkspaceApi;agent:string;
  commandRevision?:string;
  recall?:()=>Promise<string|undefined>;draft:string;setDraft:(value:string)=>void;rows?:number;tabHint?:string;multiline?:boolean;
  disabled:boolean;label:string;placeholder?:string;paste:React.ClipboardEventHandler<HTMLTextAreaElement>;
  commands?:boolean;
}&(
  | {taskId:string;turn?:string;send:()=>void;openSide?:()=>void;project?:never}
  | {project:ProjectContext;taskId?:never;turn?:never;send?:never;openSide?:never}
);
type Files={entries:{path:string;directory:boolean}[];cursor?:string};

async function readSkills(api:WorkspaceApi,id:string,agent:string,project?:ProjectContext){
  const {headers,commands}=await api<{headers:string[];commands?:NativeCommand[]}>(project?'projectSkills':'sessionSkills',project
    ?{id,hostId:project.hostId,agent,...(project.providerId?{provider_id:project.providerId}:{})}
    :{id});
  const found=new Map<string,{name:string;detail:string}>();
  for(const header of headers){
    const fields=frontmatter(header)?.fields;
    const name=fields?.find(field=>field.key==='name')?.value.trim();
    if(!name||found.has(name))continue;
    found.set(name,{name,detail:fields?.find(field=>field.key==='description')?.value.replace(/\s+/g,' ')||''});
  }
  return {skills:[...found.values()],commands};
}

function useChoices(api:WorkspaceApi,id:string,agent:string,token:ReturnType<typeof tokenAt>,project?:ProjectContext,commandRevision?:string){
  const call=useRef(api);call.current=api;
  const [reload,retry]=React.useReducer(n=>n+1,0);
  const [error,setError]=useState(false);
  const [skills,setSkills]=useState<Awaited<ReturnType<typeof readSkills>>>();
  const loadedAt=useRef(0);
  useLayoutEffect(()=>{
    loadedAt.current=0;
    setSkills(undefined);
  },[id,agent,project?.hostId,project?.providerId,commandRevision]);
  const [files,setFiles]=useState<Choice[]>();
  const query=token?.query||'';
  const file=token?.mark==='@';
  const lookup=!token?'':file?'@'+query:'skills';
  useLayoutEffect(()=>{
    setError(false);
    setFiles(undefined);
    if(!lookup||!id)return;
    let stale=false;
    const request=call.current;
    if(lookup==='skills'){
      if(Date.now()-loadedAt.current<30000)return;
      readSkills(request,id,agent,project).then(rows=>{
        if(!stale){loadedAt.current=Date.now();setSkills(rows)}
      }).catch(()=>{if(!stale)setError(true)});
      return ()=>{stale=true};
    }
    const q=lookup.slice(1).replace(/^"/,'');
    const filesOp=project?'projectFiles':'sessionFiles';
    const target=project?{id,hostId:project.hostId}:{id,existing_only:true};
    const timer=setTimeout(async()=>{
      let cursor:string|undefined;
      try{
        const rows:Choice[]=[];
        const search=q&&!q.endsWith('/')?{mode:'name',q}:{path:q.replace(/\/$/,'')};
        do{
          const page:Files=await request(filesOp,{...target,...(cursor?{cursor}:search)});
          cursor=page.cursor;
          if(stale)return;
          for(const {path,directory} of page.entries){
            const split=path.lastIndexOf('/')+1;
            rows.push({name:path.slice(split),detail:path.slice(0,split),directory,insert:fileReference({path,directory},true)});
          }
          if(rows.length)setFiles(rows.slice(0,200));
        }while(cursor&&rows.length<200);
        if(!rows.length)setFiles([]);
      }catch{if(!stale)setError(true)}
      finally{if(cursor)void request(filesOp,{...target,cursor,cancel:true}).catch(()=>{})}
    },q?120:0);
    return ()=>{stale=true;clearTimeout(timer)};
  },[id,agent,project?.hostId,project?.providerId,lookup,reload,commandRevision]);
  const slash=token?.mark==='/'&&token.start===0;
  const choices=useMemo(()=>file?files:skills&&token?
    skillChoices(skills.skills,query,agent,slash?skills.commands:undefined):undefined,[files,skills,query,agent,!!token,file,slash]);
  return {choices,error,retry};
}

export function ComposerInput({composer,recall,api,taskId,project,agent,turn,commandRevision,draft,setDraft,send,openSide,commands:allowCommands=true,multiline,rows=2,tabHint="Tab",disabled,label,placeholder,paste}:Props){
  const id=useId(),list=useRef<HTMLDivElement>(null);
  const [caret,setCaret]=useState(-1),[dismissed,dismiss]=useState(false),[composing,compose]=useState(false);
  const compositionEnd=useRef(-Infinity),nextCaret=useRef<number|null>(null);
  const [selected,select]=useState(0);
  const [prediction,setPrediction]=useState<{turn:string;text:string}>();
  const call=useRef(api);call.current=api;
  useEffect(()=>{
    dismiss(false);
    if(!turn)return;
    let stale=false;
    call.current<{text:string|null}>('sessionPrediction',{id:taskId,turn}).then(({text})=>{
      if(!stale&&text)setPrediction({turn,text});
    }).catch(()=>{}); // Suggestions never interrupt sending.
    return ()=>{stale=true};
  },[taskId,turn]);
  const active=!disabled&&!dismissed&&!composing&&!!(project?project.id:taskId);
  const token=active?tokenAt(draft,caret):undefined;
  const ghost=active&&!token&&(!draft||caret===draft.length)&&prediction&&prediction.turn===turn?continuation(draft,prediction.text):'';
  useLayoutEffect(()=>{
    const field=composer.current;
    if(ghost&&!draft&&!multiline&&field?.closest('.session-page')===document.activeElement)
      field.focus({preventScroll:true});
  },[ghost,draft,multiline,composer]);
  const lookup=useChoices(api,project?project.id:taskId,agent,token,project,commandRevision);
  const side=allowCommands&&openSide&&commandChoice(token,'side',uiText('sideChat'));
  const context=allowCommands&&send&&token?.end===draft.length?token:undefined;
  const clear=commandChoice(context,'clear',uiText('clearContext'));
  const compact=commandChoice(context,'compact',uiText('compact'));
  const commands=[side,clear,compact].filter((item):item is Choice=>!!item);
  const choices=commands.length?[...commands,...(lookup.choices||[]).filter(item=>!commands.some(cmd=>cmd.insert===item.insert))]:lookup.choices;
  const error=!commands.length&&lookup.error,retry=lookup.retry;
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
  function accept(choice?:Choice,submit=true){
    if(submit&&choice&&(choice===clear||choice===compact)&&draft===choice.insert){dismiss(true);send?.();return}
    if(side&&choice===side&&token?.end===draft.length){dismiss(true);openSide?.();return}
    const result=choice&&token?insertChoice(draft,token,choice):{value:draft+ghost,caret:draft.length+ghost.length};
    nextCaret.current=result.caret;
    setDraft(result.value);setCaret(result.caret);select(0);
    dismiss(!choice?.directory);
  }
  const dragType=taskId&&fileDragType(taskId);
  const field=<textarea ref={composer} disabled={disabled} rows={project?undefined:rows} className={project?'topic-intent':undefined} required={!!project&&!project.optional}
        aria-label={label} placeholder={ghost?undefined:placeholder??label} value={draft}
        aria-autocomplete={project?'list':'both'} aria-describedby={ghost?id+'-next':undefined} aria-controls={token?id:undefined} aria-activedescendant={token&&current?id+'-'+selected:undefined}
        onFocus={e=>{position(e.currentTarget);dismiss(false)}} onBlur={()=>setCaret(-1)}
        onSelect={e=>position(e.currentTarget)} onPaste={paste}
        onCompositionStart={()=>compose(true)} onCompositionEnd={e=>{compositionEnd.current=e.timeStamp;compose(false);position(e.currentTarget)}}
        onChange={e=>{setDraft(e.target.value);position(e.currentTarget);dismiss(false);select(0);setLimit(40)}}
        onKeyDown={e=>{
          if(composing||e.nativeEvent.isComposing||e.nativeEvent.keyCode===229){e.stopPropagation();return}
          const plain=!e.shiftKey&&!e.altKey&&!e.ctrlKey&&!e.metaKey;
          if(plain&&e.key==='ArrowUp'&&!draft&&recall){
            e.preventDefault();e.stopPropagation();
            const field=e.currentTarget;
            if(!e.repeat)void recall().then(text=>{
              if(!text||field!==composer.current||field.value||document.activeElement!==field)return;
              nextCaret.current=text.length;
              setDraft(text);setCaret(text.length);dismiss(true);
            });
            return;
          }
          if(e.key==='Escape'&&(token||ghost)){
            e.preventDefault();e.stopPropagation();dismiss(true);return;
          }
          if(e.key==='Enter'&&Math.abs(e.timeStamp-compositionEnd.current)<50){e.preventDefault();return}
          if(multiline&&plain&&e.key==='Enter')return;
          if(plain&&token&&error&&e.key==='Enter'){e.preventDefault();if(!e.repeat)retry();return}
          if(plain&&token&&choices?.length&&['ArrowDown','ArrowUp'].includes(e.key)){
            e.preventDefault();
            const i=(selected+(e.key==='ArrowDown'?1:-1)+choices.length)%choices.length;
            select(i);setLimit(n=>Math.max(n,i+1));return;
          }
          const complete=e.key==='Tab'||(e.key==='ArrowRight'&&caret===draft.length);
          if(plain&&((token&&current&&(e.key==='Enter'||complete))||(ghost&&complete))){
            e.preventDefault();if(!e.repeat)accept(token?current:undefined,!complete);return;
          }
          if(send&&(multiline ? e.key==='Enter'&&!e.shiftKey : matches('send',e))){e.preventDefault();if(!e.repeat&&!(token&&!choices&&!error))send()}
        }}/>;
  return <>
    {token&&<Popover.Root open modal={false}>
      <Popover.Portal container={composer.current?.closest<HTMLElement>('.workspace-app')}>
        <Popover.Positioner anchor={project?composer.current?.closest<HTMLElement>('.topic-compose-field'):composer.current?.form} className="compose-positioner" side="top" align="start" sideOffset={8}>
          <Popover.Popup initialFocus={false} finalFocus={false} className="compose-suggestions" id={id} role="listbox" ref={list} aria-label={label}
            onMouseDown={e=>e.preventDefault()}
            onScroll={e=>{const el=e.currentTarget;if(el.scrollTop+el.clientHeight>=el.scrollHeight-80&&choices&&choices.length>limit)setLimit(limit+40)}}>
            {error?<button type="button" tabIndex={-1} onClick={retry}>{uiText('retry')}</button>:
              !choices?<span role="status"><LoaderCircle size={15}/>{uiText('loading')}</span>:
              !choices.length?<span role="status">{uiText('noResults')}</span>:
              choices.slice(0,limit).map((item,i)=>{
                const Icon=item===clear?Eraser:item===compact?ArrowRightToLine:item===side?GitBranch:token.mark!=='@'?Sparkles:item.directory?Folder:FileText;
                return <button type="button" key={item.insert} id={id+'-'+i} role="option" aria-selected={i===selected} tabIndex={-1}
                  title={[item.name,item.detail].filter(Boolean).join(' · ')}
                  onMouseMove={()=>select(i)} onClick={()=>accept(item)}>
                  <Icon size={16}/><b>{token.mark==='@'?'':token.mark}{item.name}</b>
                  {item.detail&&<small>{item.detail}</small>}{!multiline&&i===selected&&<CornerDownLeft size={14}/>}
                </button>
              })}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>}
    {project?field:<div className="compose-field"
      onDragOver={e=>{
        if(!dragType||disabled||!e.dataTransfer.types.includes(dragType))return;
        e.preventDefault();e.dataTransfer.dropEffect='copy';
        e.currentTarget.dataset.drag='true';
      }}
      onDragLeave={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))delete e.currentTarget.dataset.drag}}
      onDrop={e=>{
        delete e.currentTarget.dataset.drag;
        if(!dragType||disabled||!e.dataTransfer.types.includes(dragType))return;
        e.preventDefault();
        const entries:FileEntry[]=JSON.parse(e.dataTransfer.getData(dragType));
        const result=insertFiles(draft,composer.current?.selectionEnd??draft.length,entries);
        nextCaret.current=result.caret;
        setDraft(result.value);setCaret(result.caret);dismiss(true);
      }}>
      {field}
      {ghost&&<div className="compose-ghost">
        <span aria-hidden="true">{draft}</span><span id={id+'-next'} className="compose-tail" onMouseDown={e=>e.preventDefault()} onClick={()=>accept()}>{ghost}{!multiline&&<kbd>{tabHint}</kbd>}</span>
      </div>}
    </div>}
  </>
}
