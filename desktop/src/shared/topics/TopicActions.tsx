import type {WorkspaceApi} from '../../api/workspace';
import {currentLocale,uiText} from '../../i18n';
import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Trophy,Archive,LoaderCircle,MoreHorizontal,Pencil,Play,Plus,X,RotateCcw,ArrowLeft,Search,FileText,ChartNoAxesColumn,Radar,Link2} from 'lucide-react';
import { ProjectLabel } from '../../ui/ProjectLabel';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import {workspaceError} from '../../api/workspace';

import {workspaceRef} from '../../api/workspaceSnapshot';
type Topic={id:string;project_id:string;title:string;status:string;archived_at?:number|null};
export function TopicActions({topic,api,refresh,startable,onRace,onSources,onArchived}:{topic:Topic;api:WorkspaceApi;refresh:()=>Promise<void>;startable:boolean;onRace?:()=>void;onSources?:()=>void;onArchived:()=>void}){
 const [rename,setRename]=useState(false),[title,setTitle]=useState(topic.title),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const trigger=useRef<HTMLButtonElement>(null);
 function dismissRename(){if(!busy){setError('');setRename(false)}}
 async function act(op:string,body:object={}){
   if(busy)return;
   setBusy(true);setError('');
   const ref=workspaceRef(topic.id);
   try{
     await api(op,{hostId:ref.hostId,id:ref.id,...body});
     if(op==='archiveTopic')onArchived();
     setRename(false);
     await refresh();
   }catch(e){
     setError(workspaceError(e));
     await refresh().catch(()=>{});
   }finally{setBusy(false)}
 }
 return <>
   <Menu.Root onOpenChange={(open,event)=>{if(open&&busy)event.cancel()}}>
     <Menu.Trigger ref={trigger} className="topic-more" aria-label={uiText('topicActions')} aria-disabled={busy||undefined} aria-busy={busy&&!rename}>
       {busy&&!rename?<LoaderCircle className="spin" size={16}/>:<MoreHorizontal size={16}/>}
     </Menu.Trigger>
     <Menu.Portal container={document.querySelector('.workspace-app')}>
       <Menu.Positioner className="base-positioner" sideOffset={6} align="end">
         <Menu.Popup className="agent-picker-menu base-popup">
           {onRace&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onRace}><Trophy size={15}/>{uiText('startRace')}</Menu.Item>}
           {onSources&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onSources}><Link2 size={15}/>{uiText('linkedSources')}</Menu.Item>}
           <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{setTitle(topic.title);setError('');setRename(true)}}><Pencil size={15}/>{uiText('rename')}</Menu.Item>
           {startable&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('runTopic')}><Play size={15}/>{uiText('start')}</Menu.Item>}
           <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('archiveTopic',{archived:true})}><Archive size={15}/>{uiText('archive')}</Menu.Item>
         </Menu.Popup>
       </Menu.Positioner>
     </Menu.Portal>
   </Menu.Root>
   {error&&!rename&&<p className="settings-error" role="alert">{error}</p>}
   {rename&&<Modal className="project-editor project-sheet topic-rename" finalFocus={trigger} onClose={dismissRename} aria-label={uiText('renameTopic')}>
     <form onSubmit={e=>{
       e.preventDefault();
       if(title.trim())void act('renameTopic',{project_id:workspaceRef(topic.project_id).id,previous:topic.title,title:title.trim()});
     }}>
       <header className="project-sheet-heading">
         <h1>{uiText('renameTopic')}</h1>
         <button type="button" className="sheet-dismiss" disabled={busy} onClick={dismissRename} aria-label={uiText('dismissProject')}><X size={16}/></button>
       </header>
       <div className="project-fields">
         <input required aria-label={uiText('spaceName')} value={title} onChange={e=>{setTitle(e.target.value);setError('')}} readOnly={busy}/>
       </div>
       <footer>
         {error&&<p role="alert">{error}</p>}
         <SubmitButton busy={busy} disabled={!title.trim()} saved={false}>{uiText('save')}</SubmitButton>
       </footer>
     </form>
   </Modal>}
 </>;
}
export function BoardContext({name,onArchive,onCreate,onStatistics,onRadar,radarPending=0,monitor}:{onRadar?:()=>void;radarPending?:number;monitor?:React.ReactNode;name:string;onArchive:()=>void;onCreate?:()=>void;onStatistics?:()=>void}){
 const radarLabel=radarPending>0?`${uiText('radarLabel')} · ${uiText('review')} ${radarPending}`:uiText('radarLabel');
 return <header className="board-context"><h1 title={name}>{name}</h1>
   {onRadar&&<button type="button" className="board-icon-button board-radar" aria-label={radarLabel} title={radarLabel} onClick={onRadar}>
     <Radar size={18} aria-hidden="true"/>
     {radarPending>0&&<span className="board-radar-count" aria-hidden="true">{radarPending>99?'99+':radarPending}</span>}
   </button>}
   {monitor}
   {onCreate&&<button type="button" className="board-icon-button board-new-topic" aria-label={uiText('newTopic')} title={uiText('newTopic')} aria-haspopup="dialog" onClick={onCreate}><Plus size={18} aria-hidden="true"/></button>}
   <Menu.Root><Menu.Trigger className="board-icon-button board-context-menu board-overflow-trigger" aria-label={uiText('boardMenu')}><MoreHorizontal size={18}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="agent-picker-menu base-popup">{onStatistics&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onStatistics}><ChartNoAxesColumn size={16}/>{uiText('tokenStatistics')}</Menu.Item>}<Menu.Item nativeButton render={<button type="button"/>} onClick={onArchive}><Archive size={16}/>{uiText('archived')}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root></header>;
}
export function TopicArchive({topics,projects,name,all,api,refresh,back}:{topics:Topic[];projects:{id:string;name:string}[];name:string;all:boolean;api:WorkspaceApi;refresh:()=>Promise<void>;back:()=>void}){
 const [query,setQuery]=useState(''),[busy,setBusy]=useState(''),[error,setError]=useState('');
 const focusAfterRestore=useRef<{id:string;index:number}>(null);
 useLayoutEffect(()=>{
   const target=focusAfterRestore.current;
   if(!target||busy||topics.some(topic=>topic.id===target.id))return;
   focusAfterRestore.current=null;
   const rows=document.querySelectorAll<HTMLElement>('.archive-results .archive-restore');
   (rows[Math.min(target.index,rows.length-1)]??document.querySelector<HTMLElement>('.archive-search input'))?.focus();
 },[busy,topics]);
 const matches=topics.filter(t=>t.title.toLowerCase().includes(query.trim().toLowerCase()));
 return <main className="topic-archive-page scrollbar-thin"><header className="board-context"><button className="settings-button board-context-menu" onClick={back} aria-label={uiText('backToBoard')}><ArrowLeft size={18}/></button><h1><Archive size={19} aria-hidden="true"/>{uiText('archived')}</h1><ProjectLabel name={all?undefined:name}/></header><div className="topic-archive-content"><label className="archive-search"><Search size={16}/><input type="search" placeholder={uiText('searchTopics')} aria-label={uiText('searchTopicsLabel')} value={query} onChange={e=>setQuery(e.target.value)}/></label><div className="archive-results">{matches.map(t=><article id={"archive-"+t.id} tabIndex={-1} className="archive-topic-row" key={t.id}><FileText size={17}/><div className="archive-topic-title"><strong>{t.title}</strong>{all&&<ProjectLabel name={projects.find(p=>p.id===t.project_id)?.name||t.project_id}/>}</div>{t.archived_at&&<time className="archive-date" dateTime={new Date(t.archived_at).toISOString()}>{new Date(t.archived_at).toLocaleDateString(currentLocale(),{month:'short',day:'numeric'})}</time>}<button disabled={!!busy&&busy!==t.id} aria-busy={busy===t.id} aria-disabled={!!busy||undefined} className="settings-button archive-restore" aria-label={uiText('restorePrefix')+t.title} onClick={async()=>{if(busy)return;setBusy(t.id);setError('');const ref=workspaceRef(t.id);try{await api('archiveTopic',{id:ref.id,hostId:ref.hostId,archived:false});focusAfterRestore.current={id:t.id,index:matches.indexOf(t)};await refresh()}catch(e){setError(workspaceError(e))}finally{setBusy('')}}}>{busy===t.id?<LoaderCircle className="spin" size={16}/>:<RotateCcw size={16}/>}{uiText('restore')}</button></article>)}</div>{!matches.length&&<p className="archive-empty" role="status">{query?uiText('noMatchingTopics'):uiText('noArchivedTopics')}</p>}{error&&<p role="alert">{error}</p>}</div></main>;
}

