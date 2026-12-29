import type {Space,WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {useEffect,useRef,useState} from 'react';
import {Button} from '@base-ui/react/button';
import {Menu} from '@base-ui/react/menu';
import {Check,MoreHorizontal,Pause,Play,Plus,Search,X,Trash2} from 'lucide-react';
import {Modal} from '../../ui/Modal';

import type {Radar} from './radarData';
import {RadarSourceForm} from './RadarSourceForm';
import {SourceIcon} from './RadarSourceIcon';
export type SourceDialog={page:'add'}|{page:'detail'|'remove';id:string};

function providerNames(){
 const names:Record<string,string>={github:'GitHub',feishu:uiText('feishuGroup'),gmail:'Gmail',email:uiText('emailIMAP'),reddit:'Reddit',push:uiText('push'),'x-mail':uiText('xNotifications'),x:uiText('xAPISearch')};
 return names;
}

export function RadarSourceList({radar,query,search,busy,open,toggle}:{
 radar?:Radar;query:string;search:(value:string)=>void;busy:boolean;open:(dialog:SourceDialog)=>void;toggle:(id:string,enabled:boolean)=>void
}){
 const names=providerNames(),filter=query.trim().toLowerCase();
 const rows=radar?.sources.filter(s=>[s.name,s.target,s.account,s.kind,names[s.kind]].join(' ').toLowerCase().includes(filter));
 return <div className="radar-sources-panel">
   <div className="radar-source-toolbar">
     <label className="radar-source-search"><Search size={15}/><input type="search" aria-label={uiText('searchSources')} placeholder={uiText('searchSourcesPlaceholder')} value={query} onChange={e=>search(e.target.value)}/>{query&&<Button aria-label={uiText('clearSearch')} onClick={()=>search('')}><X size={14}/></Button>}</label>
     <Button className="settings-button radar-add" aria-haspopup="dialog" onClick={()=>open({page:'add'})}><Plus size={15}/>{uiText('addSource')}</Button>
   </div>
   <div className="radar-source-card">
     {!rows?<p className="radar-source-empty" role="status">{uiText('loading')}</p>:!rows.length?<p className="radar-source-empty">{filter?uiText('noMatchingSources'):uiText('noSourcesYet')}</p>:
     <div className="radar-source-list">
       <div className="radar-source-row radar-source-labels"><span>{uiText('source')}</span><span>{uiText('sourceStatus')}</span><span>{uiText('actions')}</span></div>
       {rows.map(s=><div className="radar-source-row" key={s.id}>
         <Button className="radar-source-identity" onClick={()=>open({page:'detail',id:s.id})}>
           <span className="radar-source-tile"><SourceIcon kind={s.kind} avatar={s.avatar}/></span>
           <span className="radar-source-text">
             <strong>{s.name||s.target}</strong>
             <small>{names[s.kind]||s.kind}{s.account?' · '+s.account:''}</small>
             {s.error&&<span className="radar-source-error">{s.error}</span>}
           </span>
         </Button>
         <span className="radar-source-state" data-state={s.error?'error':s.enabled?'enabled':'paused'}>{s.error?uiText('needsAttention'):s.enabled?uiText('sourceEnabled'):uiText('paused')}</span>
         <div className="radar-source-actions">
           <Button className="radar-icon-button" disabled={busy} aria-label={(s.enabled?uiText('pause'):uiText('enable'))+(s.name||s.target)} onClick={()=>toggle(s.id,!s.enabled)}>{s.enabled?<Pause size={13.5}/>:<Play size={13.5}/>}</Button>
           <Menu.Root><Menu.Trigger className="radar-icon-button radar-source-more" aria-label={uiText('moreOptionsFor')+(s.name||s.target)}><MoreHorizontal size={16}/></Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="project-move-menu base-popup"><Menu.Item onClick={()=>{open({page:'detail',id:s.id})}}>{uiText('configure')}</Menu.Item><Menu.Item onClick={()=>{open({page:'remove',id:s.id})}}>{uiText('remove')}</Menu.Item></Menu.Popup></Menu.Positioner></Menu.Portal></Menu.Root>
         </div>
       </div>)}
     </div>}
   </div>
 </div>;
}

export function RadarSourcesDialog({api,hostId,project,radar,refresh,close,space,dialog}:{dialog:SourceDialog;api:WorkspaceApi;hostId:string;project:string;radar?:Radar;refresh:()=>void;close:()=>void;space:Space}){

 const [page,setPage]=useState(dialog.page),[kind,setKind]=useState('github'),[busy,setBusy]=useState(false),[error,setError]=useState(''),[copied,setCopied]=useState(false);
 const heading=useRef<HTMLHeadingElement>(null),source=dialog.page==='add'?undefined:radar?.sources.find(s=>s.id===dialog.id);
 useEffect(()=>{heading.current?.focus();setError('');setCopied(false)},[page]);
 async function change(op:string,args:object){setBusy(true);setError('');try{await api(op,{hostId,project,...args});refresh();if(op==='radarRemove')close()}catch(e){setError(String(e))}finally{setBusy(false)}}
 const names=providerNames();
 const title=page==='add'?uiText('addSource'):page==='remove'?uiText('removeSource'):source?.name||source?.target||uiText('source');
 return <Modal className="project-editor project-sheet radar-sources-sheet radar-source-editor" onClose={()=>{if(!busy)close()}} aria-labelledby="radar-source-title">
  <header className="radar-source-heading"><h1 id="radar-source-title" tabIndex={-1} ref={heading}>{title}</h1><Button className="radar-ghost-button" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={17}/></Button></header>
  <div className="radar-source-body">
   {error&&<p className="radar-error" role="alert">{error}</p>}
   {page==='add'&&<>
    <div className="radar-source-choices">{Object.entries(names).map(([k,label])=><Button key={k} disabled={busy} className="radar-source-choice" aria-pressed={k===kind} onClick={()=>setKind(k)}>
      <SourceIcon kind={k}/><span>{label}</span>{k===kind&&<Check size={15}/>}
    </Button>)}</div>
    <RadarSourceForm radar={radar} onBusy={setBusy} key={kind} {...{api,hostId,project,kind,space}} refresh={refresh} saved={()=>{refresh();close()}}/>
   </>}
   {page==='detail'&&source&&<div className="radar-source-detail"><div className="radar-source-detail-brand"><SourceIcon kind={source.kind} avatar={source.avatar}/><strong>{names[source.kind]||source.kind}</strong><span className="radar-source-state" data-state={source.error?'error':source.enabled?'enabled':'paused'}>{source.error?uiText('needsAttention'):source.enabled?uiText('sourceEnabled'):uiText('paused')}</span></div><dl><dt>{uiText('target')}</dt><dd>{source.name||source.target}</dd>{source.account&&<><dt>{uiText('account')}</dt><dd>{source.account}</dd></>}</dl>{source.error&&<p className="radar-error" role="alert">{source.error}</p>}
    {source.kind==='push'&&<label className="settings-field">API<input readOnly value={'/v1/projects/'+project+'/radar/sources/'+source.id+'/messages'}/><Button className="settings-button" onClick={async()=>{try{await navigator.clipboard.writeText('/v1/projects/'+project+'/radar/sources/'+source.id+'/messages');setCopied(true)}catch(e){setError(String(e))}}}>{copied?uiText('copied'):uiText('copyPath')}</Button></label>}
    <div className="radar-source-detail-actions"><Button className="settings-button" disabled={busy} onClick={()=>void change('radarToggle',{id:source.id,enabled:!source.enabled})}>{source.enabled?<Pause size={15}/>:<Play size={15}/>} {source.enabled?uiText('pauseAction'):uiText('enableAction')}</Button><Button className="settings-button settings-destructive radar-remove-button" onClick={()=>setPage('remove')}><Trash2 size={15}/>{uiText('remove')}</Button></div>
   </div>}
   {page==='remove'&&source&&<div className="radar-source-removal"><strong>{source.name||source.target}</strong><p>{uiText('existingFeedbackWillBeKept')}</p><div className="radar-source-detail-actions"><Button className="settings-button settings-cancel" onClick={()=>dialog.page==='remove'?close():setPage('detail')}>{uiText('cancelEdit')}</Button><Button className="settings-button settings-destructive radar-remove-button" disabled={busy} onClick={()=>void change('radarRemove',{id:source.id,kind:source.kind})}>{uiText('remove')}</Button></div></div>}
  </div>
 </Modal>;
}
