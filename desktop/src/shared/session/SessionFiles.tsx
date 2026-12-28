import {workspaceError,type WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import React, {useEffect, useRef, useState} from 'react';
import {useVirtualizer} from '@tanstack/react-virtual';
import {TooltipButton} from '../../ui/TooltipButton';
import {ChevronRight, FileText, Folder, FolderOpen, RefreshCw, Search, CircleX, FileSearch, ChevronsRight, ListCollapse, LoaderCircle, FileCode, FileImage, FileJson, FileSpreadsheet, File, Undo2, X} from 'lucide-react';
import {filePicker} from '../../api/host';
import {FileTreeMenu,FileOptions,type TreeAction} from './FileTreeMenu';
import {baseName as name,parentPath,childPath,topLevel,transfer,inverse,remap,fileDragType,type FileEdit,type FileResult} from './fileActions';
import type {Change} from './SessionChanges';
import {fullPath as fileAddress,type RootInfo} from './fileLinks';


type Hit = {line:number; before:string; matched:string; after:string};
type Entry = {path:string; directory:boolean; hit?:Hit};
type Page = {root?:RootInfo; entries:Entry[]; cursor?:string};
type Row = {entry:Entry; depth:number};
type Props = {
  restoredPanel?:boolean; desktop:boolean; local:boolean; changes:Change[]; edit?:(edits:FileEdit[])=>Promise<FileResult>; terminal?:(directory:string)=>void;
  visible:boolean;changeVersion:string;root?:RootInfo;setRoot:(root:RootInfo)=>void;api:WorkspaceApi; taskId:string;  selected?:string; collapse:()=>void; onRefresh:()=>void; open:(path:string,line?:number)=>void};

const rootEntry:Entry={path:'',directory:true};
function fileIcon(path:string){
  if(/\.(tsx?|jsx?|css|html|rs|py|sh|go|swift|java|cpp|h|c)$/i.test(path))return FileCode;
  if(/\.(json|ya?ml|toml)$/i.test(path))return FileJson;
  if(/\.(png|jpg|gif|webp|jpeg|svg)$/i.test(path))return FileImage;
  if(/\.(csv|xlsx?)$/i.test(path))return FileSpreadsheet;
  if(/\.(md|txt|pdf|log)$/i.test(path))return FileText;
  return File;
}
function directory(entry:Entry){return entry.directory?entry.path:parentPath(entry.path)}
type Naming={dir:string;original?:string;folder:boolean;value:string};
type Clipboard={paths:string[];cut:boolean};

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

export function SessionFiles({restoredPanel,desktop,local,edit,terminal,changes,visible,changeVersion,root,setRoot,api,taskId,open,selected,collapse,onRefresh}:Props) {
  const call = useRef(api);
  call.current = api;
  const [folders,setFolders] = useState<Record<string,Entry[]>>({});
  const [expanded,setExpanded] = useState(new Set<string>());
  const [hidden,setHidden]=useState(()=>!desktop||localStorage.getItem('files.hidden')!=='false');
  const [ignored,setIgnored]=useState(()=>!desktop||localStorage.getItem('files.ignored')!=='false');
  const [scope,setScope]=useState('');
  const [picked,pick]=useState<string[]>([]);
  const anchor=useRef('');
  const opening=useRef('');
  const [clip,setClip]=useState<Clipboard>();
  const [naming,rename]=useState<Naming>();
  const [pending,setPending]=useState(false);
  const [drop,setDrop]=useState<string>();
  const [undo,setUndo]=useState<FileEdit[][]>([]);
  const [notice,setNotice]=useState('');
  const [target,setTarget]=useState<Entry>(rootEntry);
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
      const {entries,root} = await call.current<Page>('sessionFiles',{id:taskId,path,...(!ignored&&{hide_ignored:true}),...(passive?{existing_only:true}:{})});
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
      const passive=(!!restoredPanel && revision===0) || (!!folders[''] && lastRefresh.current===revision);
      lastRefresh.current=revision;
      for (const path of ['',...expanded]) void load(path,passive);
    },folders['']?100:0);
    return ()=>{clearTimeout(timer);generation.current++};
  },[taskId,revision,visible,searching,changeVersion,restoredPanel,ignored]);

  useEffect(()=>{
    let stale = false;
    if(!visible)return;
    setResults([]); setLimited(false); setBusy(searching);
    if (!searching) { lastSearch.current=''; return; }
    const timer = window.setTimeout(async ()=>{
      const search=JSON.stringify([taskId,mode,query,scope,revision]);
      const passive=lastSearch.current===search;
      lastSearch.current=search;
      let cursor:string|undefined;
      let total = 0;
      try {
        do {
          const page:Page = await call.current<Page>('sessionFiles',cursor ? {id:taskId,cursor} : {id:taskId,mode,q:query.trim(),path:scope,...(passive?{existing_only:true}:{})});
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
  },[query,mode,taskId,revision,visible,changeVersion,scope]);

  const statuses=React.useMemo(()=>{
    const map=new Map<string,string>();
    if(desktop)for(const {path,status} of changes){
      map.set(path,status);
      for(let dir=parentPath(path);dir;dir=parentPath(dir))map.set(dir,'M');
    }
    return map;
  },[changes,desktop]);
  const rows=React.useMemo(()=>{
    const rows:Row[] = [];
    function append(path:string, depth:number) {
      if(naming&&!naming.original&&naming.dir===path)rows.push({entry:{path:childPath(path,''),directory:naming.folder},depth});
      for (const entry of (Object.hasOwn(folders,path) ? folders[path] : [])) {
        if(!hidden&&name(entry.path).startsWith('.'))continue;
        rows.push({entry,depth});
        if (entry.directory && expanded.has(entry.path)) append(entry.path,depth+1);
      }
    }
    if (searching) results.forEach(entry=>rows.push({entry,depth:0}));
    else append('',0);
    return rows;
  },[folders,expanded,hidden,results,searching,naming]);
  const height = searching ? 40 : 24;
  const list = useVirtualizer({count:rows.length,getScrollElement:()=>scroll.current,estimateSize:()=>height,overscan:8});
  useEffect(()=>{list.measure()},[height]);
  const focusPath=useRef<string|undefined>(undefined);
  function reveal(path:string,focus=false){
    if(!path)return;
    if(focus)focusPath.current=path;
    setExpanded(old=>{
      const next=new Set(old);
      for(let dir=parentPath(path);dir;dir=parentPath(dir))next.add(dir);
      return next;
    });
    for(let dir=parentPath(path);dir;dir=parentPath(dir))void load(dir,!!restoredPanel&&revision===0);
  }
  const locate=useRef<string|undefined>(undefined);
  function locateFile(path:string){
    setQuery('');setScope('');pick([path]);anchor.current=path;
    locate.current=path;reveal(path);
  }
  useEffect(()=>{
    if(!desktop||!visible||!selected)return;
    const requested=opening.current;
    opening.current='';
    if(searching||selected===requested)return;
    locateFile(selected);
  },[selected,visible]);
  const editing=naming&&(naming.original??childPath(naming.dir,''));
  React.useLayoutEffect(()=>{
    const path=editing??focusPath.current??locate.current;
    if(path===undefined)return;
    const index=rows.findIndex(r=>r.entry.path===path);
    if(index<0)return;
    list.scrollToIndex(index,{align:'auto'});
    if(path===locate.current)locate.current=undefined;
    if(path===focusPath.current){
      const el=scroll.current?.querySelector<HTMLElement>('[data-index="'+index+'"]');
      if(el){focusPath.current=undefined;el.focus({preventScroll:true})}
    }
  });
  function select(entry:Entry) {
    if (!entry.directory) {
      opening.current=entry.path===selected?'':entry.path;
      return open(entry.path,entry.hit?.line);
    }
    const next = new Set(expanded);
    if (next.has(entry.path)) next.delete(entry.path);
    else { next.add(entry.path); void load(entry.path); }
    setExpanded(next);
  }
  function choose(entry:Entry,shift=false,toggle=false){
    if(shift&&anchor.current){
      const a=rows.findIndex(row=>row.entry.path===anchor.current);
      const b=rows.findIndex(row=>row.entry.path===entry.path);
      if(a>=0&&b>=0){pick([...new Set(rows.slice(Math.min(a,b),Math.max(a,b)+1).map(r=>r.entry.path))]);return}
    }
    anchor.current=entry.path;
    pick(toggle?(picked.includes(entry.path)?picked.filter(p=>p!==entry.path):[...picked,entry.path]):[entry.path]);
  }
  function selection(entry:Entry){return picked.includes(entry.path)?picked:[entry.path]}
  function begin(entry:Entry,action:'newFile'|'newFolder'|'rename'){
    const original=action==='rename'?entry.path:undefined;
    const dir=original?parentPath(original):directory(entry);
    setError('');setQuery('');setScope('');
    rename({dir,original,folder:original?entry.directory:action==='newFolder',value:original?name(original):''});
    reveal(original??childPath(dir,''));
  }
  async function run(edits:FileEdit[],undoing=false){
    if(!edit||pending||!edits.length)return false;
    setPending(true);setError('');setNotice('');
    try{
      const result=await edit(edits);
      const done=edits.slice(0,result.changes.length);
      if(result.error)setError(result.error);
      if(!done.length)return false;
      if(undoing){
        const rest=edits.slice(done.length);
        setUndo(old=>[...old.slice(0,-1),...(rest.length?[rest]:[])]);
      }else{
        setUndo(old=>[...old.slice(-49),inverse(edits,result)]);
        if(done[0].action==='trash')setNotice(done.map(e=>name(e.path)).join(', '));
      }
      if(clip){
        const paths=clip.paths.flatMap(path=>remap(path,done)??[]);
        setClip(paths.length&&!(clip.cut&&done.some(e=>e.action==='move'))?{...clip,paths}:undefined);
      }
      const updated=result.changes.map(c=>c.to??c.path);
      const removed=done[0].action==='trash';
      const index=rows.findIndex(r=>r.entry.path===done[0].path);
      setExpanded(old=>new Set([...old].flatMap(p=>remap(p,done)??[])));
      pick(removed?[]:updated);
      if(!removed){
        setQuery('');setScope('');anchor.current=updated[0];reveal(updated[0],true);
        if(done[0].action==='file'&&done[0].data===undefined&&!undoing)open(updated[0]);
      }else{
        const adjacent=rows.slice(index+1).find(r=>remap(r.entry.path,done))??rows[index-1];
        if(adjacent)focusPath.current=adjacent.entry.path;
      }
      rename(undefined);
      refresh(n=>n+1);
      return !result.error;
    }catch(e){setError(workspaceError(e))}
    finally{setPending(false)}
  }
  function commit(){
    if(!naming||pending)return;
    const {dir,original,value,folder}=naming;
    if(!value.trim()||value.includes('/')||value==='.'||value==='..'){setError(uiText('invalidFileName'));return}
    const path=childPath(dir,value);
    if(path===original){rename(undefined);return}
    void run([original?{action:'move',path:original,to:path}:{action:folder?'folder':'file',path}]);
  }
  function act(action:TreeAction,entry=target){
    const paths=selection(entry);
    const dir=directory(entry);
    const fail=(e:unknown)=>setError(workspaceError(e));
    switch(action){
      case 'copyFullPath':case 'copyRelativePath':
        return void copyText(paths.map(p=>action==='copyRelativePath'?p:p?fileAddress(p,root):root?.path??'').join('\n')).catch(fail);
      case 'showInFinder':
        return void filePicker?.revealFile(entry.path?fileAddress(entry.path,root):root?.path??'').catch(fail);
      case 'openInTerminal':return terminal?.(dir);
      case 'findInFolder':
        setScope(dir);setMode('content');setQuery('');pick([]);
        requestAnimationFrame(()=>searchInput.current?.focus());return;
      case 'newFile':case 'newFolder':case 'rename':return begin(entry,action);
      case 'cut':case 'copy':setClip({paths,cut:action==='cut'});return;
      case 'duplicateFile':return void run(topLevel(paths).map(path=>({action:'copy',path,to:path})));
      case 'paste':if(clip)void run(transfer(clip.paths,dir,!clip.cut));return;
      case 'moveToTrash':return void run(topLevel(paths).map(path=>({action:'trash',path})));
      case 'undoMove':if(undo.length)void run(undo.at(-1)!,true);return;
    }
  }
  function keys(e:React.KeyboardEvent,index:number){
    if(!desktop||naming||e.nativeEvent.isComposing)return;
    const entry=rows[index]?.entry??rootEntry;
    const mod=e.metaKey||e.ctrlKey;
    const key=e.key.toLowerCase();
    let next=index;
    if(pending)return;
    if(index<0&&key==='arrowdown'&&rows.length)next=0;
    else if(mod&&key==='a')pick([...new Set(rows.map(r=>r.entry.path))]);
    else if(key==='escape'){setClip(undefined);pick([])}
    else if(edit&&mod&&key==='z'&&!e.shiftKey)act('undoMove',entry);
    else if(edit&&mod&&key==='v')act('paste',entry);
    else if(!entry.path)return;
    else if(edit&&mod&&['c','x','d'].includes(key))act(key==='c'?'copy':key==='x'?'cut':'duplicateFile',entry);
    else if(edit&&(key==='delete'||(mod&&key==='backspace')))act('moveToTrash',entry);
    else if(edit&&(key==='f2'||(key==='enter'&&!mod&&navigator.platform.includes('Mac'))))act('rename',entry);
    else if(key==='enter'||(mod&&key==='arrowdown')||key===' ')select(entry);
    else if(key==='arrowdown'||key==='arrowup')next=Math.max(0,Math.min(rows.length-1,index+(key==='arrowdown'?1:-1)));
    else if(key==='home'||key==='end')next=key==='home'?0:rows.length-1;
    else if(key==='arrowleft'){
      if(expanded.has(entry.path))select(entry);
      else next=rows.findIndex(r=>r.entry.path===parentPath(entry.path));
    }else if(key==='arrowright'&&entry.directory){
      if(!expanded.has(entry.path))select(entry);
      else if(rows[index+1]?.depth>rows[index].depth)next++;
    }else return;
    e.preventDefault();e.stopPropagation();
    if(next>=0&&next!==index){
      choose(rows[next].entry,e.shiftKey);
      list.scrollToIndex(next,{align:'auto'});
      requestAnimationFrame(()=>scroll.current?.querySelector<HTMLElement>('[data-index="'+next+'"]')?.focus({preventScroll:true}));
    }
  }
  const pickedSet=new Set(picked);
  const cutSet=new Set(clip?.cut?clip.paths:[]);
  const dragType=fileDragType(taskId);
  function dropDir(e:React.DragEvent){
    const index=(e.target as HTMLElement).closest<HTMLElement>('[data-index]')?.dataset.index;
    return directory(rows[Number(index)]?.entry??rootEntry);
  }
  function accept(e:React.DragEvent){
    return edit&&!pending&&(e.dataTransfer.types.includes(dragType)||(local&&e.dataTransfer.types.includes('Files')));
  }
  function dropped(e:React.DragEvent){
    e.preventDefault();setDrop(undefined);
    if(!accept(e))return;
    const dir=dropDir(e);
    const text=e.dataTransfer.getData(dragType);
    if(text){
      const entries:Entry[]=JSON.parse(text);
      void run(transfer(entries.map(v=>v.path),dir,e.altKey));
    }else void importFiles(Array.from(e.dataTransfer.files),dir);
  }
  async function importFiles(files:File[],dir:string){
    if(!files.length)return;
    if(files.some(f=>f.size>16*1024*1024)){setError(uiText('fileTooLarge'));return}
    setPending(true);
    try{
      const edits:FileEdit[]=[];
      let bytes=0;
      for(const f of files){
        if(bytes+f.size>16*1024*1024){
          if(!await run(edits.splice(0)))return;
          bytes=0;
        }
        bytes+=f.size;
        const data=await new Promise<string>((resolve,reject)=>{
          const reader=new FileReader();
          reader.onload=()=>resolve(String(reader.result).split(',')[1]);
          reader.onerror=()=>reject(reader.error);reader.readAsDataURL(f);
        });
        edits.push({action:'file',path:childPath(dir,f.name),data});
      }
      await run(edits);
    }catch(e){setError(workspaceError(e))}
    finally{setPending(false)}
  }
  const multi=selection(target).length>1;
  function menu(child:React.ReactElement,header=false){
    return <FileTreeMenu desktop={desktop} local={local&&!!filePicker} writable={!!edit&&!pending}
      root={header||!target.path} multiple={!header&&multi} canPaste={!!clip} canUndo={!!undo.length}
      run={action=>act(action,header?rootEntry:target)}>{child}</FileTreeMenu>;
  }
  const optionEntry=rows.find(row=>row.entry.path===picked[0])?.entry??rootEntry;
  const mac=navigator.platform.includes('Mac');
  return <div className="session-files" aria-busy={pending}>
    <header className="files-heading">
      {root && menu(<TooltipButton className="files-root" label={root.path} side="left" delay={200}
        aria-label={root.project || root.name}><FolderOpen size={15}/><strong>{root.project || root.name}</strong></TooltipButton>,true)}
      {desktop&&<>
        {pending?<LoaderCircle className="status-spin" size={15}/>:<button type="button" className="files-icon" aria-label={uiText('collapseAll')} title={uiText('collapseAll')}
          onClick={()=>{setExpanded(new Set());pick([]);setQuery('');setScope('')}}><ListCollapse size={16}/></button>}
        <FileOptions options={[
          ...edit?[{id:'newFile' as const,run:()=>begin(optionEntry,'newFile')},{id:'newFolder' as const,run:()=>begin(optionEntry,'newFolder')}]:[],
          ...selected?[{id:'locateFile' as const,run:()=>locateFile(selected)}]:[],
          {id:'showHidden',checked:hidden,run:()=>{localStorage.setItem('files.hidden',String(!hidden));setHidden(!hidden)}},
          {id:'showIgnored',checked:ignored,run:()=>{localStorage.setItem('files.ignored',String(!ignored));setIgnored(!ignored)}},
        ]}/>
      </>}
      <button className="files-icon" title={uiText('hideExplorer')} aria-label={uiText('hideExplorer')} onClick={collapse}><ChevronsRight size={15}/></button>
    </header>
    <div className="files-toolbar">
      <div className="files-field">
        <Search size={15} aria-hidden="true"/>
        <input ref={searchInput} type="search" value={query}
          placeholder={mode==='name' ? uiText('searchNamesOrPaths') : uiText('searchFileContents')}
          aria-label={uiText('searchWorkspace')} onChange={e=>{setQuery(e.target.value);pick([]);setError('')}}
          onKeyDown={e=>{
            if (e.nativeEvent.isComposing) return;
            if (e.key==='Enter' && searching && results[0]) { e.preventDefault(); select(results[0]); }
            if (e.key==='Escape' && (query||scope)) { e.preventDefault(); e.stopPropagation(); if(query)setQuery('');else setScope(''); }
          }}/>
        {query && <button type="button" className="files-clear" aria-label={uiText('clearSearch')}
          onClick={()=>{setQuery('');searchInput.current?.focus()}}><CircleX size={14}/></button>}
      </div>
      <button type="button" className="files-icon" aria-pressed={mode==='name'} aria-label={uiText('searchByName')} title={uiText('searchByName')}
        onClick={()=>setMode(mode==='name'?'content':'name')}><FileSearch size={15}/></button>
      <button type="button" className="files-icon" aria-label={uiText('refreshFiles')} title={uiText('refreshFiles')} onClick={()=>{setError('');refresh(n=>n+1);onRefresh()}}><RefreshCw size={15}/></button>
    </div>
    {scope&&<button className="files-notice" title={scope} onClick={()=>setScope('')}><Folder size={14}/><span>{scope}</span><X size={14}/></button>}
    {error && <p role="alert" onClick={()=>setError('')}>{error}</p>}
    {menu(<div className="files-scroll" ref={scroll} tabIndex={desktop?0:undefined} data-drop={drop===''}
      onContextMenuCapture={e=>{
        const i=(e.target as HTMLElement).closest<HTMLElement>('[data-index]')?.dataset.index;
        const entry=rows[Number(i)]?.entry??rootEntry;
        setTarget(entry);
        if(desktop&&!picked.includes(entry.path))entry.path?choose(entry):pick([]);
      }}
      onClick={e=>{if(desktop&&!(e.target as HTMLElement).closest('.files-row'))pick([])}}
      onKeyDown={e=>keys(e,Number((e.target as HTMLElement).closest<HTMLElement>('[data-index]')?.dataset.index??-1))}
      onDragOver={e=>{if(accept(e)){e.preventDefault();setDrop(dropDir(e));e.dataTransfer.dropEffect=e.altKey||!e.dataTransfer.types.includes(dragType)?'copy':'move'}}}
      onDragLeave={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))setDrop(undefined)}}
      onDrop={dropped}>
      <div style={{height:list.getTotalSize(),position:'relative'}}>
        {list.getVirtualItems().map(item=>{
          const {entry,depth} = rows[item.index];
          const isOpen = expanded.has(entry.path);
          const fullPath=fileAddress(entry.path,root);
          const style={height,transform:'translateY('+item.start+'px)',paddingInlineStart:10+depth*14};
          const Icon=desktop?fileIcon(entry.path):FileText;
          const icon=entry.directory?<><ChevronRight size={13} style={{transform:isOpen?'rotate(90deg)':undefined}}/>{isOpen?<FolderOpen size={15}/>:<Folder size={15}/>}</>:<Icon size={15} style={{marginInlineStart:searching?0:18}}/>;
          if(naming&&entry.path===editing)return <div key="naming" className="files-row" style={style}>{icon}
            <input autoFocus aria-label={uiText('fileName')} value={naming.value} readOnly={pending}
              onFocus={e=>{
                const dot=naming.value.lastIndexOf('.');
                e.target.setSelectionRange(0,!naming.folder&&dot>0?dot:naming.value.length);
              }}
              onChange={e=>{rename({...naming,value:e.target.value});setError('')}}
              onBlur={()=>{if(!pending)rename(undefined)}}
              onKeyDown={e=>{
                e.stopPropagation();
                if(e.nativeEvent.isComposing)return;
                if(e.key==='Enter'){e.preventDefault();commit()}
                if(e.key==='Escape'){e.preventDefault();rename(undefined);setError('')}
              }}/></div>;
          return <button key={entry.path+':'+(entry.hit?.line??0)} className="files-row" data-index={item.index}
            data-selected={picked.length?pickedSet.has(entry.path):entry.path===selected} title={fullPath} aria-expanded={entry.directory?isOpen:undefined}
            data-drop={drop===entry.path} data-cut={cutSet.has(entry.path)} data-status={statuses.get(entry.path)}
            draggable={desktop} onDragStart={e=>{
              const paths=selection(entry);
              const entries=new Map(rows.map(({entry})=>[entry.path,entry]));
              e.dataTransfer.setData(dragType,JSON.stringify(paths.map(path=>entries.get(path)).filter(Boolean)));
              e.dataTransfer.effectAllowed='copyMove';
              if(!picked.includes(entry.path))choose(entry);
            }} onDragEnd={()=>setDrop(undefined)}
            onClick={e=>{
              if(desktop){
                const toggle=mac?e.metaKey:e.ctrlKey;
                choose(entry,e.shiftKey,toggle);
                if(e.shiftKey||toggle)return;
              }
              select(entry);
            }} style={style}>
            {icon}
            <span><strong>{entry.hit ? entry.path+':'+entry.hit.line : name(entry.path)}</strong>
              {entry.hit?<small>{entry.hit.before}<mark>{entry.hit.matched}</mark>{entry.hit.after}</small>:searching&&<small>{entry.path}</small>}</span>
          </button>;
        })}
      </div>
      {!error && !rows.length && <p role="status">{busy || (!searching && !folders['']) ? uiText('loading') : searching?uiText('noMatches'):uiText('emptyFolder')}</p>}
      {limited && <p role="status">{uiText('showingTheFirst200Results')}</p>}
    </div>)}
    {notice&&<div className="files-notice" role="status">
      <span title={notice}>{notice}</span>
      <button onClick={()=>act('undoMove')}><Undo2 size={14}/>{uiText('undoMove')}</button>
      <button aria-label={uiText('close')} onClick={()=>setNotice('')}><X size={14}/></button>
    </div>}
  </div>;
}
