import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import React, {useEffect, useRef, useState} from 'react';
import {useVirtualizer} from '@tanstack/react-virtual';
import {TooltipButton} from '../../ui/TooltipButton';
import {ChevronRight, FileText, Folder, FolderOpen, RefreshCw, Search, CircleX, FileSearch, Copy, ChevronsRight} from 'lucide-react';
import {ContextMenu} from '@base-ui/react/context-menu';
import {fullPath as fileAddress,type RootInfo} from './fileLinks';


type Hit = {line:number; before:string; matched:string; after:string};
type Entry = {path:string; directory:boolean; hit?:Hit};
type Page = {root?:RootInfo; entries:Entry[]; cursor?:string};
type Row = {entry:Entry; depth:number};
type Props = {restoredPanel?:boolean;visible:boolean;changeVersion:string;root?:RootInfo;setRoot:(root:RootInfo)=>void;api:WorkspaceApi; taskId:string;  selected?:string; collapse:()=>void; onRefresh:()=>void; open:(path:string,line?:number)=>void};

function name(path:string) { return path.split('/').pop() || path; }

export async function copyText(text:string) {
  if (navigator.clipboard) await navigator.clipboard.writeText(text);
  else {
    const field=document.createElement('textarea');
    field.value=text;
    document.body.append(field);
    try { field.select(); if (!document.execCommand('copy')) throw new Error(uiText('copyFailed')); }
    finally { field.remove(); }
  }
}

function PathMenu({path,onError,children}:{path:string;onError:(error:string)=>void;children:React.ReactElement}) {
  return <ContextMenu.Root>
    <ContextMenu.Trigger render={children}/>
    <ContextMenu.Portal container={document.querySelector('.workspace-app')}>
      <ContextMenu.Positioner className="base-positioner">
        <ContextMenu.Popup className="agent-picker-menu base-popup">
          <ContextMenu.Item nativeButton render={<button type="button"/>} onClick={async()=>{
            try { await copyText(path); } catch(e) { onError(String(e)); }
          }}><Copy size={14}/>{uiText('copyFullPath')}</ContextMenu.Item>
        </ContextMenu.Popup>
      </ContextMenu.Positioner>
    </ContextMenu.Portal>
  </ContextMenu.Root>;
}

