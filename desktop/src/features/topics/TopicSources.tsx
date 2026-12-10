import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {ArrowLeft,ArrowUpRight,ChevronDown,Copy,Link2,Plus,RefreshCw,Trash2,X} from 'lucide-react';
import {SourceIcon} from '../projects/RadarSourceIcon';
import {Modal} from '../../ui/Modal';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {mobileHostPage} from '../../api/mobileHost';
import type {WorkspaceApi} from './AgentPicker';

export type TopicSource={id:string;item_id:string;platform:string;label:string;open_url?:string|null;fallback_url?:string|null;excerpt?:string|null;evidence_count:number;manual_id?:string|null};
export type SourceSummary={primary:TopicSource|null;target_count:number;evidence_count:number;platforms:string[]};
type Props={topic:string;summary?:SourceSummary;api:WorkspaceApi;zh:boolean;refresh:()=>Promise<void>};
type Page={items:TopicSource[];next_offset:number|null;target_count:number;evidence_count:number};
const http=(url?:string|null)=>url&&/^https?:\/\//.test(url)?url:undefined;

function CopyExcerpt({text,zh}:{text:string;zh:boolean}){
 const [feedback,setFeedback]=useState('');
 return <button type="button" aria-label={zh?'复制原文':'Copy original text'} onClick={async()=>{
   try{await navigator.clipboard.writeText(text);setFeedback(zh?'已复制':'Copied')}
   catch{setFeedback(zh?'复制失败，重试':'Copy failed, retry')}
 }}><Copy size={12}/><span role="status">{feedback}</span></button>;
}
function SourceQuote({text,zh}:{text:string;zh:boolean}){
 const quote=useRef<HTMLQuoteElement>(null),[expanded,setExpanded]=useState(false),[overflow,setOverflow]=useState(false);
 useLayoutEffect(()=>{const el=quote.current;if(!el)return;
  const measure=()=>{if(!expanded)setOverflow(el.scrollHeight>el.clientHeight+1)};
  measure();const observer=new ResizeObserver(measure);observer.observe(el);return()=>observer.disconnect();
 },[text,expanded]);
 return <><blockquote ref={quote} data-expanded={expanded}>{text}</blockquote>{(overflow||expanded)&&<button className="topic-source-text-action" type="button" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}>{expanded?(zh?'收起':'Collapse'):(zh?'展开原文':'Read more')}</button>}</>;
}

