import {useEffect, useId, useMemo, useRef, useState, type ReactNode} from 'react';
import {Button} from '@base-ui/react/button';
import {useVirtualizer} from '@tanstack/react-virtual';
import {Check, CircleAlert, LoaderCircle, Minus, RefreshCw, Search, Users} from 'lucide-react';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {groupOptions, toggleGroups, type FeishuGroup, type GroupPage} from './feishuGroups';
import {useDebounced} from './radarData';

export function FeishuGroupAvatar({avatar}:{avatar?:string|null}) {
  return <span className="group-avatar" aria-hidden="true">
    <Users size={15}/>
    {avatar&&<img key={avatar} src={avatar} alt="" loading="lazy" referrerPolicy="no-referrer"
      onError={event=>{event.currentTarget.hidden=true}}/>}
  </span>;
}

type Props = {
  api:WorkspaceApi; hostId:string; account:string; disabled:boolean;
  value:FeishuGroup[]; onChange:(groups:FeishuGroup[])=>void; connection?:ReactNode;
  pinned?:string[]; excluded?:string[];
};

export function FeishuGroupPicker({api,hostId,account,disabled,value,onChange,connection,
  pinned=[],excluded=[]}:Props) {
  const [page,setPage]=useState<GroupPage>({groups:[]});
  const [cursor,setCursor]=useState<string>();
  const [revision,setRevision]=useState(0);
  const [busy,setBusy]=useState(true), [error,setError]=useState('');
  const [query,setQuery]=useState(''), search=useDebounced(query);
  const [highlight,setHighlight]=useState('');
  const ref=useRef(api); ref.current=api;
  const list=useRef<HTMLDivElement>(null), id=useId();
  useEffect(()=>{
    let current=true;
    setBusy(true);
    setError('');
    void ref.current<GroupPage>('feishuGroups',{hostId,id:account,cursor}).then(next=>{
      if(!current)return;
      setPage(prev=>{
        if(!cursor)return next;
        const unique=new Map([...prev.groups,...next.groups].map(g=>[g.target,g]));
        return {...next,groups:[...unique.values()]};
      });
    }).catch(e=>{if(current)setError(String(e))}).finally(()=>{if(current)setBusy(false)});
    return ()=>{current=false};
  },[hostId,account,cursor,revision]);

  const {rows,projects}=useMemo(()=>{
    const rows=groupOptions(page.groups,query,pinned,excluded);
    return {rows,projects:rows.filter(row=>row.project)};
  },[page.groups,query,pinned,excluded]);
  const showAllProjects=!query.trim()&&projects.length>1;
  const active=rows.findIndex(row=>row.target===highlight);
  const virtual=useVirtualizer({count:rows.length,getScrollElement:()=>list.current,
    estimateSize:()=>44,overscan:4,getItemKey:i=>rows[i].target});
  const visible=virtual.getVirtualItems();
  const nearEnd=(visible.at(-1)?.index??-1)>=rows.length-5;
  // A project group may be older than the first page of recent chats.
  const morePinned=!query.trim()&&projects.length<pinned.length;
  useEffect(()=>{
    if(!busy&&!error&&page.cursor&&(nearEnd||morePinned)&&search===query.trim())setCursor(page.cursor);
  },[page.cursor,nearEnd,morePinned,busy,error,search,query]);
  function refresh(){
    setHighlight('');
    setCursor(undefined);
    setRevision(v=>v+1);
    list.current?.scrollTo(0,0);
  }
  const pending=busy||Boolean(page.cursor&&!error);
  const selected=new Set(value.map(group=>group.target));
  function toggle(group:FeishuGroup) {
    onChange(toggleGroups(value,[group]));
  }
  function toggleProjects() {
    if(morePinned&&page.cursor)return;
    onChange(toggleGroups(value,projects));
  }
  useEffect(()=>{
    if(!value.length||disabled||pending||error)return;
    // Reconcile against the full directory after refresh, never the search results.
    const available=new Set(page.groups.map(group=>group.target));
    const next=value.filter(({target})=>available.has(target)&&!excluded.includes(target));
    if(next.length!==value.length)onChange(next);
  },[value,disabled,pending,error,page.groups,excluded,onChange]);

  const checkedProjects=projects.filter(group=>selected.has(group.target)).length;
  const allProjectsChecked=projects.length>0&&checkedProjects===projects.length;
  const allProjectsState=allProjectsChecked?'checked':checkedProjects>0?'mixed':'unchecked';
  const reload=<Button type="button" className="group-refresh" disabled={disabled||busy}
    aria-label={uiText('refresh')} title={uiText('refresh')} onClick={refresh}>
    <RefreshCw size={16} className={busy?'spin':''}/>
  </Button>;
  return <div className="feishu-picker">
    {connection&&<div className="group-connection">{connection}{reload}</div>}
    <div className="group-search">
      <Search size={16}/>
      <input type="search" role="combobox" aria-controls={id} aria-expanded={rows.length>0} aria-autocomplete="list"
        aria-activedescendant={active>=0&&rows[active]?id+'-'+active:undefined}
        placeholder={uiText('searchGroups')} aria-label={uiText('searchGroups')}
        autoFocus={!connection} autoComplete="off" autoCapitalize="none" spellCheck={false} disabled={disabled}
        value={query} onChange={event=>{
          setQuery(event.target.value);setHighlight('');list.current?.scrollTo(0,0);
        }} onKeyDown={event=>{
          if(event.nativeEvent.isComposing)return;
          if(event.key==='Enter'){
            event.preventDefault();event.stopPropagation();
            const row=rows[active]??(rows.length===1?rows[0]:undefined);
            if(row)toggle(row);
          }else if(event.key==='ArrowDown'||event.key==='ArrowUp'){
            event.preventDefault();
            if(!rows.length)return;
            const index=Math.min(rows.length-1,Math.max(0,active+(event.key==='ArrowDown'?1:-1)));
            virtual.scrollToIndex(index);setHighlight(rows[index].target);
          }
        }}/>
      {!connection&&reload}
    </div>
    <div className="group-list" hidden={!rows.length}>
      {showAllProjects&&<Button type="button" role="checkbox"
        aria-checked={allProjectsChecked?true:checkedProjects>0?'mixed':false}
        disabled={disabled||(morePinned&&!!page.cursor)} className="group-all"
        onClick={toggleProjects}>
        <span className="group-all-label">{uiText('allProjectGroups')}</span>
        <span className="group-all-count">{checkedProjects>0&&!allProjectsChecked?`${checkedProjects}/${projects.length}`:projects.length}</span>
        <span className="group-check" data-state={allProjectsState} aria-hidden="true">
          {allProjectsChecked?<Check size={12} strokeWidth={2.75}/>:checkedProjects>0?<Minus size={12} strokeWidth={2.75}/>:null}
        </span>
      </Button>}
      <div className="group-options" role="listbox" aria-multiselectable="true" aria-label={uiText('group')} id={id} ref={list}
        aria-busy={busy} style={{height:Math.min(rows.length,4)*44}}>
        <div style={{height:virtual.getTotalSize(),position:'relative'}}>
          {visible.map(({index,start,key})=>{
            const row=rows[index];
            const checked=selected.has(row.target);
            const title=row.name||row.target;
            return <Button key={key} type="button" role="option" id={id+'-'+index} aria-selected={checked}
              data-active={index===active} data-divider={index>0} data-first={index===0} data-last={index===rows.length-1}
              disabled={disabled} tabIndex={-1} title={title}
              className="group-option" style={{transform:'translateY('+start+'px)'}}
              onClick={()=>{setHighlight('');toggle(row)}}>
              <FeishuGroupAvatar avatar={row.avatar}/>
              <span className="group-title">{title}</span>
              {row.duplicate&&<small>…{row.target.slice(-6)}</small>}
              {row.project&&<small>{uiText('project')}</small>}
              <span className="group-check" data-state={checked?'checked':'unchecked'} aria-hidden="true">
                {checked&&<Check size={12} strokeWidth={2.75}/>}
              </span>
            </Button>;
          })}
        </div>
      </div>
    </div>
    {error?<div className="group-state" role="alert" title={error}><CircleAlert size={16}/>{uiText('groupLoadError')}
      <Button type="button" disabled={disabled} onClick={()=>setRevision(n=>n+1)}>{uiText('retry')}</Button></div>
      :busy?<div className="group-state" role="status"><LoaderCircle size={16} className="spin"/>{uiText('loading')}</div>
      :!rows.length&&!pending&&<div className="group-state" role="status"><Users size={16}/>
        {uiText(query.trim()?'noMatchingResults':'noGroupsFound')}
        <Button type="button" disabled={disabled} onClick={refresh}>{uiText('refresh')}</Button></div>}
  </div>;
}
