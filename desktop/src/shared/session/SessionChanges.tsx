import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import React,{useEffect,useMemo,useRef,useState} from 'react';
import {ChevronDown,ChevronRight,FileDiff,Folder,FolderOpen,SquareDot,SquareMinus,SquarePlus} from 'lucide-react';

import {useVirtualizer} from '@tanstack/react-virtual';

type Change={path:string;status:string;added:number|null;removed:number|null;oversized?:boolean};
type Branch={path:string;dirs:Map<string,Branch>;files:Change[]};
function directory(path:string):Branch { return {path,dirs:new Map(),files:[]}; }
function group(entries:Change[]) {
  const root=directory('');
  for(const entry of [...entries].sort((a,b)=>a.path.localeCompare(b.path,undefined,{numeric:true}))){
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

type Props={api:WorkspaceApi;taskId:string;visible:boolean;revision:string;selected?:string;rowHeight?:number;open:(path:string)=>void};
export function SessionChanges({api,taskId,visible,revision,selected,rowHeight=24,open}:Props){
  const [entries,setEntries]=useState<Change[]>();
  const [error,setError]=useState('');
  const [closed,setClosed]=useState(new Set<string>());
  const scroll=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    if(!visible)return;
    let stale=false;
    const timer=setTimeout(()=>{
      void api<{entries:Change[]}>('sessionChanges',{id:taskId}).then(page=>{
        if(!stale){setEntries(page.entries);setError('')}
      }).catch(e=>{if(!stale)setError(String(e))});
    },120);
    return ()=>{stale=true; clearTimeout(timer)};
  },[api,taskId,revision,visible]);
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
    <header><FileDiff size={14}/><strong>{uiText('changedFiles')}</strong>{entries&&<small>{entries.length}</small>}</header>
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
