import React,{useEffect,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {Check,ChevronDown,GitBranch,RefreshCw,Search} from 'lucide-react';
import {workspaceError,type WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {Modal} from '../../ui/Modal';

type Branches={current:string|null;local:string[];remote:string[]};
type Props={sheet?:boolean;api:WorkspaceApi;hostId:string;id:string;session:boolean;disabled:boolean;value:string;choose:(ref:string)=>void};

export function BranchPicker({sheet,api,hostId,id,session,disabled,value,choose}:Props){
  const [data,setData]=useState<Branches>();
  const [open,setOpen]=useState(false),[query,setQuery]=useState('');
  const [loading,setLoading]=useState(false),[error,setError]=useState('');
  const [limit,setLimit]=useState(80);
  const list=useRef<HTMLDivElement>(null);
  const request=useRef(0);
  async function load(refresh:boolean){
    const token=++request.current;
    setLoading(true);setError('');
    try{
      const result=await api<Branches>('projectBranches',{hostId,id,refresh});
      if(token===request.current)setData(result);
    }catch(e){if(token===request.current)setError(workspaceError(e))}
    finally{if(token===request.current)setLoading(false)}
  }
  useEffect(()=>{void load(false);return ()=>{request.current++}},[hostId,id]);
  function toggle(next:boolean){
    setOpen(next);
    if(next){setQuery('');setLimit(80);void load(true)}
  }
  const title=uiText('selectBranch');
  const label=value.replace(/^refs\/(heads|remotes)\//,'')||(session?uiText('useTopicTree'):data?.current||uiText('currentBranch'));
  const trigger=<button type="button" className="branch-trigger" disabled={disabled} title={label} aria-label={title+' '+label}>
    <GitBranch size={15}/><strong>{label}</strong><ChevronDown size={14}/>
  </button>;
  function row(ref:string,name:string){
    return <button type="button" key={ref} title={name} aria-pressed={value===ref} onClick={()=>{choose(ref);toggle(false)}}>
      <GitBranch size={16}/><span>{name}</span>{value===ref&&<Check size={16}/>}
    </button>;
  }
  if(!open&&sheet)return React.cloneElement(trigger,{onClick:()=>toggle(true)});
  const term=query.trim().toLowerCase();
  const matches=(name:string)=>name.toLowerCase().includes(term);
  const local=data?.local.filter(matches)??[],remote=data?.remote.filter(matches)??[];
  const content=<div className="branch-picker" onKeyDown={e=>{
    if(e.nativeEvent.isComposing)return;
    if(e.key==='Enter'&&e.target instanceof HTMLInputElement){
      e.preventDefault();list.current?.querySelector<HTMLButtonElement>('button')?.click();
    }
    if(e.key==='ArrowDown'||e.key==='ArrowUp'){
      e.preventDefault();
      const nodes=Array.from(e.currentTarget.querySelectorAll<HTMLElement>('input,.branch-list button'));
      nodes[Math.max(0,nodes.indexOf(e.target as HTMLElement)+(e.key==='ArrowDown'?1:-1))]?.focus();
    }
  }}>
    <div className="branch-search"><Search size={16}/>
      <input type="search" placeholder={uiText('searchBranches')} aria-label={uiText('searchBranches')} value={query} onChange={e=>{setQuery(e.target.value);setLimit(80);list.current?.scrollTo(0,0)}}/>
      <button type="button" aria-label={uiText('refresh')} disabled={loading} onClick={()=>load(true)}><RefreshCw size={16} className={loading?'spin':''}/></button>
    </div>
    {error&&<div role="alert">{error}<button type="button" onClick={()=>load(true)}>{uiText('retry')}</button></div>}
    <div className="branch-list" ref={list} onScroll={e=>{
      const el=e.currentTarget;
      if(el.scrollHeight-el.scrollTop-el.clientHeight<160)setLimit(n=>n+80);
    }}>
      {session&&!term&&row('',uiText('useTopicTree'))}
      {!!local.length&&<><h3>{uiText('localBranches')}</h3>{local.slice(0,limit).map(name=>row(!session&&name===data?.current?'':'refs/heads/'+name,name))}</>}
      {!!remote.length&&<><h3>{uiText('remoteBranches')}</h3>{remote.slice(0,limit).map(name=>row('refs/remotes/'+name,name))}</>}
      {!local.length&&!remote.length&&!error&&<p>{uiText(loading?'loading':'noResults')}</p>}
    </div>
  </div>;
  if(sheet)return <>{trigger}<Modal className="branch-sheet" aria-label={title} onClose={()=>toggle(false)}><h2>{title}</h2>{content}</Modal></>;
  return <Popover.Root open={open} onOpenChange={toggle}>
    <Popover.Trigger render={trigger}/>
    <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" align="start" sideOffset={6} collisionPadding={8}>
      <Popover.Popup className="base-popup branch-popup" aria-label={title} initialFocus={()=>list.current?.parentElement?.querySelector('input')??true}>{open&&content}</Popover.Popup>
    </Popover.Positioner></Popover.Portal>
  </Popover.Root>;
}
