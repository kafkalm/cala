import {ToggleGroup} from '@base-ui/react/toggle-group';
import {Toggle} from '@base-ui/react/toggle';
import {workspaceError,type WorkspaceApi} from '../../api/workspace';
import {DiffView} from './SessionContent';
import type {FilePatch} from './transcript';
import {uiText} from '../../i18n';
import React,{useEffect,useMemo,useRef,useState} from 'react';
import {ChevronDown,ChevronRight,FileDiff,Folder,FolderOpen,SquareDot,SquareMinus,SquarePlus} from 'lucide-react';

import {useVirtualizer} from '@tanstack/react-virtual';

export type Change={path:string;status:string;added:number|null;removed:number|null;oversized?:boolean};
type Changes={entries:Change[];uncommitted?:Change[]};
export type ChangeScope='all'|'uncommitted';
type Branch={path:string;dirs:Map<string,Branch>;files:Change[]};
const byPath=new Intl.Collator(undefined,{numeric:true});
function directory(path:string):Branch { return {path,dirs:new Map(),files:[]}; }
function group(entries:Change[]) {
  const root=directory('');
  for(const entry of [...entries].sort((a,b)=>byPath.compare(a.path,b.path))){
    let node=root;
    for(const name of entry.path.split('/').slice(0,-1)){
      let child=node.dirs.get(name);
      if(!child){child=directory(node.path?node.path+'/'+name:name);node.dirs.set(name,child);}
      node=child;
    }
    node.files.push(entry);
  }
  return root;
}

type ReviewProps={api:WorkspaceApi;taskId:string;visible:boolean;revision:string};

// A file can appear in both lists with different hunks. Load the selected
// comparison inside the existing diff tab, leaving transcript patches intact.
export function ChangeDiff({api,taskId,visible,revision,path,scope}:ReviewProps & {path:string;scope:ChangeScope}){
  const [patch,setPatch]=useState<FilePatch>();
  const [error,setError]=useState('');
  useEffect(()=>{
    if(!visible)return;
    let stale=false;
    setError('');
    void api<FilePatch>('sessionChanges',{id:taskId,path,scope,...(patch?.path===path?{existing_only:true}:{})}).then(
      file=>{if(!stale)setPatch(file)},
      e=>{if(!stale)setError(workspaceError(e))},
    );
    return ()=>{stale=true};
  },[api,taskId,path,scope,revision,visible]);
  return <div className="tool-document-scroll">
    {error?<p role="alert" className="tool-error">{error}</p>:
      patch?.diff?<DiffView files={[patch]} full/>:<p role="status">{uiText(patch?'noChanges':'loading')}</p>}
  </div>;
}

type Props=ReviewProps & {restoredPanel?:boolean;onChanges?:(entries:Change[])=>void;selected?:string;rowHeight?:number;open:(path:string)=>void;
  scope?:ChangeScope;onScopeChange?:(scope:ChangeScope)=>void};
export function SessionChanges({restoredPanel,onChanges,api,taskId,visible,revision,selected,rowHeight=24,open,scope,onScopeChange}:Props){
  const [page,setPage]=useState<Changes>();
  const entries=scope==='uncommitted'&&page?.uncommitted?page.uncommitted:page?.entries;
  const scoped=!!onScopeChange;
  const [error,setError]=useState('');
  const [closed,setClosed]=useState(new Set<string>());
  const scroll=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    if(!visible)return;
    let stale=false;
    const timer=setTimeout(()=>{
      void api<Changes>('sessionChanges',{id:taskId,scope:scoped?'both':undefined,...(page||restoredPanel?{existing_only:true}:{})}).then(result=>{
        if(!stale){setPage(result);onChanges?.(result.uncommitted??result.entries);setError('')}
      }).catch(e=>{if(!stale)setError(workspaceError(e))});
    },120);
    return ()=>{stale=true; clearTimeout(timer)};
  },[api,taskId,revision,visible,scoped,restoredPanel]);
  const tree=useMemo(()=>group(entries||[]),[entries]);
  const rows=useMemo(()=>{
    const visibleRows:{path:string;label:string;depth:number;file?:Change}[]=[];
    function visit(node:Branch,depth:number){
      for(const [name,child] of node.dirs){
        let label=name,branch=child;
        while(!branch.files.length && branch.dirs.size===1){
          const [nextName,next]=branch.dirs.entries().next().value!;
          label+='/'+nextName;
          branch=next;
        }
        visibleRows.push({path:branch.path,label,depth});
        if(!closed.has(branch.path))visit(branch,depth+1);
      }
      for(const file of node.files)visibleRows.push({path:file.path,label:file.path.split('/').pop()!,depth,file});
    }
    visit(tree,0);
    return visibleRows;
  },[tree,closed]);
  const list=useVirtualizer({count:rows.length,getScrollElement:()=>scroll.current,estimateSize:()=>rowHeight,overscan:8});
  return <section className="session-changes" aria-label={uiText('changedFiles')}>
    {onScopeChange&&scope&&(!page||page.uncommitted)?
      <header className="changes-heading">
        <ToggleGroup className="changes-scope" aria-label={uiText('changedFiles')} value={[scope]}
          onValueChange={([next])=>{
            if(next!=='all'&&next!=='uncommitted')return;
            scroll.current?.scrollTo(0,0);
            onScopeChange(next);
          }}>
          <Toggle value="all" title={uiText('allChanges')}>
            <span className="scope-label">{uiText('allChanges')}</span><span className="scope-short">{uiText('all')}</span>
            {page&&<small>{page.entries.length}</small>}</Toggle>
          <Toggle value="uncommitted" title={uiText('uncommittedFiles')}><span>{uiText('gitDirty')}</span>
            {page?.uncommitted&&<small>{page.uncommitted.length}</small>}</Toggle>
        </ToggleGroup>
      </header>:
      <header><FileDiff size={14}/><strong>{uiText('changedFiles')}</strong>{entries&&<small>{entries.length}</small>}</header>}
    <div className="changes-scroll" ref={scroll}>{error&&<p role="alert">{error}</p>}<div style={{height:list.getTotalSize(),position:'relative'}}>
      {list.getVirtualItems().map(item=>{
        const {path,label,depth,file}=rows[item.index];
        const style:React.CSSProperties={position:'absolute',top:item.start,insetInlineStart:depth*13,width:'calc(100% - '+depth*13+'px)',height:rowHeight};
        if(!file){
          const expanded=!closed.has(path);
          return <button key={path} className="change-directory" style={style} title={path} aria-expanded={expanded}
            onClick={()=>setClosed(previous=>{const next=new Set(previous);if(expanded)next.add(path);else next.delete(path);return next})}>
            {expanded?<ChevronDown/>:<ChevronRight/>}{expanded?<FolderOpen/>:<Folder/>}<span>{label}</span></button>;
        }
        const Icon=file.status==='A'?SquarePlus:file.status==='D'?SquareMinus:SquareDot;
        return <button key={path} className="change-file" style={style} data-selected={selected===path} title={path} onClick={()=>open(path)}>
          <Icon className="change-status" data-status={file.status} aria-label={file.status}/>
          <span className="change-name">{label}</span>
          {file.added!==null && file.removed!==null ? <span className="change-counts"><b>+{file.added}</b><b>−{file.removed}</b></span> : <small>{file.oversized?uiText('largeFile'):uiText('binary')}</small>}
        </button>;
      })}
      </div>
      {!entries?.length&&!error&&<p role="status">{entries?uiText('noChanges'):uiText('loading')}</p>}
    </div>
  </section>;
}
