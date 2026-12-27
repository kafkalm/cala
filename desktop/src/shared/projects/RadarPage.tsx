import {WorkingTime} from '../WorkingTime';
import { ProjectLabel } from '../../ui/ProjectLabel';
import {Menu} from '@base-ui/react/menu';
import type {Space,WorkspaceApi} from '../../api/workspace';
import {currentLocale,uiText} from '../../i18n';
import {useEffect,useRef,useState} from 'react';
import {Button} from '@base-ui/react/button';
import {Tooltip} from '@base-ui/react/tooltip';
import {Switch} from '@base-ui/react/switch';
import {Tabs} from '@base-ui/react/tabs';
import {Ellipsis,Info,Plus,Radio,Radar as RadarIcon,ExternalLink,Pause,Play,Search,X,ArrowLeft,RotateCcw,RefreshCw,Archive,ArrowUpRight,LoaderCircle} from 'lucide-react';
import {RadarSourcesDialog,RadarSourceList,type SourceDialog} from './RadarSourcesDialog';
import {SourceIcon} from './RadarSourceIcon';
import {RadarVirtualList} from './RadarVirtualList';
import {useRadarPages,useDebounced,type Finding,type Evidence,type Radar} from './radarData';

function ago(ms:number|undefined){
 if(!ms)return '—';
 const minutes=Math.max(0,Math.floor((Date.now()-ms)/60000));
 if(!minutes)return uiText('now');
 const unit=minutes<60?'minute':minutes<1440?'hour':'day';
 return new Intl.RelativeTimeFormat(currentLocale(),{style:'narrow'}).format(-Math.floor(minutes/({minute:1,hour:60,day:1440}[unit])),unit);
}
function statusName(status:string){return ({pending:uiText('review'),working:uiText('boardWorking'),needs_you:uiText('boardNeedsYou'),done:uiText('boardDone'),archived:uiText('archived')} as Record<string,string>)[status]||status}
function RadarPolicyHelp(){
 // A tap can synthesize mouseleave immediately after click. Keep the hint open until dismissed.
 const [open,setOpen]=useState<boolean|'pinned'>(false);
 return <Tooltip.Root open={!!open} onOpenChange={(next,event)=>{
   if(open!=='pinned'||event.reason!=='trigger-hover')setOpen(next);
 }}>
   <Tooltip.Trigger type="button" className="radar-policy-help" delay={220} closeOnClick={false}
     onFocus={e=>{if(e.currentTarget.matches(':focus-visible'))setOpen(true)}}
     onClick={()=>setOpen(open==='pinned'?false:'pinned')}>
     {uiText('autoStartTopics')}<Info size={14} aria-hidden/>
   </Tooltip.Trigger>
   <Tooltip.Portal container={document.querySelector('.workspace-app')}>
     <Tooltip.Positioner className="base-positioner" side="bottom" align="end" sideOffset={4} collisionPadding={16}>
       <Tooltip.Popup className="base-popup radar-policy-hint">
         {uiText('autoStartTopicsHint')}
       </Tooltip.Popup>
     </Tooltip.Positioner>
   </Tooltip.Portal>
 </Tooltip.Root>;
}