export function SessionFiles({restoredPanel,visible,changeVersion,root,setRoot,api,taskId,open,selected,collapse,onRefresh}:Props) {
  const call = useRef(api);
  call.current = api;
  const [folders,setFolders] = useState<Record<string,Entry[]>>({});
  const [expanded,setExpanded] = useState(new Set<string>());
  const [mode,setMode] = useState<'name'|'content'>('content');
  const [query,setQuery] = useState('');
  const [results,setResults] = useState<Entry[]>([]);
  const [busy,setBusy] = useState(false);
  const [limited,setLimited] = useState(false);
  const [error,setError] = useState('');
  const [revision,refresh] = useState(0);
  const searchInput = useRef<HTMLInputElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const searching = query.trim().length > 0;
  const paths = useRef(new Set<string>());
  const generation = useRef(0);
  const lastRefresh=useRef(-1);
  const lastSearch=useRef('');
  async function load(path:string, passive=false) {
    if (paths.current.has(path)) return;
    paths.current.add(path);
    const version = generation.current;
    try {
      const {entries,root} = await call.current<Page>('sessionFiles',{id:taskId,path,...(passive?{existing_only:true}:{})});
      if (version === generation.current) { if (root && !path) setRoot(root); setFolders(old=>({...old,[path]:entries})); }
    } catch (e) {
      if (version === generation.current) { paths.current.delete(path); setError(String(e)); }
    }
  }
  useEffect(()=>{
    if(!visible){lastRefresh.current=-1; lastSearch.current=''; return}
    if(searching)return;
    generation.current++;
    paths.current.clear();
    const timer=setTimeout(()=>{
      setError('');
      const passive=(!!restoredPanel && revision===0) || (!!folders[''] && lastRefresh.current===revision);
      lastRefresh.current=revision;
      for (const path of ['',...expanded]) void load(path,passive);
    },folders['']?250:0);
    return ()=>{clearTimeout(timer);generation.current++};
  },[taskId,revision,visible,searching,changeVersion,restoredPanel]);

  useEffect(()=>{
    let stale = false;
    if(!visible)return;
    setResults([]); setError(''); setLimited(false); setBusy(searching);
    if (!searching) { lastSearch.current=''; return; }
    const timer = window.setTimeout(async ()=>{
      const search=JSON.stringify([taskId,mode,query,revision]);
      const passive=lastSearch.current===search;
      lastSearch.current=search;
      let cursor:string|undefined;
      let total = 0;
      try {
        do {
          const page:Page = await call.current<Page>('sessionFiles',cursor ? {id:taskId,cursor} : {id:taskId,mode,q:query.trim(),...(passive?{existing_only:true}:{})});
          cursor = page.cursor;
          if (stale) break;
          total += page.entries.length;
          setResults(previous=>previous.concat(page.entries).slice(0,200));
          if (total > 200) { setLimited(true); break; }
        } while (cursor);
      } catch (e) { if (!stale) setError(String(e)); }
      finally {
        if (cursor) void call.current('sessionFiles',{id:taskId,cursor,cancel:true}).catch(()=>{});
        if (!stale) setBusy(false);
      }
    },150);
    return ()=>{stale=true;clearTimeout(timer)};
  },[query,mode,taskId,revision,visible,changeVersion]);

  const rows:Row[] = [];
  function append(path:string, depth:number) {
    for (const entry of (Object.hasOwn(folders,path) ? folders[path] : [])) {
      rows.push({entry,depth});
      if (entry.directory && expanded.has(entry.path)) append(entry.path,depth+1);
    }
  }
  if (searching) results.forEach(entry=>rows.push({entry,depth:0}));
  else append('',0);
  const height = searching ? 40 : 24;
  const list = useVirtualizer({count:rows.length,getScrollElement:()=>scroll.current,estimateSize:()=>height,overscan:8});
  useEffect(()=>{list.measure()},[height]);
  function select(entry:Entry) {
    if (!entry.directory) return open(entry.path,entry.hit?.line);
    const next = new Set(expanded);
    if (next.has(entry.path)) next.delete(entry.path);
    else { next.add(entry.path); void load(entry.path); }
    setExpanded(next);
  }
  return <div className="session-files">
    <header className="files-heading">
      {root && <PathMenu path={root.path} onError={setError}><TooltipButton className="files-root" label={root.path} side="left" delay={200}
        aria-label={root.project || root.name}><FolderOpen size={15}/><strong>{root.project || root.name}</strong></TooltipButton></PathMenu>}
      <button className="files-icon" title={uiText('hideExplorer')} aria-label={uiText('hideExplorer')} onClick={collapse}><ChevronsRight size={15}/></button>
    </header>
    <div className="files-toolbar">
      <div className="files-field">
        <Search size={15} aria-hidden="true"/>
        <input ref={searchInput} type="search" value={query}
          placeholder={mode==='name' ? uiText('searchNamesOrPaths') : uiText('searchFileContents')}
          aria-label={uiText('searchWorkspace')} onChange={e=>setQuery(e.target.value)}
          onKeyDown={e=>{
            if (e.nativeEvent.isComposing) return;
            if (e.key==='Enter' && searching && results[0]) { e.preventDefault(); select(results[0]); }
            if (e.key==='Escape' && query) { e.preventDefault(); e.stopPropagation(); setQuery(''); }
          }}/>
        {query && <button type="button" className="files-clear" aria-label={uiText('clearSearch')}
          onClick={()=>{setQuery('');searchInput.current?.focus()}}><CircleX size={14}/></button>}
      </div>
      <button type="button" className="files-icon" aria-pressed={mode==='name'} aria-label={uiText('searchByName')} title={uiText('searchByName')}
        onClick={()=>setMode(mode==='name'?'content':'name')}><FileSearch size={15}/></button>
      <button type="button" className="files-icon" aria-label={uiText('refreshFiles')} title={uiText('refreshFiles')} onClick={()=>{refresh(n=>n+1);onRefresh()}}><RefreshCw size={15}/></button>
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="files-scroll" ref={scroll}>
      <div style={{height:list.getTotalSize(),position:'relative'}}>
        {list.getVirtualItems().map(item=>{
          const {entry,depth} = rows[item.index];
          const isOpen = expanded.has(entry.path);
          const fullPath=fileAddress(entry.path,root);
          return <PathMenu key={entry.path+':'+(entry.hit?.line??0)} path={fullPath} onError={setError}><button className="files-row" data-selected={entry.path===selected} title={fullPath} aria-expanded={entry.directory?isOpen:undefined}
            onClick={()=>select(entry)} style={{height,transform:'translateY('+item.start+'px)',paddingInlineStart:10+depth*14}}>
            {entry.directory?<><ChevronRight size={13} style={{transform:isOpen?'rotate(90deg)':undefined}}/>{isOpen?<FolderOpen size={15}/>:<Folder size={15}/>}</>:<FileText size={15} style={{marginInlineStart:searching?0:18}}/>}
            <span><strong>{entry.hit ? entry.path+':'+entry.hit.line : name(entry.path)}</strong>
              {entry.hit?<small>{entry.hit.before}<mark>{entry.hit.matched}</mark>{entry.hit.after}</small>:searching&&<small>{entry.path}</small>}</span>
          </button></PathMenu>;
        })}
      </div>
      {!error && !rows.length && <p role="status">{busy || (!searching && !folders['']) ? uiText('loading') : searching?uiText('noMatches'):uiText('emptyFolder')}</p>}
      {limited && <p role="status">{uiText('showingTheFirst200Results')}</p>}
    </div>
  </div>;
}
