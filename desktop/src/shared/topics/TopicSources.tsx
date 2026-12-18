import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {ArrowLeft,ArrowUpRight,ChevronDown,Copy,Link2,Plus,RefreshCw,Trash2,X} from 'lucide-react';
import {SourceIcon} from '../projects/RadarSourceIcon';
import {Modal} from '../../ui/Modal';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {canEditTopicSources} from '../../api/host';


export type TopicSource={id:string;item_id:string;platform:string;label:string;open_url?:string|null;fallback_url?:string|null;excerpt?:string|null;evidence_count:number;manual_id?:string|null};
export type SourceSummary={primary:TopicSource|null;target_count:number;evidence_count:number;platforms:string[]};
type Props={topic:string;summary?:SourceSummary;api:WorkspaceApi;refresh:()=>Promise<void>};
type Page={items:TopicSource[];next_offset:number|null;target_count:number;evidence_count:number};
const http=(url?:string|null)=>url&&/^https?:\/\//.test(url)?url:undefined;

function CopyExcerpt({text}:{text:string;}){
 const [feedback,setFeedback]=useState('');
 return <button type="button" aria-label={uiText('copyOriginalText')} onClick={async()=>{
   try{await navigator.clipboard.writeText(text);setFeedback(uiText('copied'))}
   catch{setFeedback(uiText('copyFailedRetry'))}
 }}><Copy size={12}/><span role="status">{feedback}</span></button>;
}
function SourceQuote({text}:{text:string;}){
 const quote=useRef<HTMLQuoteElement>(null),[expanded,setExpanded]=useState(false),[overflow,setOverflow]=useState(false);
 useLayoutEffect(()=>{const el=quote.current;if(!el)return;
  const measure=()=>{if(!expanded)setOverflow(el.scrollHeight>el.clientHeight+1)};
  measure();const observer=new ResizeObserver(measure);observer.observe(el);return()=>observer.disconnect();
 },[text,expanded]);
 return <><blockquote ref={quote} data-expanded={expanded}>{text}</blockquote>{(overflow||expanded)&&<button className="topic-source-text-action" type="button" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}>{expanded?uiText('collapse'):uiText('readMore')}</button>}</>;
}

export function SourcePanel({topic,api,refresh,close}:Props&{close?:()=>void}){
 const ref=workspaceRef(topic),canEdit=close&&canEditTopicSources(ref.hostId);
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

 return <>{(close||target)&&<header className="topic-sources-heading">{target&&<button type="button" onClick={()=>setTarget(null)} aria-label={uiText('backToSources')}><ArrowLeft size={16}/></button>}<h2>{target?uiText('originalFeedback'):uiText('linkedSources')} {!target&&<span>{counts.targets}</span>}</h2>{canEdit&&!target&&<button type="button" onClick={()=>setAdding(v=>!v)} aria-expanded={adding}><Plus size={14}/>{uiText('add')}</button>}{close&&<button className="topic-sources-close" type="button" onClick={close} aria-label={uiText('dismissProject')}><X size={16}/></button>}</header>}
 {adding&&<form className="topic-source-form" onSubmit={e=>{e.preventDefault();void mutate('addTopicSource',{url:url.trim()})}}><label htmlFor="topic-source-url">{uiText('sourceLink')}</label><div><input id="topic-source-url" autoFocus required type="url" value={url} onChange={e=>setUrl(e.target.value)} placeholder="https://…" disabled={saving}/><button type="submit" disabled={saving}>{uiText('add')}</button></div></form>}
 <div className="topic-sources-list" aria-busy={busy} onScroll={e=>{const el=e.currentTarget;if(el.scrollHeight-el.scrollTop-el.clientHeight<100)loadRef.current()}}>
 {items.map(source=><article className="topic-source-entry" key={source.item_id}><SourceIcon kind={source.platform}/><div className="topic-source-content"><div className="topic-source-heading">{http(source.open_url)?<a href={http(source.open_url)} target="_blank" rel="noreferrer" title={source.label}><span>{source.label}</span><ArrowUpRight size={15}/></a>:<strong title={source.label}>{source.label}</strong>}</div>
 {source.excerpt&&<SourceQuote text={source.excerpt}/> }
 <div className="topic-source-actions">{!target&&source.evidence_count>1&&<button type="button" onClick={()=>setTarget(source)}>{source.evidence_count} {uiText('reportsUnit')}</button>}{!http(source.open_url)&&http(source.fallback_url)&&<a href={http(source.fallback_url)} target="_blank" rel="noreferrer">{uiText('openChat')}<ArrowUpRight size={12}/></a>}{!http(source.open_url)&&source.excerpt&&<CopyExcerpt text={source.excerpt}/>}{source.manual_id&&canEdit&&<button type="button" className="topic-source-remove" aria-label={uiText('removeLink')} disabled={saving} onClick={()=>void mutate('removeTopicSource',{source:source.manual_id})}><Trash2 size={12}/></button>}</div>
 </div></article>)}
 {busy&&<div className="topic-source-loading" role="status">{uiText('loading')}</div>}{!busy&&!items.length&&!error&&<div className="topic-source-empty">{uiText('noLinkedSources')}</div>}{more&&!busy&&!error&&<button className="topic-source-load" type="button" onClick={()=>loadRef.current()}>{uiText('loadMore')}</button>}
 </div>{mutationError&&<div className="topic-source-error" role="alert">{mutationError}</div>}{error&&<div className="topic-source-error" role="alert"><span>{error}</span><button type="button" aria-label={uiText('retry')} onClick={()=>loadRef.current()}><RefreshCw size={14}/></button></div>}{!target&&counts.targets>0&&<footer className="topic-sources-footer">{counts.targets} {uiText('sourcesUnit')}<span>·</span>{counts.evidence} {uiText('reportsUnit')}</footer>}</>;
}

export function TopicSources(props:Props){
 const [open,setOpen]=useState(false),s=props.summary,p=s?.primary;
 if(!p)return null;
 const title=uiText('linkedSources'),url=http(p.open_url),others=s!.platforms.filter(kind=>kind!==p.platform).slice(0,2);
 return <Popover.Root open={open} onOpenChange={setOpen}><div className="topic-source-line">
 {url?<a className="topic-source-primary" href={url} target="_blank" rel="noreferrer" title={p.label}><SourceIcon kind={p.platform}/><span>{p.label}</span><ArrowUpRight size={12}/></a>:<button className="topic-source-primary" type="button" onClick={()=>setOpen(true)} title={p.label}><SourceIcon kind={p.platform}/><span>{p.label}</span></button>}
 <Popover.Trigger className="topic-source-more" aria-label={title} title={title}>{s!.target_count>1?<><span className="topic-source-stack">{others.map(kind=><SourceIcon key={kind} kind={kind}/>)}</span><span>+{s!.target_count-1}</span><ChevronDown size={12}/></>:<Link2 size={13}/>}</Popover.Trigger>
 </div><Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner topic-sources-positioner" side="bottom" align="end" sideOffset={8} collisionPadding={12}><Popover.Popup className="base-popup topic-sources-popup" aria-label={title}>{open&&<SourcePanel {...props} close={()=>setOpen(false)}/>}</Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>;
}
export function TopicSourcesDialog(props:Props&{close:()=>void}){return <Modal className="topic-sources-popup topic-sources-dialog" aria-label={uiText('linkedSources')} onClose={props.close}><SourcePanel {...props}/></Modal>}
