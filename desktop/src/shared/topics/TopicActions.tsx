import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Archive,FileDiff,LoaderCircle,Maximize2,MoreHorizontal,Pencil,Play,Plus,X,ChartNoAxesColumn,Radar,Link2} from 'lucide-react';
import {GitChanges} from './GitActions';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import {workspaceError} from '../../api/workspace';

import {workspaceRef} from '../../api/workspaceSnapshot';
type Topic={id:string;project_id:string;title:string;status:string;archived_at?:number|null};
export type TopicMenuAnchor={getBoundingClientRect:()=>DOMRect;contextElement:HTMLElement};
export function TopicActions({anchor,closeContext,canReview,topic,api,refresh,startable,onSources,onArchived,onOpenFullscreen}:{anchor?:TopicMenuAnchor;closeContext:()=>void;canReview:boolean;topic:Topic;api:WorkspaceApi;refresh:()=>Promise<void>;startable:boolean;onSources?:()=>void;onArchived:()=>void;onOpenFullscreen?:(trigger:HTMLElement)=>void}){
 const [rename,setRename]=useState(false),[title,setTitle]=useState(topic.title),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const [open,setOpen]=useState(false);
 const [view,setView]=useState(false);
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
   <Menu.Root open={open||!!anchor} onOpenChange={(next,event)=>{
     if(next&&busy)return event.cancel();
     setOpen(next);
     if(!next)closeContext();
   }}>
     <Menu.Trigger ref={trigger} className="topic-more" aria-label={uiText('topicActions')} aria-disabled={busy||undefined} aria-busy={busy&&!rename}>
       {busy&&!rename?<LoaderCircle className="spin" size={16}/>:<MoreHorizontal size={16}/>}
     </Menu.Trigger>
     <Menu.Portal container={document.querySelector('.workspace-app')}>
       <Menu.Positioner className="base-positioner" anchor={anchor} sideOffset={anchor?2:6} align={anchor?"start":"end"}>
         <Menu.Popup className="agent-picker-menu base-popup" finalFocus={trigger}>
           {onOpenFullscreen&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{if(trigger.current)onOpenFullscreen(trigger.current)}}><Maximize2 size={15}/>{uiText('openTopicFullscreen')}</Menu.Item>}
           {canReview&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>setView(true)}><FileDiff size={15}/>{uiText('gitViewChanges')}</Menu.Item>}
           {onSources&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onSources}><Link2 size={15}/>{uiText('linkedSources')}</Menu.Item>}
           <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{setTitle(topic.title);setError('');setRename(true)}}><Pencil size={15}/>{uiText('rename')}</Menu.Item>
           {startable&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('runTopic')}><Play size={15}/>{uiText('start')}</Menu.Item>}
           <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('archiveTopic',{archived:true})}><Archive size={15}/>{uiText('archive')}</Menu.Item>
         </Menu.Popup>
       </Menu.Positioner>
     </Menu.Portal>
   </Menu.Root>
   {view&&<GitChanges api={api} topic id={topic.id} close={()=>setView(false)}/>}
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
   <Menu.Root><Menu.Trigger className="board-icon-button board-context-menu board-overflow-trigger" aria-label={uiText('boardMenu')}><MoreHorizontal size={18}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="agent-picker-menu base-popup">{onStatistics&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onStatistics}><ChartNoAxesColumn size={16}/>{uiText('tokenStatistics')}</Menu.Item>}<Menu.Item nativeButton render={<button type="button"/>} onClick={onArchive}><Archive size={16}/>{uiText('archived')}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root>
   {onCreate&&<button type="button" className="settings-primary board-new-topic" aria-label={uiText('newTopic')} title={uiText('newTopic')} aria-haspopup="dialog" onClick={onCreate}><Plus size={16} aria-hidden="true"/><span>{uiText('newTopic')}</span></button>}
 </header>;
}
export function ArchiveReceipt({title,schedules,restore,dismiss}:{title:string;schedules?:number;restore:()=>Promise<void>;dismiss:()=>void}){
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
     {error?<span role="alert">{error}</span>:<span role="status">{uiText('archived')}{schedules ? ' · '+uiText('botSchedules')+' '+schedules : ''}</span>}
   </div>
   <button autoFocus className="settings-button archive-undo" aria-busy={busy} aria-disabled={busy||undefined} onClick={async()=>{
     if(busy)return;
     setBusy(true);setError('');
     try{await restore()}catch(e){setError(workspaceError(e))}finally{setBusy(false)}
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