export function ArchiveReceipt({title,restore,dismiss}:{title:string;restore:()=>Promise<void>;dismiss:()=>void}){
 const [busy,setBusy]=useState(false),[error,setError]=useState('');
 const receipt=useRef<HTMLDivElement>(null),onDismiss=useRef(dismiss);
 onDismiss.current=dismiss;
 useEffect(()=>{
   if(busy||error)return;
   const node=receipt.current;
   if(!node)return;
   let timer:ReturnType<typeof setTimeout>;
   function schedule(){clearTimeout(timer);if(node?.isConnected&&!node.matches(':hover,:focus-within'))timer=setTimeout(()=>onDismiss.current(),8000)}
   const pause=()=>clearTimeout(timer);
   const resume=()=>queueMicrotask(schedule);
   schedule();node.addEventListener('pointerenter',pause);node.addEventListener('focusin',pause);
   node.addEventListener('pointerleave',resume);node.addEventListener('focusout',resume);
   return ()=>{pause();node.removeEventListener('pointerenter',pause);node.removeEventListener('focusin',pause);node.removeEventListener('pointerleave',resume);node.removeEventListener('focusout',resume)};
 },[busy,error]);
 return <div ref={receipt} className="content-card archive-topic-row archive-receipt">
   <div className="archive-receipt-copy">
     <strong title={title}>{title}</strong>
     {error?<span role="alert">{error}</span>:<span role="status">{uiText('archived')}</span>}
   </div>
   <button autoFocus className="settings-button archive-undo" aria-busy={busy} aria-disabled={busy||undefined} onClick={async()=>{
     if(busy)return;
     setBusy(true);setError('');
     try{await restore();dismiss()}catch(e){setError(workspaceError(e))}finally{setBusy(false)}
   }}>
     <span>{uiText('undoMove')}</span>
     {busy&&<LoaderCircle className="spin" size={16}/>}
   </button>
   <button className="archive-dismiss" disabled={busy} aria-label={uiText('dismiss')} onClick={()=>{
     const menu=Array.from(document.querySelectorAll<HTMLButtonElement>('.board-overflow-trigger')).find(button=>button.getClientRects().length);
     menu?.focus({preventScroll:true});dismiss();
   }}><X size={14}/></button>
 </div>;
}
