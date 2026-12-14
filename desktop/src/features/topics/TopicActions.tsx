import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Archive,MoreHorizontal,Pencil,Play,Plus,X,RotateCcw,ArrowLeft,Search,FileText,ChartNoAxesColumn,Link2} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import type {WorkspaceApi} from './AgentPicker';
import {workspaceRef} from '../../api/workspaceSnapshot';
type Topic={id:string;project_id:string;title:string;status:string;archived_at?:number|null};
export function TopicActions({topic,api,refresh,zh,startable,onSources,onArchived}:{topic:Topic;api:WorkspaceApi;refresh:()=>Promise<void>;zh:boolean;startable:boolean;onSources?:()=>void;onArchived:()=>void}){
 const [rename,setRename]=useState(false),[title,setTitle]=useState(topic.title),[busy,setBusy]=useState(false),[error,setError]=useState('');
 async function act(op:string,body:object={}){setBusy(true);setError('');const ref=workspaceRef(topic.id);try{await api(op,{hostId:ref.hostId,id:ref.id,...body});if(op==='archiveTopic')onArchived();setRename(false);await refresh()}catch(e){setError(String(e));await refresh().catch(()=>{})}finally{setBusy(false)}}
 return <><Menu.Root><Menu.Trigger className="topic-more" aria-label={zh?'Topic 操作':'Topic actions'} disabled={busy}><MoreHorizontal size={16}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" sideOffset={6} align="end"><Menu.Popup className="agent-picker-menu base-popup">{onSources&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onSources}><Link2 size={15}/>{zh?'关联来源':'Sources'}</Menu.Item>}<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{setTitle(topic.title);setRename(true)}}><Pencil size={15}/>{zh?'重命名':'Rename'}</Menu.Item>{startable&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('runTopic')}><Play size={15}/>{zh?'开始':'Start'}</Menu.Item>}<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>void act('archiveTopic',{archived:true})}><Archive size={15}/>{zh?'归档':'Archive'}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root>
 {error&&!rename&&<p className="settings-error" role="alert">{error}</p>}{rename&&<Modal className="project-editor project-sheet" onClose={()=>{if(!busy)setRename(false)}} aria-label={zh?'重命名 Topic':'Rename Topic'}><form onSubmit={e=>{e.preventDefault();void act('renameTopic',{project_id:workspaceRef(topic.project_id).id,previous:topic.title,title:title.trim()})}}><header className="project-sheet-heading"><h1>{zh?'重命名 Topic':'Rename Topic'}</h1><button type="button" className="sheet-dismiss" disabled={busy} onClick={()=>setRename(false)} aria-label={zh?'关闭':'Close'}><X size={16}/></button></header><div className="project-fields"><input required aria-label={zh?'名称':'Name'} value={title} onChange={e=>setTitle(e.target.value)} disabled={busy}/>{error&&<p role="alert">{error}</p>}</div><footer><button className="settings-primary" disabled={busy||!title.trim()}>{zh?'保存':'Save'}</button></footer></form></Modal>}</>;
}
export function BoardContext({name,zh,onArchive,onCreate,onStatistics,monitor}:{monitor?:React.ReactNode;name:string;zh:boolean;onArchive:()=>void;onCreate?:()=>void;onStatistics?:()=>void}){
 return <header className="board-context"><h1 title={name}>{name}</h1>
   {monitor}
   {onCreate&&<button type="button" className="settings-button board-new-topic" aria-haspopup="dialog" onClick={onCreate}><Plus size={15} aria-hidden="true"/>{zh?'新建 Topic':'New Topic'}</button>}
   <Menu.Root><Menu.Trigger className="settings-button board-context-menu board-overflow-trigger" aria-label={zh?'看板菜单':'Board menu'}><MoreHorizontal size={18}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="agent-picker-menu base-popup">{onStatistics&&<Menu.Item nativeButton render={<button type="button"/>} onClick={onStatistics}><ChartNoAxesColumn size={16}/>{zh?'Token 统计':'Token Statistics'}</Menu.Item>}<Menu.Item nativeButton render={<button type="button"/>} onClick={onArchive}><Archive size={16}/>{zh?'已归档':'Archived'}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root></header>;
}
export function TopicArchive({topics,projects,name,all,api,refresh,zh,back}:{topics:Topic[];projects:{id:string;name:string}[];name:string;all:boolean;api:WorkspaceApi;refresh:()=>Promise<void>;zh:boolean;back:()=>void}){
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
 return <main className="topic-archive-page scrollbar-thin"><header className="board-context"><button className="settings-button board-context-menu" onClick={back} aria-label={zh?'返回看板':'Back to board'}><ArrowLeft size={18}/></button><h1><span>{name}</span><span aria-hidden="true"> / </span>{zh?'已归档':'Archived'}</h1></header><div className="topic-archive-content"><label className="archive-search"><Search size={16}/><input type="search" placeholder={zh?'搜索 Topic…':'Search topics…'} aria-label={zh?'搜索 Topic':'Search topics'} value={query} onChange={e=>setQuery(e.target.value)}/></label><div className="archive-results">{matches.map(t=><article id={"archive-"+t.id} tabIndex={-1} className="archive-topic-row" key={t.id}><FileText size={17}/><div className="archive-topic-title"><strong>{t.title}</strong>{all&&<span>{projects.find(p=>p.id===t.project_id)?.name||t.project_id}</span>}</div>{t.archived_at&&<time className="archive-date" dateTime={new Date(t.archived_at).toISOString()}>{new Date(t.archived_at).toLocaleDateString(zh?'zh-CN':'en-US',{month:'short',day:'numeric'})}</time>}<button disabled={!!busy} className="settings-button archive-restore" aria-label={(zh?'恢复 ':'Restore ')+t.title} onClick={async()=>{setBusy(t.id);setError('');const ref=workspaceRef(t.id);try{await api('archiveTopic',{id:ref.id,hostId:ref.hostId,archived:false});focusAfterRestore.current={id:t.id,index:matches.indexOf(t)};await refresh()}catch(e){setError(String(e))}finally{setBusy('')}}}><RotateCcw size={16}/>{zh?'恢复':'Restore'}</button></article>)}</div>{!matches.length&&<p className="archive-empty" role="status">{query?(zh?'无匹配结果':'No matching topics'):(zh?'暂无归档':'No archived topics')}</p>}{error&&<p role="alert">{error}</p>}</div></main>;
}

export function ArchiveReceipt({title,zh,restore,dismiss}:{title:string;zh:boolean;restore:()=>Promise<void>;dismiss:()=>void}){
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
 return <div ref={receipt} className="content-card archive-topic-row">
   <span role="status">{title} · {zh?'已归档':'Archived'}</span>
   <button autoFocus className="settings-button" disabled={busy} onClick={async()=>{
     setBusy(true);setError('');
     try{await restore();dismiss()}catch(e){setError(String(e))}finally{setBusy(false)}
   }}>{zh?'撤销':'Undo'}</button>
   <button className="settings-button" disabled={busy} aria-label={zh?'关闭':'Dismiss'} onClick={()=>{
     const menu=Array.from(document.querySelectorAll<HTMLButtonElement>('.board-overflow-trigger')).find(button=>button.getClientRects().length);
     menu?.focus({preventScroll:true});dismiss();
   }}><X size={14}/></button>
   {error&&<span role="alert">{error}</span>}
 </div>;
}
