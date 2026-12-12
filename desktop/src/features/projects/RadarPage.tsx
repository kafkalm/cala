import React,{useEffect,useRef,useState} from 'react';
import {Button} from '@base-ui/react/button';
import {ToggleGroup} from '@base-ui/react/toggle-group';
import {Toggle} from '@base-ui/react/toggle';
import {Tabs} from '@base-ui/react/tabs';
import {Plus,Radio,ExternalLink,Pause,Play,Search,X,SlidersHorizontal,ArrowLeft,RefreshCw,Archive,ArrowUpRight,Mail,Webhook,MessageCircle,LoaderCircle} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {RadarSourcesDialog} from './RadarSourcesDialog';
import {SourceIcon} from './RadarSourceIcon';
import {RadarVirtualList} from './RadarVirtualList';
import {useRadarPages,useDebounced,type Finding,type Evidence,type Radar} from './radarData';

function ago(ms:number|undefined,zh:boolean){if(!ms)return '—';const minutes=Math.max(0,Math.floor((Date.now()-ms)/60000));return minutes<1?(zh?'刚刚':'now'):minutes<60?`${minutes}m`:minutes<1440?`${Math.floor(minutes/60)}h`:`${Math.floor(minutes/1440)}d`}
function statusName(status:string,zh:boolean){return ({pending:zh?'待处理':'Review',working:zh?'工作中':'Working',needs_you:zh?'需要你':'Needs You',done:zh?'已完成':'Done',archived:zh?'已归档':'Archived'} as Record<string,string>)[status]||status}
export type OpenRadarTopic=(id:string,stillSelected:()=>boolean)=>Promise<void>;
export function RadarPage({api,hostId,project,zh,openTopic,allowedFeishuIds,settingsOnly=false,openFindings,openSettings}:{api:WorkspaceApi;hostId:string;project:{id:string;name:string};zh:boolean;openTopic:OpenRadarTopic;allowedFeishuIds?:string[]|null;settingsOnly?:boolean;openFindings?:()=>void;openSettings?:()=>void}){
 const tr=(en:string,cn:string)=>zh?cn:en;
 const [radar,setRadar]=useState<Radar>(),[error,setError]=useState(''),[busy,setBusy]=useState(false),[sources,setSources]=useState(false),[filter,setFilter]=useState('pending'),[query,setQuery]=useState(''),[revision,setRevision]=useState(0),[selected,setSelected]=useState<Finding|null>(null);
 const [retrySetting,setRetrySetting]=useState<{op:string;args:Record<string,unknown>}>();
 const [writeError,setWriteError]=useState('');
 const [archived,setArchived]=useState<Finding|null>(null);
 const q=useDebounced(query),ref=useRef(api);ref.current=api;
 useEffect(()=>{setSelected(null)},[q,filter]);
 useEffect(()=>{if(!settingsOnly)return;let active=true;async function load(){try{const r=await ref.current<Radar>('radar',{hostId,project:project.id});if(active){setRadar(r);setError('')}}catch(e){if(active)setError(String(e))}}void load();const timer=setInterval(()=>{if(!document.hidden)void load()},15000);return()=>{active=false;clearInterval(timer)}},[settingsOnly,hostId,project.id,revision]);
 async function action(op:string,args:Record<string,unknown>,retry=false){
   setBusy(true);setWriteError('');setRetrySetting(undefined);
   const target={hostId,project:project.id};
   try{
     if(retry){
       const latest=await api<Radar>('radar',target);
       setRadar(latest);
       if(op==='radarRun'?latest.running===args.running:latest.auto_start===args.auto_start)return;
     }
     const result=await api<any>(op,{...target,...args});
     if(op==='radarFinding'&&args.action==='archive'&&selected&&selected.id===args.id){
       setArchived(selected);
     }
     if(op==='radarFinding'&&args.action==='restore')setArchived(row=>row?.id===args.id?null:row);
     setRevision(n=>n+1);
     return result;
   }catch(e){
     if(op==='radarRun'||op==='radarPolicy')setRetrySetting({op,args});
     setWriteError(String(e));
     throw e;
   }finally{setBusy(false)}
 }
 const perform=(op:string,args:Record<string,unknown>,retry=false)=>{void action(op,args,retry).catch(()=>{})};

 return <section className="radar-page" aria-label={project.name+' Radar'}>
 {settingsOnly?<header className="radar-controls">
 <div className="radar-control-row"><div className="radar-control-state"><strong>Radar</strong><span className="radar-running" data-running={radar?.running} role="status"><i/>{radar?radar.running?tr('Running','运行中'):tr('Paused','已暂停'):'—'}</span></div><div className="radar-control-actions"><Button className="radar-labeled-button" disabled={busy||!radar} onClick={()=>perform('radarRun',{running:!radar?.running})}>{radar?.running?<Pause size={15}/>:<Play size={15}/>}<span>{radar?.running?tr('Pause Radar','暂停 Radar'):tr('Resume Radar','恢复 Radar')}</span></Button><Button className="radar-sources-trigger" onClick={()=>setSources(true)}><SlidersHorizontal size={16}/>{tr('Sources','来源')}<span>{radar?.sources.length??'—'}</span></Button></div></div>
 <div className="radar-control-row radar-policy"><span>{tr('New findings','新发现的问题')}</span><ToggleGroup className="radar-segment" aria-label={tr('New findings','新发现的问题')} value={[radar?.auto_start?'auto':'manual']} disabled={busy||!radar} onValueChange={v=>{if(v.length)perform('radarPolicy',{auto_start:v[0]==='auto'})}}><Toggle value="manual">{tr('Start Topics manually','手动启动 Topic')}</Toggle><Toggle value="auto">{tr('Start Topics automatically','自动启动 Topic')}</Toggle></ToggleGroup></div>
 </header>:<header className="radar-control-row"><h1>{project.name} · Radar</h1><Button className="radar-labeled-button" onClick={openSettings}><SlidersHorizontal size={16}/>{tr('Settings','设置')}</Button></header>}
 {writeError&&<p className="radar-error" role="alert">{writeError}{retrySetting&&<Button disabled={busy} onClick={()=>perform(retrySetting.op,retrySetting.args,true)}>{tr('Retry','重试')}</Button>}</p>}
 {archived&&<div className="radar-control-row radar-undo"><span title={archived.title}>{archived.title}</span><Button className="radar-labeled-button" disabled={busy} onClick={()=>perform('radarFinding',{id:archived.id,action:'restore'})}>{tr('Undo archive','撤销归档')}</Button></div>}
 {error&&<div className="radar-error" role="alert">{error}<Button onClick={()=>setRevision(n=>n+1)}>{tr('Retry','重试')}</Button></div>}
 {settingsOnly?<Button className="radar-labeled-button" onClick={openFindings}><Radio size={16}/>{tr('Open Radar','打开 Radar')}<ArrowUpRight size={16}/></Button>:<RadarBrowser refresh={()=>setRevision(n=>n+1)} {...{revision,api,hostId,project,filter,q,query,setQuery,setFilter,selected,setSelected,zh,busy,openTopic,action}}/>}
 {sources&&<RadarSourcesDialog {...{api,hostId,zh,radar,allowedFeishuIds}} project={project.id} refresh={()=>setRevision(n=>n+1)} close={()=>setSources(false)}/>}
 </section>;
}
type BrowserProps={refresh:()=>void;revision:number;api:WorkspaceApi;hostId:string;project:{id:string;name:string};filter:string;q:string;query:string;setQuery:(s:string)=>void;setFilter:(s:string)=>void;selected:Finding|null;setSelected:(f:Finding|null)=>void;zh:boolean;busy:boolean;openTopic:OpenRadarTopic;action:(op:string,args:Record<string,unknown>)=>Promise<any>};
function RadarBrowser({refresh,revision,api,hostId,project,filter,q,query,setQuery,setFilter,selected,setSelected,zh,busy,openTopic,action}:BrowserProps){
 const pages=useRadarPages<Finding>(api,'radarFindings',{hostId,project:project.id,status:filter,q},'findings',revision);
 const tr=(en:string,cn:string)=>zh?cn:en;
 const search=useRef<HTMLInputElement>(null);
 useEffect(()=>{if(selected&&pages.ready){const updated=pages.items.find(f=>f.id===selected.id);if(updated)setSelected(updated)}},[pages.items,pages.ready]);
 return <Tabs.Root value={filter} onValueChange={v=>setFilter(String(v))} className="radar-browser"><div className="radar-filters"><div className="radar-search-row"><label className="radar-search"><Search size={17}/><input ref={search} type="search" value={query} onChange={e=>setQuery(e.target.value)} placeholder={tr('Search feedback…','搜索反馈…')} aria-label={tr('Search feedback','搜索反馈')}/>{query&&<Button aria-label={tr('Clear search','清空搜索')} onClick={()=>{setQuery('');search.current?.focus()}}><X size={14}/></Button>}</label><Button className="radar-labeled-button" disabled={pages.busy} onClick={refresh}><RefreshCw size={15} className={pages.busy?'radar-spin':undefined}/>{tr('Refresh list','刷新列表')}</Button></div><Tabs.List className="radar-tabs">{['pending','working','needs_you','done','archived'].map(status=><Tabs.Tab value={status} key={status}>{statusName(status,zh)}{pages.counts[status]!=null&&<span>{pages.counts[status]}</span>}</Tabs.Tab>)}</Tabs.List></div>
 <Tabs.Panel value={filter} className="radar-panes" data-detail={!!selected}><div className="radar-list-pane"><div className="radar-list-heading"><span>{tr('Issue','问题')}</span><span>{tr('Reports','反馈')}</span><span>{tr('Latest','最近')}</span></div><RadarVirtualList key={JSON.stringify([filter,q])} {...pages} label={tr('Issues','问题列表')} zh={zh} render={f=><Button className="radar-issue" aria-current={selected?.id===f.id||undefined} onClick={()=>setSelected(f)}><span className="radar-issue-text"><strong>{f.title}</strong><small><span className="radar-source-icons">{f.source_kinds.map(k=><SourceIcon key={k} kind={k}/>)}</span>{f.source_count} {tr('sources','个来源')}</small></span><span className="radar-count">{f.evidence_count}</span><time title={f.latest_at?new Date(f.latest_at).toLocaleString():undefined}>{ago(f.latest_at,zh)}</time></Button>}/></div>
 {selected?<RadarDetail key={selected.id} {...{api,hostId,project,zh,busy,openTopic,action}} finding={selected} close={()=>setSelected(null)}/>:<div className="radar-detail-placeholder"><Radio size={28} strokeWidth={1}/><span>{tr('Select an issue','选择一个问题')}</span></div>}
 </Tabs.Panel></Tabs.Root>;
}
function RadarDetail({api,hostId,project,zh,busy,openTopic,action,finding,close}:Pick<BrowserProps,'api'|'hostId'|'project'|'zh'|'busy'|'openTopic'|'action'>&{finding:Finding;close:()=>void}){
 const [searching,setSearching]=useState(false),[query,setQuery]=useState('');const q=useDebounced(query),tr=(en:string,cn:string)=>zh?cn:en;
 const detail=useRef<HTMLElement>(null);
 const [pending,setPending]=useState<'archive'|'restore'|'start'|'open'>();
 const [started,setStarted]=useState<string>();
 const [openError,setOpenError]=useState('');
 const topicId=finding.topic_id||started;
 async function run(operation:'archive'|'restore'|'start'|'open'){
   setPending(operation);
   setOpenError('');
   try{
     let id=topicId;
     if(operation!=='open'){
       const result=await action('radarFinding',{id:finding.id,action:operation});
       if(!detail.current)return;
       if(operation!=='start'){close();return}
       id=result.topic_id;
       setStarted(id);
     }
     if(id)await openTopic(id,()=>Boolean(detail.current)).catch(e=>setOpenError(String(e)));
   }finally{setPending(undefined)}
 }
 return <aside ref={detail} className="radar-detail" aria-label={finding.title}><header><div><h2>{finding.title}</h2><p>{finding.evidence_count} {tr('reports','条反馈')} · {finding.source_count} {tr('sources','个来源')}</p></div><Button className="radar-icon-button" aria-label={tr('Close detail','关闭详情')} onClick={close}><X size={18}/></Button></header>
 <div className="radar-detail-status"><span data-status={finding.status}>{statusName(finding.status,zh)}</span>{finding.start_error&&<p role="alert">{finding.start_error}</p>}</div>
 {openError&&<p className="radar-error" role="alert">{openError}</p>}
 {topicId&&<Button className="radar-topic-link" disabled={!!pending} onClick={()=>void run('open')}><span>{finding.topic_title||finding.title}</span><ArrowUpRight size={17}/></Button>}
 <div className="radar-evidence-heading"><h3>{tr('Feedback','反馈')} <span>{finding.evidence_count}</span></h3><Button className="radar-icon-button" aria-label={tr('Search this issue','搜索此问题的反馈')} onClick={()=>{setSearching(v=>!v);setQuery('')}}><Search size={17}/></Button></div>
 {searching&&<label className="radar-search radar-evidence-search"><Search size={15}/><input autoFocus type="search" aria-label={tr('Search this issue feedback','搜索当前问题反馈')} placeholder={tr('Search feedback…','搜索反馈…')} value={query} onChange={e=>setQuery(e.target.value)}/></label>}
 <EvidenceList key={q} {...{api,hostId,zh}} project={project.id} finding={finding.id} q={q}/>
 <footer>{topicId?<Button className="settings-primary" disabled={!!pending} onClick={()=>void run('open')}>{pending&&<LoaderCircle size={16} className="radar-spin"/>}{tr('Open Topic','打开 Topic')}<ArrowUpRight size={16}/></Button>:<><Button className="radar-secondary" disabled={busy} onClick={()=>void run(finding.status==='archived'?'restore':'archive').catch(()=>{})}>{pending==='archive'||pending==='restore'?<LoaderCircle size={15} className="radar-spin"/>:<Archive size={15}/>}{finding.status==='archived'?tr('Restore','恢复'):tr('Archive','归档')}</Button>{finding.status==='pending'&&<Button className="settings-primary" disabled={busy} onClick={()=>void run('start').catch(()=>{})}>{pending==='start'?<LoaderCircle size={16} className="radar-spin"/>:null}{tr('Start Topic','启动 Topic')}<ArrowUpRight size={16}/></Button>}</>}</footer>
 </aside>;
}
function EvidenceList({api,hostId,project,finding,q,zh}:{api:WorkspaceApi;hostId:string;project:string;finding:string;q:string;zh:boolean}){
 const pages=useRadarPages<Evidence>(api,'radarEvidence',{hostId,project,id:finding,q},'evidence');
 return <RadarVirtualList {...pages} estimate={156} zh={zh} label={zh?'原始反馈':'Original feedback'} render={e=><article className="radar-evidence"><header><SourceIcon kind={e.source_kind}/><strong>{e.target}</strong><time title={e.received_at?new Date(e.received_at).toLocaleString():undefined}>{ago(e.received_at,zh)}</time>{e.url&&/^https?:\/\//.test(e.url)&&<a href={e.url} target="_blank" rel="noreferrer" aria-label={zh?'查看原文':'Open original'}><ExternalLink size={15}/></a>}</header><p>{e.text}</p></article>}/>;
}