export type OpenRadarTopic=(id:string,stillSelected:()=>boolean)=>Promise<void>;
export function RadarPage({feedbackOnly=false,api,hostId,project,openTopic,space,settingsOnly=false,openFindings,back}:{feedbackOnly?:boolean;api:WorkspaceApi;hostId:string;project:{id:string;name:string};openTopic:OpenRadarTopic;space:Space;settingsOnly?:boolean;openFindings?:()=>void;back?:()=>void}){

 const [radar,setRadar]=useState<Radar & {since?:number}>(),[error,setError]=useState(''),[pendingOp,setPendingOp]=useState<string>(),[panel,setPanel]=useState(settingsOnly?'sources':'feedback'),[dialog,setDialog]=useState<SourceDialog>(),[sourceQuery,setSourceQuery]=useState(''),[filter,setFilter]=useState('pending'),[query,setQuery]=useState(''),[revision,setRevision]=useState(0),[selected,setSelected]=useState<Finding|null>(null);
 const busy=!!pendingOp;
 const [retrySetting,setRetrySetting]=useState<{op:string;args:Record<string,unknown>}>();
 const [writeError,setWriteError]=useState('');
 const [archived,setArchived]=useState<Finding|null>(null);
 const q=useDebounced(query),ref=useRef(api);ref.current=api;
 useEffect(()=>{setSelected(null)},[q,filter]);
 const changing=pendingOp==='radarRun'||pendingOp==='radarRestart'||pendingOp==='radarPolicy';
 const lastPending=useRef(0);
 const [completed,setCompleted]=useState(0);
 useEffect(()=>{
   if(changing)return;
   let active=true,loading=false,timer:ReturnType<typeof setTimeout>;
   async function load(){
     if(loading||document.hidden)return;
     clearTimeout(timer);
     loading=true;
     let delay=15000;
     try{
       const r=await ref.current<Radar>('radar',{hostId,project:project.id});
       if(!active)return;
       if(r.running&&r.analysis_pending)delay=2000;
       if(lastPending.current&&!r.analysis_pending)setCompleted(n=>n+1);
       lastPending.current=r.analysis_pending;
       // Measure from Core's elapsed time so paired devices need no clock sync.
       const since=r.analysis_elapsed_ms==null?undefined:Date.now()-r.analysis_elapsed_ms;
       setRadar(current=>({...r,since:current?.analysis_id===r.analysis_id?current?.since:since}));
       setError('');
     }catch(e){if(active)setError(String(e))}
     finally{loading=false;if(active)timer=setTimeout(load,delay)}
   }
   void load();
   document.addEventListener('visibilitychange',load);
   return()=>{active=false;clearTimeout(timer);document.removeEventListener('visibilitychange',load)};
 },[hostId,project.id,revision,changing]);
 async function action(op:string,args:Record<string,unknown>,retry=false){
   setPendingOp(op);setWriteError('');setRetrySetting(undefined);
   const target={hostId,project:project.id};
   try{
     if(retry&&op!=='radarRestart'){
       const latest=await api<Radar>('radar',target);
       if(op==='radarRun'?latest.running===args.running:latest.auto_start===args.auto_start)return;
     }
     const result=await api<any>(op,{...target,...args});
     if(op==='radarRestart')return result;
     if(op==='radarPolicy'||op==='radarRun'){
       setRadar(current=>current&&{...current,...result});
       return result;
     }
     if(op==='radarFinding'&&args.action==='archive'&&selected&&selected.id===args.id){
       setArchived(selected);
     }
     if(op==='radarFinding'&&args.action==='restore')setArchived(row=>row?.id===args.id?null:row);
     setRevision(n=>n+1);
     return result;
   }catch(e){
     if(op==='radarRun'||op==='radarPolicy'||op==='radarRestart')setRetrySetting({op,args});
     setWriteError(String(e));
     throw e;
   }finally{setPendingOp(undefined)}
 }
 const perform=(op:string,args:Record<string,unknown>,retry=false)=>{void action(op,args,retry).catch(()=>{})};

 const feedback=<RadarBrowser refresh={()=>setRevision(n=>n+1)} revision={revision+completed} {...{api,hostId,project,filter,q,query,setQuery,setFilter,selected,setSelected,busy,openTopic,action}}/>;
 const runLabel=uiText(radar?.running?'pauseRadar':'resumeRadar');
 const toggleRun=()=>perform('radarRun',{running:!radar?.running});
 const restarting=pendingOp==='radarRestart';
 const analyzing=radar?.running&&!!radar.analysis_id;
 const waiting=radar?.running&&!analyzing&&!!radar.analysis_pending&&!!radar.analysis_errors.length;
 const restart=()=>perform('radarRestart',{analysis_id:radar?.analysis_id??''});
 const status=!radar?'—':!radar.running?uiText('paused'):restarting?uiText('radarRestarting'):
   analyzing?uiText('radarAnalyzing'):waiting?uiText('radarRetryPending'):uiText('running');
 return <section className="radar-page" data-feedback-only={feedbackOnly} aria-label={project.name+' '+uiText('radarLabel')}>
 <header className="radar-controls radar-control-row">
     <div className="radar-control-state">
       {back&&<Button className="radar-icon-button radar-back" onClick={back} aria-label={uiText('backToBoard')}><ArrowLeft size={18}/></Button>}
       {settingsOnly?<strong>{uiText('radarLabel')}</strong>:<><h1><RadarIcon size={19} aria-hidden="true"/>{uiText('radarLabel')}</h1><ProjectLabel name={project.name}/></>}
     </div>
     <div className="radar-control-actions">
       <span className="radar-running" data-running={radar?.running} data-waiting={waiting}>
         <span className="radar-phase"><i/><span role="status">{status}</span>
           {analyzing&&!restarting&&radar?.since!=null&&<WorkingTime key={radar.analysis_id} since={radar.since} clock/>}
         </span>
         {!!radar?.analysis_pending&&<span className="radar-queue">{uiText('radarAwaitingAnalysis',{count:radar.analysis_pending})}</span>}
       </span>
       {feedbackOnly?<Menu.Root>
         <Menu.Trigger className="board-icon-button" disabled={busy||!radar} aria-label={uiText('actions')}>
           {pendingOp==='radarRun'||restarting?<LoaderCircle className="radar-spin" size={17}/>:<Ellipsis size={20}/>}
         </Menu.Trigger>
         <Menu.Portal container={document.querySelector('.workspace-app')}>
           <Menu.Positioner className="base-positioner" align="end" sideOffset={6}>
             <Menu.Popup className="agent-picker-menu base-popup">
               {(analyzing||waiting)&&<Menu.Item nativeButton render={<button type="button"/>} onClick={restart}>
                 <RotateCcw size={16}/>{uiText('restartAnalysis')}
               </Menu.Item>}
               <Menu.Item nativeButton render={<button type="button"/>} onClick={toggleRun}>
                 {radar?.running?<Pause size={16}/>:<Play size={16}/>}{runLabel}
               </Menu.Item>
             </Menu.Popup>
           </Menu.Positioner>
         </Menu.Portal>
       </Menu.Root>:<>
       {(analyzing||waiting)&&<Button className="settings-button" disabled={busy} aria-busy={restarting} aria-label={uiText('restartAnalysis')} onClick={restart}>
         {restarting?<LoaderCircle size={15} className="radar-spin"/>:<RotateCcw size={15}/>}<span>{uiText('restartAnalysis')}</span>
       </Button>}
       <Button className="settings-button" disabled={busy||!radar} aria-label={runLabel} onClick={toggleRun}>
         {pendingOp==='radarRun'?<LoaderCircle size={15} className="radar-spin"/>:radar?.running?<Pause size={15}/>:<Play size={15}/>}<span>{radar?.running?uiText('pauseAction'):uiText('resume')}</span>
       </Button>
       <Button className="settings-button radar-add" aria-haspopup="dialog" onClick={()=>setDialog({page:'add'})}><Plus size={16}/>{uiText('addSource')}</Button>
       </>}
     </div>
 </header>
 {writeError&&<p className="radar-error" role="alert">{writeError}{retrySetting&&<Button disabled={busy} onClick={()=>perform(retrySetting.op,retrySetting.args,true)}>{uiText('retry')}</Button>}</p>}
 {archived&&<div className="radar-control-row radar-undo"><span title={archived.title}>{archived.title}</span><Button className="radar-labeled-button" disabled={busy} onClick={()=>perform('radarFinding',{id:archived.id,action:'restore'})}>{uiText('undoArchive')}</Button></div>}
 {error&&<div className="radar-error" role="alert">{error}<Button onClick={()=>setRevision(n=>n+1)}>{uiText('retry')}</Button></div>}
 {feedbackOnly?feedback:<Tabs.Root className="radar-workspace" value={panel} onValueChange={v=>{if(settingsOnly&&v==='feedback')openFindings?.();else setPanel(String(v))}}>
   <div className="radar-navigation">
     <Tabs.List className="radar-switch">
       <Tabs.Tab value="feedback">{uiText('feedback')}{settingsOnly&&<ArrowUpRight size={14}/>}</Tabs.Tab>
       <Tabs.Tab value="sources">{uiText('sources')} <span>{radar?.sources.length??'—'}</span></Tabs.Tab>
       <Tabs.Indicator/>
     </Tabs.List>
     <div className="radar-policy">
       <RadarPolicyHelp/>
       <Switch.Root className="topic-switch" aria-label={uiText('autoStartTopics')} aria-description={uiText('autoStartTopicsHint')}
         checked={!!radar?.auto_start} disabled={!radar} readOnly={busy} aria-busy={pendingOp==='radarPolicy'}
         onCheckedChange={auto_start=>perform('radarPolicy',{auto_start})}>
         <Switch.Thumb/>
       </Switch.Root>
     </div>
   </div>
   <Tabs.Panel value="feedback">{feedback}</Tabs.Panel>
   <Tabs.Panel value="sources"><RadarSourceList {...{radar,busy}} query={sourceQuery} search={setSourceQuery} open={setDialog} toggle={(id,enabled)=>perform('radarToggle',{id,enabled})}/></Tabs.Panel>
 </Tabs.Root>}
 {dialog&&<RadarSourcesDialog {...{api,hostId,radar,space,dialog}} project={project.id} refresh={()=>{
    if(dialog.page==='add'){setPanel('sources');setSourceQuery('')}
    setRevision(n=>n+1);
 }} close={()=>setDialog(undefined)}/>}
 </section>;
}
type BrowserProps={refresh:()=>void;revision:number;api:WorkspaceApi;hostId:string;project:{id:string;name:string};filter:string;q:string;query:string;setQuery:(s:string)=>void;setFilter:(s:string)=>void;selected:Finding|null;setSelected:(f:Finding|null)=>void;busy:boolean;openTopic:OpenRadarTopic;action:(op:string,args:Record<string,unknown>)=>Promise<any>};
function RadarBrowser({refresh,revision,api,hostId,project,filter,q,query,setQuery,setFilter,selected,setSelected,busy,openTopic,action}:BrowserProps){
 const pages=useRadarPages<Finding>(api,'radarFindings',{hostId,project:project.id,status:filter,q},'findings',revision);

 const search=useRef<HTMLInputElement>(null);
 useEffect(()=>{if(selected&&pages.ready){const updated=pages.items.find(f=>f.id===selected.id);if(updated)setSelected(updated)}},[pages.items,pages.ready]);
 return <Tabs.Root value={filter} onValueChange={v=>setFilter(String(v))} className="radar-browser">
 <div className="radar-filters">
   <Tabs.List className="radar-tabs">
     {['pending','working','needs_you','done','archived'].map(status=><Tabs.Tab value={status} key={status}>
       {statusName(status)}{pages.counts[status]>0&&<span>{pages.counts[status]}</span>}
     </Tabs.Tab>)}
   </Tabs.List>
   <div className="radar-search-row">
     <label className="radar-search"><Search size={17}/><input ref={search} type="search" value={query} onChange={e=>setQuery(e.target.value)} placeholder={uiText('searchFeedback')} aria-label={uiText('searchFeedbackLabel')}/>{query&&<Button aria-label={uiText('clearSearch')} onClick={()=>{setQuery('');search.current?.focus()}}><X size={14}/></Button>}</label>
     <Button className="radar-icon-button radar-refresh" aria-label={uiText('refreshList')} title={uiText('refreshList')} disabled={pages.busy} onClick={refresh}>
       <RefreshCw size={17} className={pages.busy?'radar-spin':undefined}/>
     </Button>
   </div>
 </div>
 <Tabs.Panel value={filter} className="radar-panes" data-detail={!!selected}><div className="radar-list-pane"><div className="radar-list-heading"><span>{uiText('issue')}</span><span>{uiText('reports')}</span><span>{uiText('latest')}</span></div><RadarVirtualList key={JSON.stringify([filter,q])} {...pages} label={uiText('issues')} render={f=><Button className="radar-issue" aria-current={selected?.id===f.id||undefined} onClick={()=>setSelected(f)}><span className="radar-issue-text"><strong>{f.title}</strong><small><span className="radar-source-icons">{f.source_kinds.map(k=><SourceIcon key={k} kind={k}/>)}</span>{f.source_count} {uiText(f.source_count===1?'sourceUnit':'sourcesUnit')}</small></span><span className="radar-count">{f.evidence_count}</span><time title={f.latest_at?new Date(f.latest_at).toLocaleString(currentLocale()):undefined}>{ago(f.latest_at)}</time></Button>}/></div>
 {selected?<RadarDetail key={selected.id} {...{api,hostId,project,busy,openTopic,action}} finding={selected} close={()=>setSelected(null)}/>:<div className="radar-detail-placeholder"><Radio size={28} strokeWidth={1}/><span>{uiText('selectAnIssue')}</span></div>}
 </Tabs.Panel></Tabs.Root>;
}
function RadarDetail({api,hostId,project,busy,openTopic,action,finding,close}:Pick<BrowserProps,'api'|'hostId'|'project'|'busy'|'openTopic'|'action'>&{finding:Finding;close:()=>void}){
 const [searching,setSearching]=useState(false),[query,setQuery]=useState('');const q=useDebounced(query);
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
 return <aside ref={detail} className="radar-detail" aria-label={finding.title}><header><div><h2>{finding.title}</h2><p>{finding.evidence_count} {uiText(finding.evidence_count===1?'reportUnit':'reportsUnit')} · {finding.source_count} {uiText(finding.source_count===1?'sourceUnit':'sourcesUnit')}</p></div><Button className="radar-icon-button" aria-label={uiText('closeDetail')} onClick={close}><X size={18}/></Button></header>
 <div className="radar-detail-status"><span data-status={finding.status}>{statusName(finding.status)}</span>{finding.start_error&&<p role="alert">{finding.start_error}</p>}</div>
 {openError&&<p className="radar-error" role="alert">{openError}</p>}
 {topicId&&<Button className="radar-topic-link" disabled={!!pending} onClick={()=>void run('open')}><span>{finding.topic_title||finding.title}</span><ArrowUpRight size={17}/></Button>}
 <div className="radar-evidence-heading"><h3>{uiText('feedback')} <span>{finding.evidence_count}</span></h3><Button className="radar-icon-button" aria-label={uiText('searchThisIssue')} onClick={()=>{setSearching(v=>!v);setQuery('')}}><Search size={17}/></Button></div>
 {searching&&<label className="radar-search radar-evidence-search"><Search size={15}/><input autoFocus type="search" aria-label={uiText('searchThisIssueFeedback')} placeholder={uiText('searchFeedback')} value={query} onChange={e=>setQuery(e.target.value)}/></label>}
 <EvidenceList key={q} {...{api,hostId}} project={project.id} finding={finding.id} q={q}/>
 <footer>{topicId?<Button className="settings-button" disabled={!!pending} onClick={()=>void run('open')}>{pending&&<LoaderCircle size={16} className="radar-spin"/>}{uiText('openTopic')}<ArrowUpRight size={16}/></Button>:<><Button className="radar-secondary" disabled={busy} onClick={()=>void run(finding.status==='archived'?'restore':'archive').catch(()=>{})}>{pending==='archive'||pending==='restore'?<LoaderCircle size={15} className="radar-spin"/>:<Archive size={15}/>}{finding.status==='archived'?uiText('restore'):uiText('archive')}</Button>{finding.status==='pending'&&<Button className="settings-primary" disabled={busy} onClick={()=>void run('start').catch(()=>{})}>{pending==='start'?<LoaderCircle size={16} className="radar-spin"/>:null}{uiText('startTopic')}<ArrowUpRight size={16}/></Button>}</>}</footer>
 </aside>;
}
function EvidenceList({api,hostId,project,finding,q}:{api:WorkspaceApi;hostId:string;project:string;finding:string;q:string;}){
 const pages=useRadarPages<Evidence>(api,'radarEvidence',{hostId,project,id:finding,q},'evidence');
 return <RadarVirtualList {...pages} estimate={156} label={uiText('originalFeedback')} render={e=><article className="radar-evidence"><header><SourceIcon kind={e.source_kind}/><strong>{e.target}</strong><time title={e.received_at?new Date(e.received_at).toLocaleString(currentLocale()):undefined}>{ago(e.received_at)}</time>{e.url&&/^https?:\/\//.test(e.url)&&<a href={e.url} target="_blank" rel="noreferrer" aria-label={uiText('openOriginal')}><ExternalLink size={15}/></a>}</header><p>{e.text}</p></article>}/>;
}
