import React, {useEffect, useRef, useState} from 'react';
import {useVirtualizer} from '@tanstack/react-virtual';
import {ChevronRight, FileText, Folder, FolderOpen, RefreshCw, Search, CircleX, FileSearch, Copy, ChevronsRight} from 'lucide-react';
import {ContextMenu} from '@base-ui/react/context-menu';
import type {WorkspaceApi} from '../topics/AgentPicker';

type Hit = {line:number; before:string; matched:string; after:string};
type Entry = {path:string; directory:boolean; hit?:Hit};
type RootInfo = {name:string; path:string; separator:string};
type Page = {root?:RootInfo; entries:Entry[]; cursor?:string};
type Row = {entry:Entry; depth:number};
type Props = {api:WorkspaceApi; taskId:string; zh:boolean; selected?:string; collapse:()=>void; onRefresh:()=>void; open:(path:string,line?:number)=>void};

function name(path:string) { return path.split('/').pop() || path; }

function PathMenu({path,zh,onError,children}:{path:string;zh:boolean;onError:(error:string)=>void;children:React.ReactElement}) {
  return <ContextMenu.Root>
    <ContextMenu.Trigger render={children}/>
    <ContextMenu.Portal container={document.querySelector('.workspace-app')}>
      <ContextMenu.Positioner className="base-positioner">
        <ContextMenu.Popup className="agent-picker-menu base-popup">
          <ContextMenu.Item nativeButton render={<button type="button"/>} onClick={async()=>{
            try { if (navigator.clipboard) await navigator.clipboard.writeText(path);
              else {
                const field=document.createElement('textarea');
                field.value=path;
                document.body.append(field);
                try { field.select(); if (!document.execCommand('copy')) throw new Error(zh?'复制失败':'Copy failed'); }
                finally { field.remove(); }
              } } catch(e) { onError(String(e)); }
          }}><Copy size={14}/>{zh?'复制完整路径':'Copy full path'}</ContextMenu.Item>
        </ContextMenu.Popup>
      </ContextMenu.Positioner>
    </ContextMenu.Portal>
  </ContextMenu.Root>;
}

export function SessionFiles({api,taskId,zh,open,selected,collapse,onRefresh}:Props) {
  const call = useRef(api);
  call.current = api;
  const [root,setRoot] = useState<RootInfo>();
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
  async function load(path:string) {
    if (paths.current.has(path)) return;
    paths.current.add(path);
    const version = generation.current;
    try {
      const {entries,root} = await call.current<Page>('sessionFiles',{id:taskId,path});
      if (version === generation.current) { if (root) setRoot(root); setFolders(old=>({...old,[path]:entries})); }
    } catch (e) {
      if (version === generation.current) { paths.current.delete(path); setError(String(e)); }
    }
  }
  useEffect(()=>{
    generation.current++;
    paths.current.clear();
    setFolders({});
    for (const path of ['',...expanded]) void load(path);
    return ()=>{generation.current++};
  },[taskId,revision]);

  useEffect(()=>{
    let stale = false;
    setResults([]); setError(''); setLimited(false); setBusy(searching);
    if (!searching) return;
    const timer = window.setTimeout(async ()=>{
      let cursor:string|undefined;
      let total = 0;
      try {
        do {
          const page:Page = await call.current<Page>('sessionFiles',cursor ? {id:taskId,cursor} : {id:taskId,mode,q:query.trim()});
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
  },[query,mode,taskId,revision]);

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
      {root && <PathMenu path={root.path} zh={zh} onError={setError}><button className="files-root" title={root.path}><FolderOpen size={15}/><strong>{root.name}</strong></button></PathMenu>}
      <button className="files-icon" title={zh?'收起目录':'Hide explorer'} aria-label={zh?'收起目录':'Hide explorer'} onClick={collapse}><ChevronsRight size={15}/></button>
    </header>
    <div className="files-toolbar">
      <div className="files-field">
        <Search size={15} aria-hidden="true"/>
        <input ref={searchInput} type="search" value={query}
          placeholder={mode==='name' ? (zh?'搜索文件名或路径':'Search names or paths') : (zh?'搜索文件内容':'Search file contents')}
          aria-label={zh?'搜索工作目录':'Search workspace'} onChange={e=>setQuery(e.target.value)}
          onKeyDown={e=>{
            if (e.nativeEvent.isComposing) return;
            if (e.key==='Enter' && searching && results[0]) { e.preventDefault(); select(results[0]); }
            if (e.key==='Escape' && query) { e.preventDefault(); e.stopPropagation(); setQuery(''); }
          }}/>
        {query && <button type="button" className="files-clear" aria-label={zh?'清除搜索':'Clear search'}
          onClick={()=>{setQuery('');searchInput.current?.focus()}}><CircleX size={14}/></button>}
      </div>
      <button type="button" className="files-icon" aria-pressed={mode==='name'} aria-label={zh?'按文件名搜索':'Search by name'} title={zh?'按文件名搜索':'Search by name'}
        onClick={()=>setMode(mode==='name'?'content':'name')}><FileSearch size={15}/></button>
      <button type="button" className="files-icon" aria-label={zh?'刷新文件':'Refresh files'} title={zh?'刷新文件':'Refresh files'} onClick={()=>{refresh(n=>n+1);onRefresh()}}><RefreshCw size={15}/></button>
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="files-scroll" ref={scroll}>
      <div style={{height:list.getTotalSize(),position:'relative'}}>
        {list.getVirtualItems().map(item=>{
          const {entry,depth} = rows[item.index];
          const isOpen = expanded.has(entry.path);
          const fullPath=root ? root.path+(root.path.endsWith(root.separator)?'':root.separator)+entry.path.split('/').join(root.separator) : entry.path;
          return <PathMenu key={entry.path+':'+(entry.hit?.line??0)} path={fullPath} zh={zh} onError={setError}><button className="files-row" data-selected={entry.path===selected} title={fullPath} aria-expanded={entry.directory?isOpen:undefined}
            onClick={()=>select(entry)} style={{height,transform:'translateY('+item.start+'px)',paddingInlineStart:10+depth*14}}>
            {entry.directory?<><ChevronRight size={13} style={{transform:isOpen?'rotate(90deg)':undefined}}/>{isOpen?<FolderOpen size={15}/>:<Folder size={15}/>}</>:<FileText size={15} style={{marginInlineStart:searching?0:18}}/>}
            <span><strong>{entry.hit ? entry.path+':'+entry.hit.line : name(entry.path)}</strong>
              {entry.hit?<small>{entry.hit.before}<mark>{entry.hit.matched}</mark>{entry.hit.after}</small>:searching&&<small>{entry.path}</small>}</span>
          </button></PathMenu>;
        })}
      </div>
      {!error && !rows.length && <p role="status">{busy || (!searching && !folders['']) ? (zh?'加载中…':'Loading…') : searching?(zh?'无匹配结果':'No matches'):(zh?'空目录':'Empty folder')}</p>}
      {limited && <p role="status">{zh?'已显示前 200 条结果':'Showing the first 200 results'}</p>}
    </div>
  </div>;
}
