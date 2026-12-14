import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import {Button} from '@base-ui/react/button';
import {Menu} from '@base-ui/react/menu';
import {ArrowLeft,ChevronRight,MoreHorizontal,Pause,Play,Plus,Search,X,Trash2} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import type {WorkspaceApi} from '../topics/AgentPicker';
import type {Radar} from './radarData';
import {RadarSourceForm} from './RadarSourceForm';
import {SourceIcon} from './RadarSourceIcon';
export function RadarSourcesDialog({api,hostId,project,radar,refresh,close,allowedFeishuIds}:{api:WorkspaceApi;hostId:string;project:string;radar?:Radar;refresh:()=>void;close:()=>void;allowedFeishuIds?:string[]|null}){

 const [page,setPage]=useState<'list'|'choose'|'form'|'detail'|'remove'>('list'),[kind,setKind]=useState(''),[query,setQuery]=useState(''),[selected,setSelected]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState(''),[copied,setCopied]=useState(false);
 const heading=useRef<HTMLHeadingElement>(null),source=radar?.sources.find(s=>s.id===selected);
 useEffect(()=>{heading.current?.focus();setError('');setCopied(false)},[page]);
 async function change(op:string,args:object){setBusy(true);setError('');try{await api(op,{hostId,project,...args});refresh();if(op==='radarRemove')setPage('list')}catch(e){setError(String(e))}finally{setBusy(false)}}
 const names:Record<string,string>={github:'GitHub',feishu:uiText('feishuGroup'),gmail:'Gmail',email:uiText('emailIMAP'),'x-mail':uiText('xNotifications'),reddit:'Reddit',push:uiText('push'),x:uiText('xAPISearch')};
 const title=page==='list'?uiText('sources'):page==='choose'?uiText('addSource'):page==='form'?names[kind]:page==='remove'?uiText('removeSource'):source?.target||uiText('source');
 const back=()=>setPage(page==='form'?'choose':page==='remove'?'detail':'list');
 return <Modal className="project-editor project-sheet radar-sources-sheet radar-source-editor" onClose={()=>{if(!busy)close()}} aria-labelledby="radar-source-title">
  <header className="radar-source-heading">{page!=='list'&&<Button className="radar-icon-button" aria-label={uiText('back')} disabled={busy} onClick={back}><ArrowLeft size={18}/></Button>}<h1 id="radar-source-title" tabIndex={-1} ref={heading}>{title}</h1><Button className="radar-icon-button" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={18}/></Button></header>
  <div className="radar-source-body">
   {error&&<p className="radar-error" role="alert">{error}</p>}
   {page==='list'&&<><div className="radar-source-list-toolbar"><label className="radar-source-search"><Search size={16}/><input type="search" aria-label={uiText('searchSources')} placeholder={uiText('searchSourcesPlaceholder')} value={query} onChange={e=>setQuery(e.target.value)}/></label><Button className="settings-button" onClick={()=>setPage('choose')}><Plus size={15}/>{uiText('add')}</Button></div>
    {!radar?<p role="status">{uiText('loading')}</p>:<div className="radar-source-list">{radar.sources.filter(s=>(s.target+' '+s.account+' '+s.kind).toLowerCase().includes(query.toLowerCase())).map(s=><div className="radar-source-row" key={s.id}>
     <Button className="radar-source-identity" onClick={()=>{setSelected(s.id);setPage('detail')}}><SourceIcon kind={s.kind}/><span><strong>{s.target}</strong><small>{s.account||names[s.kind]||s.kind}</small><span className="radar-source-state" data-state={s.error?'error':s.enabled?'enabled':'paused'}>{s.error?uiText('needsAttention'):s.enabled?uiText('sourceEnabled'):uiText('paused')}</span></span></Button>
     <Button className="radar-icon-button" disabled={busy} aria-label={(s.enabled?uiText('pause'):uiText('enable'))+s.target} onClick={()=>void change('radarToggle',{id:s.id,enabled:!s.enabled})}>{s.enabled?<Pause size={15}/>:<Play size={15}/>}</Button>
     <Menu.Root><Menu.Trigger className="radar-icon-button" aria-label={uiText('moreOptionsFor')+s.target}><MoreHorizontal size={18}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" sideOffset={6}><Menu.Popup className="project-move-menu base-popup"><Menu.Item onClick={()=>{setSelected(s.id);setPage('detail')}}>{uiText('configure')}</Menu.Item><Menu.Item onClick={()=>{setSelected(s.id);setPage('remove')}}>{uiText('remove')}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root>
    </div>)}</div>}
    {radar&&!radar.sources.some(s=>(s.target+' '+s.account+' '+s.kind).toLowerCase().includes(query.toLowerCase()))&&<p className="radar-source-empty">{query?uiText('noMatchingSources'):uiText('noSourcesYet')}</p>}
   </>}
   {page==='choose'&&<div className="radar-source-choices">{Object.keys(names).map(k=><Button key={k} className="radar-source-choice" data-api={k==='x'||undefined} onClick={()=>{setKind(k);setPage('form')}}><SourceIcon kind={k}/><span>{names[k]}</span><ChevronRight size={16}/></Button>)}</div>}
   {kind&&<div hidden={page!=='form'}><RadarSourceForm onBusy={setBusy} key={kind} {...{api,hostId,project,kind,allowedFeishuIds}} saved={()=>{setKind('');setQuery('');setPage('list');refresh()}}/></div>}
   {page==='detail'&&source&&<div className="radar-source-detail"><div className="radar-source-detail-brand"><SourceIcon kind={source.kind}/><strong>{names[source.kind]||source.kind}</strong><span className="radar-source-state" data-state={source.enabled?'enabled':'paused'}>{source.enabled?uiText('sourceEnabled'):uiText('paused')}</span></div><dl><dt>{uiText('target')}</dt><dd>{source.target}</dd>{source.account&&<><dt>{uiText('account')}</dt><dd>{source.account}</dd></>}</dl>{source.error&&<p className="radar-error" role="alert">{source.error}</p>}
    {source.kind==='push'&&<label className="settings-field">API<input readOnly value={'/v1/projects/'+project+'/radar/sources/'+source.id+'/messages'}/><Button className="settings-button" onClick={async()=>{try{await navigator.clipboard.writeText('/v1/projects/'+project+'/radar/sources/'+source.id+'/messages');setCopied(true)}catch(e){setError(String(e))}}}>{copied?uiText('copied'):uiText('copyPath')}</Button></label>}
    <div className="radar-source-detail-actions"><Button className="settings-button" disabled={busy} onClick={()=>void change('radarToggle',{id:source.id,enabled:!source.enabled})}>{source.enabled?<Pause size={15}/>:<Play size={15}/>} {source.enabled?uiText('pauseAction'):uiText('enableAction')}</Button><Button className="settings-button settings-destructive radar-remove-button" onClick={()=>setPage('remove')}><Trash2 size={15}/>{uiText('remove')}</Button></div>
   </div>}
   {page==='remove'&&source&&<div className="radar-source-removal"><strong>{source.target}</strong><p>{uiText('existingFeedbackWillBeKept')}</p><div className="radar-source-detail-actions"><Button className="settings-button settings-cancel" onClick={()=>setPage('detail')}>{uiText('cancelEdit')}</Button><Button className="settings-button settings-destructive radar-remove-button" disabled={busy} onClick={()=>void change('radarRemove',{id:source.id,kind:source.kind})}>{uiText('remove')}</Button></div></div>}
  </div>
 </Modal>;
}