function SourcePanel({topic,api,zh,refresh,close}:Props&{close:()=>void}){
 const ref=workspaceRef(topic),canEdit=!mobileHostPage||!ref.hostId;
 const [target,setTarget]=useState<TopicSource|null>(null),[revision,setRevision]=useState(0),[items,setItems]=useState<TopicSource[]>([]),[counts,setCounts]=useState({targets:0,evidence:0}),[busy,setBusy]=useState(false),[error,setError]=useState(''),[more,setMore]=useState(false),[adding,setAdding]=useState(false),[url,setUrl]=useState(''),[saving,setSaving]=useState(false);
 const [mutationError,setMutationError]=useState('');
 const request=useRef({generation:0,offset:0,loading:false,more:true}),apiRef=useRef(api);apiRef.current=api;
 const loadRef=useRef<()=>void>(()=>{});
 useEffect(()=>{
  const state={generation:request.current.generation+1,offset:0,loading:false,more:true};request.current=state;setItems([]);setError('');setMutationError('');setMore(false);
  const load=async()=>{
   if(state.loading||!state.more)return;state.loading=true;setBusy(true);setError('');
   try{const page=await apiRef.current<Page>('topicSources',{id:ref.id,executor:ref.hostId,offset:state.offset,target:target?.id});if(request.current!==state)return;
    setItems(old=>[...old,...page.items]);setCounts({targets:page.target_count,evidence:page.evidence_count});state.offset=page.next_offset??0;state.more=page.next_offset!=null;setMore(state.more);
   }catch(e){if(request.current===state)setError(String(e))}finally{if(request.current===state){state.loading=false;setBusy(false)}}
  };loadRef.current=()=>{void load()};void load();return()=>{request.current={...state,generation:state.generation+1}};
 },[topic,target?.id,revision]);
 async function mutate(op:string,args:object){setSaving(true);setMutationError('');try{await api(op,{id:ref.id,hostId:ref.hostId,...args});setAdding(false);setUrl('');setTarget(null);setRevision(n=>n+1);await refresh()}catch(e){setMutationError(String(e))}finally{setSaving(false)}}
 const tr=(en:string,cn:string)=>zh?cn:en;
 return <><header className="topic-sources-heading">{target&&<button type="button" onClick={()=>setTarget(null)} aria-label={tr('Back to sources','返回关联来源')}><ArrowLeft size={16}/></button>}<h2>{target?tr('Original feedback','原始反馈'):tr('Sources','关联来源')} {!target&&<span>{counts.targets}</span>}</h2>{canEdit&&!target&&<button type="button" onClick={()=>setAdding(v=>!v)} aria-expanded={adding}><Plus size={14}/>{tr('Add','添加')}</button>}<button className="topic-sources-close" type="button" onClick={close} aria-label={tr('Close','关闭')}><X size={16}/></button></header>
 {adding&&<form className="topic-source-form" onSubmit={e=>{e.preventDefault();void mutate('addTopicSource',{url:url.trim()})}}><label htmlFor="topic-source-url">{tr('Source link','来源链接')}</label><div><input id="topic-source-url" autoFocus required type="url" value={url} onChange={e=>setUrl(e.target.value)} placeholder="https://…" disabled={saving}/><button type="submit" disabled={saving}>{tr('Add','添加')}</button></div></form>}
 <div className="topic-sources-list" aria-busy={busy} onScroll={e=>{const el=e.currentTarget;if(el.scrollHeight-el.scrollTop-el.clientHeight<100)loadRef.current()}}>
 {items.map(source=><article className="topic-source-entry" key={source.item_id}><SourceIcon kind={source.platform}/><div className="topic-source-content"><div className="topic-source-heading">{http(source.open_url)?<a href={http(source.open_url)} target="_blank" rel="noreferrer" title={source.label}><span>{source.label}</span><ArrowUpRight size={15}/></a>:<strong title={source.label}>{source.label}</strong>}</div>
 {source.excerpt&&<SourceQuote text={source.excerpt} zh={zh}/> }
 <div className="topic-source-actions">{!target&&source.evidence_count>1&&<button type="button" onClick={()=>setTarget(source)}>{source.evidence_count} {tr('reports','条反馈')}</button>}{!http(source.open_url)&&http(source.fallback_url)&&<a href={http(source.fallback_url)} target="_blank" rel="noreferrer">{tr('Open chat','打开群聊')}<ArrowUpRight size={12}/></a>}{!http(source.open_url)&&source.excerpt&&<CopyExcerpt text={source.excerpt} zh={zh}/>}{source.manual_id&&canEdit&&<button type="button" className="topic-source-remove" aria-label={tr('Remove link','移除关联')} disabled={saving} onClick={()=>void mutate('removeTopicSource',{source:source.manual_id})}><Trash2 size={12}/></button>}</div>
 </div></article>)}
 {busy&&<div className="topic-source-loading" role="status">{tr('Loading…','加载中…')}</div>}{!busy&&!items.length&&!error&&<div className="topic-source-empty">{tr('No linked sources','暂无关联来源')}</div>}{more&&!busy&&!error&&<button className="topic-source-load" type="button" onClick={()=>loadRef.current()}>{tr('Load more','加载更多')}</button>}
 </div>{mutationError&&<div className="topic-source-error" role="alert">{mutationError}</div>}{error&&<div className="topic-source-error" role="alert"><span>{error}</span><button type="button" aria-label={tr('Retry','重试')} onClick={()=>loadRef.current()}><RefreshCw size={14}/></button></div>}{!target&&counts.targets>0&&<footer className="topic-sources-footer">{counts.targets} {tr('sources','个来源')}<span>·</span>{counts.evidence} {tr('reports','条反馈')}</footer>}</>;
}

export function TopicSources(props:Props){
 const [open,setOpen]=useState(false),s=props.summary,p=s?.primary;
 if(!p)return null;
 const title=props.zh?'关联来源':'Sources',url=http(p.open_url),others=s!.platforms.filter(kind=>kind!==p.platform).slice(0,2);
 return <Popover.Root open={open} onOpenChange={setOpen}><div className="topic-source-line">
 {url?<a className="topic-source-primary" href={url} target="_blank" rel="noreferrer" title={p.label}><SourceIcon kind={p.platform}/><span>{p.label}</span><ArrowUpRight size={12}/></a>:<button className="topic-source-primary" type="button" onClick={()=>setOpen(true)} title={p.label}><SourceIcon kind={p.platform}/><span>{p.label}</span></button>}
 <Popover.Trigger className="topic-source-more" aria-label={title} title={title}>{s!.target_count>1?<><span className="topic-source-stack">{others.map(kind=><SourceIcon key={kind} kind={kind}/>)}</span><span>+{s!.target_count-1}</span><ChevronDown size={12}/></>:<Link2 size={13}/>}</Popover.Trigger>
 </div><Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner topic-sources-positioner" side="bottom" align="end" sideOffset={8} collisionPadding={12}><Popover.Popup className="base-popup topic-sources-popup" aria-label={title}>{open&&<SourcePanel {...props} close={()=>setOpen(false)}/>}</Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>;
}
export function TopicSourcesDialog(props:Props&{close:()=>void}){return <Modal className="topic-sources-popup topic-sources-dialog" aria-label={props.zh?'关联来源':'Sources'} onClose={props.close}><SourcePanel {...props}/></Modal>}
