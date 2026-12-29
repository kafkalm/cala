import { readStatus } from '../../api/readStatus';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {InstallInfo,InstallProgress,type AgentLaunch,type AgentInstallation as Installation,AgentUpdate,AgentInstall,installDescription} from '../../ui/InstallInfo';
import React,{useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react';
import {useDevicePicker} from './DevicePicker';
import {Dialog} from '@base-ui/react/dialog';
import {Switch} from '@base-ui/react/switch';
import {CheckCircle2,CircleMinus,Eye,EyeOff,ChevronUp,ChevronDown,ChevronRight,Ellipsis,ExternalLink,LoaderCircle,Pencil,Plus,RefreshCw,Search,Trash2} from 'lucide-react';
import {AgentModelControl} from './AgentModelControl';
import {AgentIcon,agentNames,type AgentSelection} from '../topics/AgentPicker';
import {AccountQuota,NativeQuota,PlanBadge,useProviderUsage} from './ProviderUsage';
import {ProviderDialog,ProvidersPage,type ModelProvider} from './ProvidersPage';

type Selection={provider_id:string;model?:string;reasoning_effort?:string;service_tier?:string};
const names:Record<string,string>={...agentNames,claude:'Claude Code',dsh:'DSH'};
export function AgentModelsSettings({api,subscriptionsHost}:{api:WorkspaceApi;subscriptionsHost?:string}){
 const [hostId,setHostId]=useState(subscriptionsHost??''),[pending,setPending]=useState<string|null>(null);
 const dirty=useRef(new Set<string>());
 const markDirty=useCallback((id:string,value:boolean)=>{if(value)dirty.current.add(id);else dirty.current.delete(id)},[]);
 const {online,peerError,picker}=useDevicePicker(api,hostId,switchHost);
 useEffect(()=>{
   if(subscriptionsHost!==undefined&&subscriptionsHost!==hostId)switchHost(subscriptionsHost);
 },[subscriptionsHost]);
 function switchHost(id:string){if(dirty.current.size){setPending(id);return}setHostId(id)}
 return <div className="settings-page-content agent-models-page"><header className="settings-page-heading"><h1>{uiText('agentsLabel')}</h1>{picker}</header>
 {peerError&&<p className="settings-error" role="alert">{peerError}</p>}
 {online?<DeviceModels key={hostId} showSources={subscriptionsHost===hostId} {...{api,hostId,markDirty}}/>:<div className="settings-empty" role="status">{uiText('deviceOffline')}</div>}
 <Dialog.Root open={pending!==null} onOpenChange={open=>{if(!open)setPending(null)}}><Dialog.Portal container={document.querySelector('.workspace-app')}><Dialog.Backdrop className="am-backdrop"/><Dialog.Popup className="am-confirm"><Dialog.Title>{uiText('discardUnsavedChanges')}</Dialog.Title><div className="settings-row-actions"><Dialog.Close className="settings-button">{uiText('keepEditing')}</Dialog.Close><button type="button" className="settings-button settings-primary" onClick={()=>{dirty.current.clear();setHostId(pending!);setPending(null)}}>{uiText('discardSwitch')}</button></div></Dialog.Popup></Dialog.Portal></Dialog.Root>
 </div>;
}
function DeviceModels({api,hostId,markDirty,showSources}:{showSources:boolean;api:WorkspaceApi;hostId:string;markDirty:(id:string,value:boolean)=>void}){
 const {agents,setAgents,install,pollError}=useAgentOperations(api,hostId);
 const [providers,setProviders]=useState<ModelProvider[]>([]),[defaults,setDefaults]=useState<Record<string,Selection|null>>({}),[loading,setLoading]=useState(true),[error,setError]=useState(''),[revision,setRevision]=useState(0);
 const usage=useProviderUsage(api,hostId,'api');
 const markApiDirty=useCallback((value:boolean)=>markDirty('api-source',value),[markDirty]);
 const refresh=useCallback(()=>setRevision(v=>v+1),[]);
 const [versionRevision,setVersionRevision]=useState(0);
 const [catalogRevision,reloadCatalog]=React.useReducer(n=>n+1,0);
 const [catalogError,setCatalogError]=useState('');
 useEffect(()=>{
   let active=true;
   setCatalogError('');
   api<{providers:ModelProvider[]}>('providers',{hostId}).then(result=>{
     if(active)setProviders(result.providers);
   }).catch(e=>{if(active)setCatalogError(workspaceError(e))});
   return ()=>{active=false};
 },[api,hostId,catalogRevision,revision]);
 useEffect(()=>{
   let active=true;
   setLoading(true);setError('');
   async function read(){
     const result=await api<{agents:Installation[];defaults?:Record<string,Selection|null>}>('agentInstallations',{hostId,refresh:revision>0});
     // Older paired executors return defaults one agent at a time.
     const values=result.defaults??Object.fromEntries(await Promise.all(result.agents.filter(a=>a.installed).map(async({id:agent})=>{
       const r=await api<{selection:Selection|null}>('agentDefault',{hostId,agent});
       return [agent,r.selection] as const;
     })));
     if(active){setDefaults(values);setAgents(result.agents);setVersionRevision(revision)}
   }
   void read().catch(e=>{if(active)setError(workspaceError(e))}).finally(()=>{if(active)setLoading(false)});
   return ()=>{active=false};
 },[api,hostId,revision]);
 const componentGroup=(a:Installation)=>hasComponentGroup(a)?<AgentComponentGroup api={api} hostId={hostId} agent={a} revision={versionRevision} agentName={a.name||names[a.id]||a.id} button="settings-button" onAction={(id,update)=>void install(a.id,update,id)}>
   <span title={uiText('versionsInstallation')}>{a.installed&&a.version?<><span className="sr-only">{uiText('versionsInstallation')} · </span>{a.version}</>:uiText('versionsInstallation')}</span>
 </AgentComponentGroup>:null;
 const opened=useRef(false);
 useLayoutEffect(()=>{
   if(!showSources){opened.current=false;return}
   if(opened.current||loading)return;
   opened.current=true;
   const sources=document.getElementById('model-sources');
   sources?.focus({preventScroll:true});
   sources?.scrollIntoView({block:'start'});
 },[showSources,loading]);
 const [accounts,setAccounts]=useState<Record<string,Record<string,string>>>({});
 const syncAccounts=useCallback((agent:string,rows:Account[])=>{
   setAccounts(last=>({...last,[agent]:Object.fromEntries(rows.map(a=>[a.id,a.is_default?uiText('defaultAccount'):a.name]))}));
 },[]);
 const plans=providers.filter(p=>p.native_agent&&p.source&&(!p.terminal_login||agents.some(a=>a.id===p.native_agent&&a.installed)));
 const order=(plan:ModelProvider)=>agents.findIndex(a=>a.id===plan.native_agent);
 plans.sort((a,b)=>order(a)-order(b));
 return <><section className="am-installed"><header className="am-section-title"><h2>{uiText('installed')}</h2><button type="button" className="am-detect" disabled={loading} aria-busy={loading} onClick={refresh}><RefreshCw size={14} className={loading?'spin':undefined}/>{uiText('detectAgain')}</button></header>
 <div className="am-panel">
 {loading&&!agents.length?<p role="status" className="am-state">{uiText('detecting')}</p>:<>

 {!agents.some(a=>a.installed)&&!loading&&!error&&<p className="am-state">{uiText('noInstalledAgentsDetected')}</p>}
 {agents.filter(a=>a.installed).map(a=><AgentRow refresh={refresh} key={a.id} installation={a} components={componentGroup(a)} revision={versionRevision} update={()=>void install(a.id,true)} selection={defaults[a.id]} accounts={accounts[a.id]??{}} {...{api,hostId,providers,markDirty}} onSaved={(s,launch)=>{
   setDefaults(d=>({...d,[a.id]:s}));
   if(launch)setAgents(rows=>rows.map(row=>row.id===a.id?{...row,launch}:row));
 }}/>)}
 </>}{(error||pollError)&&<p className="settings-error" role="alert">{error||pollError}</p>}
 </div>
 <AvailableAgents {...{api,hostId,markDirty,agents,refresh,componentGroup,install}}/>
 </section>
 <section id="model-sources" data-subscriptions={showSources||undefined} tabIndex={-1}>
 <header className="am-section-title"><h2>{uiText('subscription')}</h2></header>
 {catalogError&&<p role="alert" className="settings-error">{catalogError}</p>}
 <div className="am-panel">{plans.map(provider=><SubscriptionAccounts key={provider.id} {...{api,hostId,markDirty,provider}} startExpanded={showSources} onAccounts={syncAccounts} onChange={reloadCatalog} detection={revision}/>)}
 {agents.filter(a=>a.installed&&!providers.some(p=>p.native_agent===a.id)).map(agent=>
   <NativeAccount key={agent.id} {...{api,hostId,agent,providers}}/>)}
 </div>
 <ProvidersPage {...{api,hostId,usage,providers}} onChanged={reloadCatalog} onDirty={markApiDirty}/>
 </section></>;
}
export function NativeAccount({api,hostId,agent,providers,enabled=true,startExpanded=false}:{
 api:WorkspaceApi;hostId:string;agent:Installation;providers:ModelProvider[];enabled?:boolean;startExpanded?:boolean;
}){
 const provider=providers.find(p=>p.builtin&&p.agents.includes(agent.id)&&p.actions.includes('login'))?.id;
 const [expanded,setExpanded]=useState(startExpanded);
 const hasQuota=!!agent.native_quota;
 const usage=useProviderUsage(api,hostId,provider??'',enabled&&!!provider&&hasQuota&&expanded);
 const [opening,setOpening]=useState(false),[feedback,setFeedback]=useState(''),[error,setError]=useState('');
 const quota=usage.rows.find(row=>row.id===provider)?.quota;
 const refreshOnReturn=useRef(false);
 useEffect(()=>{
  const refresh=()=>{if(refreshOnReturn.current){refreshOnReturn.current=false;usage.reload()}};
  window.addEventListener('focus',refresh);
  return ()=>window.removeEventListener('focus',refresh);
 },[usage.reload]);
 async function configure(){
  setOpening(true);setError('');setFeedback('');
  try{
   const result=await api<{interactive_command?:string}>('loginProvider',{hostId,id:provider});
   refreshOnReturn.current=hasQuota&&expanded;
   const command=result.interactive_command;
   setFeedback(command?uiText('inTheTerminalEnter')+command:uiText('terminalOpened'));
  }catch(e){setError(workspaceError(e))}finally{setOpening(false)}
 }
 if(!provider)return null;
 const title=<><AgentIcon agent={agent.id} size={22}/><strong>{names[agent.id]||agent.id}</strong></>;
 const showQuota=expanded&&hasQuota&&quota?.status!=='unsupported';
 return <div className="am-subscription am-native">
  <header className="am-source-header">
   {hasQuota&&!startExpanded?<button type="button" className="am-source-title" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}>
     {title}{expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>}
   </button>:<span className="am-source-title">{title}</span>}
   {feedback&&<span className="am-muted" role="status">{feedback}</span>}
   {showQuota&&<button className="am-icon am-refresh" disabled={usage.loading} aria-busy={usage.loading} aria-label={uiText('refreshQuota')} onClick={usage.reload}><RefreshCw size={15} className={usage.loading?'progress-spin':''}/></button>}
   <button type="button" className="settings-button" disabled={opening} onClick={configure}>
    {opening?<LoaderCircle className="progress-spin" size={15}/>:<ExternalLink size={15}/>}{uiText('setUpAccount')}
   </button>
  </header>
  {error&&<div className="settings-error" role="alert">{error}</div>}
  {showQuota&&(quota?.windows.length?<>
    <div className="am-native-account"><strong>{uiText('defaultAccount')}</strong>{quota.email&&<span title={quota.email} className="am-email">{quota.email}</span>}</div>
    <NativeQuota quota={quota} loading={usage.loading}/>
  </>:<div className="am-native-account"><AccountQuota loading={usage.loading} failed={!!usage.error||quota?.status==='unavailable'}/></div>)}
 </div>;
}

type Variable={id:number;key:string;value:string|null;visible?:boolean};
const variables=(launch?:AgentLaunch):Variable[]=>launch?.environment.map((key,id)=>({key,id,value:null}))??[];
function useLaunchFields(launch?:AgentLaunch){
 const [args,setArgs]=useState(launch?.arguments??''),[env,setEnv]=useState(()=>variables(launch));
 const nextId=useRef(env.length);
 function reset(saved?:AgentLaunch){
   setArgs(saved?.arguments??'');setEnv(variables(saved));nextId.current=saved?.environment.length??0;
 }
 const changed=args!==(launch?.arguments??'')||env.length!==(launch?.environment.length??0)||
   env.some(({key,value},i)=>value!==null||key!==launch?.environment[i]);
 const invalid=env.some(({key},i)=>!/^[a-z_][a-z_0-9]*$/i.test(key)||env.findIndex(v=>v.key===key)!==i);
 function payload(){return {arguments:args,environment:Object.fromEntries(env.map(v=>[v.key,v.value]))}}
 return {args,setArgs,env,setEnv,nextId,reset,changed,invalid,payload};
}
function LaunchFields({fields,busy,clear}:{fields:ReturnType<typeof useLaunchFields>;busy:boolean;clear:()=>void}){
 const {args,setArgs,env,setEnv,nextId}=fields;
 function updateVariable(id:number,patch:Partial<Variable>){
   setEnv(list=>list.map(row=>row.id===id?{...row,...patch}:row));clear();
 }
 return <>
     <label className="settings-field am-launch-line"><span>{uiText('launchArguments')}</span>
       <input name="arguments" disabled={busy} autoComplete="off" autoCapitalize="none" spellCheck={false} value={args} onChange={e=>{setArgs(e.target.value);clear()}}/>
     </label>
     <div className="settings-field am-launch-line" role="group" aria-label={uiText('environmentVariables')}>
       <span>{uiText('environmentVariables')}</span>
       <div className="am-variables">
         {env.map(({id,key,value,visible},index)=><div key={id} className="am-variable">
           <input aria-label={uiText('variableName')+' '+(index+1)} placeholder={uiText('variableName')} disabled={busy} readOnly={value===null}
             spellCheck={false} autoComplete="off" autoCapitalize="none" value={key} onChange={e=>updateVariable(id,{key:e.target.value})}/>
           <div className="am-variable-value">
             <input aria-label={uiText('variableValue')+' '+(key||index+1)} placeholder={value===null?'••••••••':uiText('variableValue')}
               type={visible?'text':'password'} disabled={busy} autoComplete="new-password" autoCapitalize="none" spellCheck={false}
               value={value??''} onChange={e=>updateVariable(id,{value:e.target.value})}/>
             {value!==null&&<button type="button" aria-label={uiText(visible?'concealVariable':'revealVariable')} onClick={()=>updateVariable(id,{visible:!visible})}>{visible?<EyeOff size={16}/>:<Eye size={16}/>}</button>}
           </div>
           <button type="button" disabled={busy} aria-label={uiText('remove')+' '+(key||index+1)} onClick={e=>{
             const parent=e.currentTarget.closest('.am-variables')!;
             setEnv(env.filter(v=>v.id!==id));clear();
             requestAnimationFrame(()=>parent.querySelector<HTMLButtonElement>('.am-add-variable')?.focus());
           }}><CircleMinus size={16}/></button>
         </div>)}
         <button type="button" className="am-add-variable" disabled={busy} onClick={e=>{
           const parent=e.currentTarget.parentElement!;
           setEnv([...env,{id:nextId.current++,key:'',value:''}]);clear();
           requestAnimationFrame(()=>parent.querySelector<HTMLInputElement>('.am-variable:last-of-type>input')?.focus());
         }}><Plus size={15}/>{uiText('addVariable')}</button>
       </div>
     </div>
 </>;
}

function AgentRow({refresh,installation:a,components,revision,update,selection,api,hostId,providers,markDirty,onSaved,accounts}:{refresh:()=>void;installation:Installation;components:React.ReactNode;revision:number;update:()=>void;selection?:Selection|null;api:WorkspaceApi;hostId:string;providers:ModelProvider[];markDirty:(id:string,value:boolean)=>void;onSaved:(s:Selection|null,launch?:AgentLaunch)=>void;accounts:Record<string,string>}){
 const native=providers.find(p=>p.native_agent===a.id)?.id||'native-'+a.id;
 const effective=selection?{...selection,provider_id:selection.provider_id==='native-'+a.id?native:selection.provider_id}:null;
 const saved:AgentSelection={agent:a.id,...(effective||{provider_id:native}),permission_mode:a.launch?.permission_mode};
 const [edited,setDraft]=useState<AgentSelection>(),[expanded,setExpanded]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('');
 const [failed,setFailed]=useState<{value:AgentSelection;message:string}>();
 const draft=edited??saved;
 const fields=useLaunchFields(a.launch);
 const dirty=!!a.launch&&fields.changed;
 function reset(){
   fields.reset(a.launch);setError('');
 }
 useEffect(()=>{markDirty(a.id,dirty);return()=>markDirty(a.id,false)},[dirty,a.id,markDirty]);
 useEffect(()=>{if(!dirty&&!edited)reset()},[JSON.stringify(selection),JSON.stringify(a.launch),a.id,native]);
 async function change(value:AgentSelection){
   if(busy)return;
   setDraft(value);setFailed(undefined);setNotice('');setBusy(true);
   const {agent,permission_mode,...model}=value;
   try{
     if(a.launch&&permission_mode!==saved.permission_mode){
       const launch=await api<AgentLaunch>('saveAgentLaunch',{hostId,agent,permission_mode,arguments:a.launch.arguments,
         environment:Object.fromEntries(a.launch.environment.map(key=>[key,null]))});
       onSaved(selection??null,launch);
     }else{
       const own=model.provider_id?.startsWith('native-')&&!model.model&&!model.service_tier;
       const result=await api<{selection:Selection|null}>(own?'resetAgentDefault':'saveAgentDefault',{hostId,agent,...model});
       onSaved(result.selection);
     }
   }catch(e){setFailed({value,message:workspaceError(e)})}
   finally{setDraft(undefined);setBusy(false)}
 }
 async function save(e:React.FormEvent){
   e.preventDefault();
   if(!dirty||busy||!a.launch)return;
   if(fields.invalid){
     setError(uiText('invalidEnvironment'));return;
   }
   setBusy(true);setError('');setNotice('');
   try{
     const launch=await api<AgentLaunch>('saveAgentLaunch',{hostId,agent:a.id,permission_mode:a.launch.permission_mode,...fields.payload()});
     fields.reset(launch);
     onSaved(selection??null,launch);
     setNotice(uiText('saved'));setExpanded(false);
   }catch(e){
     const message=workspaceError(e);
     setError(/Launch arguments conflict/.test(message)?uiText('managedArguments'):/Invalid launch arguments/.test(message)?uiText('invalidArguments'):message);
   }finally{setBusy(false)}
 }
 return <form className="am-agent" data-expanded={expanded} aria-label={a.name||names[a.id]||a.id} onSubmit={save}>
 <div className="am-row">
 <div className="am-brand"><AgentIcon agent={a.id} size={26}/><div><strong>{a.name||names[a.id]||a.id}</strong>
 <div className="am-version">{a.custom?<span title={a.path}>{a.version||a.path}</span>:components||<AgentUpdate api={api} hostId={hostId} revision={revision} agent={a} className="am-inline-update" onUpdate={update}/>}</div></div></div>
 <AgentModelControl {...{api,hostId,providers,native,accounts,revision}} permissionModes={a.launch?.permission_modes} value={draft} onChange={change} disabled={busy}/>
 <button type="button" className="am-icon am-more" aria-expanded={expanded} aria-label={(a.name||names[a.id]||a.id)+' · '+uiText('advanced')} onClick={()=>setExpanded(v=>!v)}>{busy&&edited?<LoaderCircle className="spin" size={16}/>:<Ellipsis size={19}/>}</button>
 </div>
 {failed&&<p className="settings-error" role="alert">{failed.message} <button type="button" disabled={busy} onClick={()=>void change(failed.value)}>{uiText('retry')}</button></p>}
 {a.operation?.error&&<p className="settings-error" role="alert">{a.operation.error}</p>}
 {(expanded||dirty)&&<div className="am-agent-details">
   {expanded&&a.launch&&<LaunchFields fields={fields} busy={busy} clear={()=>{setError('');setNotice('')}}/>}
   {(dirty||a.custom)&&<footer>{a.custom&&expanded&&<RemoveRegistration agent={a} {...{api,hostId,refresh}}/>}{dirty&&<>{notice&&<span role="status" className="am-state">{notice}</span>}
     <button type="button" className="settings-button settings-cancel" disabled={busy} onClick={()=>{reset();setNotice('');setExpanded(false)}}>{uiText('cancelEdit')}</button>
     <button type="submit" className="settings-button settings-primary" disabled={busy||!dirty}>{busy?<LoaderCircle className="spin" size={16}/>:uiText('save')}</button>
   </>}</footer>}
 </div>}
 {notice&&!dirty&&!expanded&&<span className="sr-only" role="status">{notice}</span>}
 {error&&<p className="settings-error" role="alert">{error}</p>}
 </form>;
}
type RegistrationProps={api:WorkspaceApi;hostId:string;refresh:()=>void};
type RegistryAgent={id:string;name:string;version:string;description:string;repository?:string;package?:string};
type DirtyHandler=(id:string,value:boolean)=>void;

function AvailableAgents({api,hostId,refresh,markDirty,agents,componentGroup,install}:RegistrationProps&{
 markDirty:DirtyHandler;agents:Installation[];componentGroup:(a:Installation)=>React.ReactNode;install:(id:string)=>void;
}){
 const [open,setOpen]=useState(false),[adding,setAdding]=useState(false),[query,setQuery]=useState('');
 const [catalog,setCatalog]=useState<RegistryAgent[]>(),[error,setError]=useState(''),[retry,reload]=React.useReducer(n=>n+1,0);
 const [pending,setPending]=useState<string>(),[failed,setFailed]=useState<{id:string;message:string}>();
 const trigger=useRef<HTMLButtonElement>(null),nameInput=useRef<HTMLInputElement>(null);
 useEffect(()=>{
   if(!open||catalog)return;
   let active=true;
   setError('');
   api<{agents:RegistryAgent[]}>('acpRegistry',{hostId}).then(({agents})=>{
     if(active)setCatalog(agents);
   }).catch(e=>{if(active)setError(workspaceError(e))});
   return ()=>{active=false};
 },[api,hostId,open,retry,catalog]);
 const other=agents.filter(a=>!a.installed);
 const extra=(catalog??[]).filter(row=>!agents.some(a=>a.id==='acp-'+row.id));
 const search=query.trim().toLowerCase();
 const matches=(id:string,name:string)=>!search||[id,name].some(s=>s.toLowerCase().includes(search));
 const presets=other.filter(a=>matches(a.id,a.name||names[a.id]||a.id));
 const results=extra.filter(a=>matches(a.id,a.name));
 function closeForm(){
   setAdding(false);
   trigger.current?.focus({preventScroll:true});
 }
 async function add({id,version}:RegistryAgent){
   setPending(id);setFailed(undefined);
   try{
     await api('registerAcpAgent',{hostId,source:'registry',id,version});
     refresh();
   }catch(e){setFailed({id,message:workspaceError(e)})}
   finally{setPending(undefined)}
 }
 return <div className="am-panel am-available">
   <header className="am-available-header">
     <button type="button" className="am-disclosure" aria-expanded={open} onClick={()=>setOpen(!open)}>
       {open?<ChevronDown size={15}/>:<ChevronRight size={15}/>}<strong>{uiText('availableToInstall')}</strong>
       {catalog&&<small>{other.length+extra.length}</small>}
     </button>
     <label className="am-search"><Search size={15}/><input type="search" placeholder={uiText('searchAgents')} aria-label={uiText('searchAgents')} value={query}
       onFocus={()=>setOpen(true)} onChange={e=>{setOpen(true);setQuery(e.target.value)}}/></label>
     <button ref={trigger} type="button" className="settings-button" aria-expanded={adding} onClick={()=>adding?nameInput.current?.focus():setAdding(true)}>
       <Plus size={15}/>{uiText('addLocalAgent')}
     </button>
   </header>
   {adding&&<LocalAgentForm {...{api,hostId,markDirty,refresh,nameInput}} close={closeForm}/>}
   {open&&<>
     {presets.map(a=>a.custom?<div key={a.id} className="am-install-row">
       <strong className="am-agent-name"><AgentIcon agent={a.id} size={24}/>{a.name}</strong><span className="am-muted">{uiText('notInstalled')}</span>
       <div className="settings-row-actions"><RemoveRegistration agent={a} {...{api,hostId,refresh}}/></div>
     </div>:<InstallRow key={a.id} {...{api,hostId}} agent={a} components={componentGroup(a)} install={()=>install(a.id)} refresh={refresh}/>)}
     {results.map(row=><div key={row.id} className="am-install">
       <div className="am-install-row">
         <strong className="am-agent-name"><AgentIcon agent={'acp-'+row.id} size={24}/>{row.name}</strong>
         <span className="am-muted">{row.version}</span>
         <div className="settings-row-actions">
           {pending===row.id?<InstallProgress stage="installing"/>:<button type="button" className="settings-button" disabled={!!pending} onClick={()=>void add(row)}>{uiText(failed?.id===row.id?'retry':'install')}</button>}
           <InstallInfo><strong>{row.name}</strong><p>{row.description}</p><code>{row.package||row.repository}</code></InstallInfo>
         </div>
       </div>
       {failed?.id===row.id&&<p role="alert" className="settings-error">{failed.message}</p>}
     </div>)}
     {error?<p role="alert" className="settings-error">{error} <button type="button" className="am-retry" onClick={reload}>{uiText('retry')}</button></p>
       :!catalog?<p className="am-state" role="status">{uiText('loading')}</p>
       :!presets.length&&!results.length&&<p className="am-state" role="status">{uiText('noResults')}</p>}
   </>}
 </div>;
}

function LocalAgentForm({api,hostId,refresh,close,markDirty,nameInput}:RegistrationProps&{close:()=>void;markDirty:DirtyHandler;nameInput:React.RefObject<HTMLInputElement|null>}){
 const [name,setName]=useState(''),[command,setCommand]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const fields=useLaunchFields();
 const dirty=!!(name||command||fields.changed);
 useLayoutEffect(()=>{
   nameInput.current?.closest('form')?.scrollIntoView({block:'nearest'});
 },[nameInput,fields.env.length]);
 useEffect(()=>{markDirty('local-agent',dirty);return()=>markDirty('local-agent',false)},[dirty,markDirty]);
 async function submit(e:React.FormEvent){
   e.preventDefault();
   if(busy)return;
   if(fields.invalid){setError(uiText('invalidEnvironment'));return}
   setBusy(true);setError('');
   try{
     await api('registerAcpAgent',{hostId,source:'local',name:name.trim(),command:command.trim(),...fields.payload()});
     close();refresh();
   }catch(e){
     const message=workspaceError(e);
     setError(/Invalid launch arguments/.test(message)?uiText('invalidArguments'):message);
     setBusy(false);
   }
 }
 return <form className="am-agent" data-expanded="true" aria-label={uiText('addLocalAgent')} onSubmit={submit}>
   <div className="am-agent-details">
     <label className="settings-field am-launch-line"><span>{uiText('agentName')}</span>
       <input ref={nameInput} autoFocus name="name" required disabled={busy} value={name} autoComplete="off" onChange={e=>{setName(e.target.value);setError('')}}/>
     </label>
     <label className="settings-field am-launch-line"><span>{uiText('agentCommand')}</span>
       <input name="command" required disabled={busy} value={command} autoComplete="off" spellCheck={false} onChange={e=>{setCommand(e.target.value);setError('')}}/>
     </label>
     <LaunchFields fields={fields} busy={busy} clear={()=>setError('')}/>
     {error&&<p role="alert" className="settings-error">{error}</p>}
     <footer>
       <button type="button" className="settings-button settings-cancel" disabled={busy} onClick={close}>{uiText('cancelEdit')}</button>
       <button type="submit" className="settings-button settings-primary" disabled={busy||!name.trim()||!command.trim()}>{busy?<LoaderCircle className="spin" size={16}/>:uiText('checkAndAdd')}</button>
     </footer>
   </div>
 </form>;
}

function RemoveRegistration({api,hostId,agent,refresh}:RegistrationProps&{agent:Installation}){
 const [busy,setBusy]=useState(false),[error,setError]=useState('');
 async function remove(){
   setBusy(true);setError('');
   try{await api('removeAcpAgent',{hostId,agent:agent.id});refresh()}
   catch(e){setError(workspaceError(e));setBusy(false)}
 }
 const title=uiText('remove')+' '+agent.name;
 return <Dialog.Root>
   <Dialog.Trigger className="am-icon am-remove" aria-label={title} title={title}><Trash2 size={16}/></Dialog.Trigger>
   <Dialog.Portal container={document.querySelector('.workspace-app')}>
     <Dialog.Backdrop className="am-backdrop"/><Dialog.Popup className="am-confirm">
       <Dialog.Title>{title}</Dialog.Title>
       {error&&<p className="settings-error" role="alert">{error}</p>}
       <div className="settings-row-actions"><Dialog.Close disabled={busy} className="settings-button">{uiText('cancelEdit')}</Dialog.Close>
         <button type="button" className="settings-button settings-primary" disabled={busy} onClick={remove}>{busy?<LoaderCircle className="spin" size={16}/>:uiText('remove')}</button>
       </div>
     </Dialog.Popup>
   </Dialog.Portal>
 </Dialog.Root>;
}

function InstallRow({agent:a,components,api,hostId,install,refresh}:{agent:Installation;components:React.ReactNode;api:WorkspaceApi;hostId:string;install:()=>void;refresh:()=>void}){
 const [log,setLog]=useState<string|null>(null),[error,setError]=useState(''),[path,setPath]=useState(''),[details,setDetails]=useState(false);
 const running=a.operation?.status==='running';
 async function logs(){try{setLog((await api<{log:string}>('agentInstallLog',{hostId,agent:a.id})).log)}catch(e){setError(workspaceError(e))}}
 const status=a.error?uiText('detectionFailed')
   :a.operation?.status==='failed'?uiText('installationFailed')
   :a.id==='pi'&&a.version&&!a.path?'Pi '+a.version+' · '+installDescription(a)
   :installDescription(a)||uiText('notInstalled');
 return <div className="am-install"><div className="am-install-row">
   <button type="button" className="am-agent-name" onClick={()=>setDetails(v=>!v)} aria-expanded={details}><AgentIcon agent={a.id} size={24}/><strong>{a.name||names[a.id]||a.id}</strong></button>
   {components||(!running&&<span className="am-muted" role="status">{status}</span>)}
   {(!components||a.operation)&&<div className="settings-row-actions">
     {a.operation&&<button type="button" className="settings-button" onClick={logs}>{uiText('viewLog')}</button>}
     {!components&&<AgentInstall agent={a} className="settings-button" {...{install,refresh}}/>}
   </div>}
 </div>
 {(a.error||a.operation?.error||error)&&<p className="settings-error" role="alert">{error||a.operation?.error||a.error}</p>}
 {details&&<form className="am-path-form" aria-label={uiText('setExecutablePath')} onSubmit={async e=>{e.preventDefault();setError('');try{await api('agentExecutable',{hostId,agent:a.id,path});refresh()}catch(e){setError(workspaceError(e))}}}><label className="settings-field">{uiText('executablePath')}<input name="path" required value={path} onChange={e=>setPath(e.target.value)} spellCheck={false}/></label><button className="settings-button" type="submit">{uiText('detect')}</button><button type="button" className="settings-button" onClick={async()=>{try{await api('agentExecutable',{hostId,agent:a.id,path:''});refresh()}catch(e){setError(workspaceError(e))}}}>{uiText('useDetectedPath')}</button></form>}
 {log!==null&&<div className="am-log"><header>{a.name||names[a.id]||a.id}<button type="button" className="settings-button" onClick={logs}>{uiText('refresh')}</button><button type="button" className="settings-button" onClick={()=>setLog(null)}>{uiText('collapsePanel')}</button></header><pre tabIndex={0}>{log||'…'}</pre></div>}
 </div>;
}
type Account={id:string;preferred?:boolean;connection_id?:string;is_default:boolean;name:string;native:{ready:boolean;stale?:boolean;error?:string;plan?:string;email?:string};login?:string|null};
function AccountEditor({api,hostId,provider,accounts,id,close,saved}:{
 api:WorkspaceApi;hostId:string;provider:ModelProvider;accounts:Account[];id:string;close:()=>void;saved:()=>void;
}){
 const source=provider.source!, adding=id==='new';
 const original=accounts.find(a=>a.id===id)?.name??'';
 const [name,setName]=useState(original),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const [login,setLogin]=useState<{id:string;hint:string}>(),[identity,setIdentity]=useState<Account['native']>();
 const [starting,setStarting]=useState(false);
 const draft=useRef<string|undefined>(undefined),mounted=useRef(true);
 let n=accounts.length+1;
 while(accounts.some(a=>a.name===provider.name+' '+n))n++;
 const suggested=provider.name+' '+n;
 function loginError(e:unknown){
  const message=workspaceError(e);
  if(/Login expired|Finish account login first/.test(message)){
   if(message.includes('Login expired'))draft.current=undefined;
   setLogin(undefined);setIdentity(undefined);setError(uiText('loginFailed'));
  }else setError(message)
 }
 const discard=useCallback(async()=>{
  const id=draft.current;
  if(!id)return;
  draft.current=undefined;
  await api('cancelSubscriptionLogin',{hostId,source,id});
 },[api,hostId,source]);
 useEffect(()=>{
  mounted.current=true;
  return()=>{mounted.current=false;void discard().catch(()=>{})};
 },[discard]);
 async function authorize(){
  setStarting(true);setError('');setIdentity(undefined);setLogin(undefined);
  try{
   await discard();
   if(!mounted.current)return;
   const r=await api<{login_id:string;interactive_command?:string}>('loginSubscriptionAccount',{hostId,source,id:'new'});
   draft.current=r.login_id;
   if(!mounted.current){await discard();return}
   setLogin({id:r.login_id,hint:r.interactive_command?uiText('inTheTerminalEnter')+r.interactive_command:uiText('awaitingApproval')});
  }catch(e){setError(workspaceError(e))}finally{setStarting(false)}
 }
 useEffect(()=>{
  if(!login||identity)return;
  let active=true,checking=false,timer:ReturnType<typeof setTimeout>;
  async function check(){
   if(checking)return;
   clearTimeout(timer);checking=true;
   try{
    const r=await readStatus(()=>api<{native:Account['native'];failed:boolean}>('subscriptionLoginStatus',{hostId,source,id:login!.id}),()=>active);
    if(!active)return;
    if(r.native.ready){setIdentity(r.native);return}
    if(r.failed)throw Error(uiText('loginFailed'));
    timer=setTimeout(check,2500);
   }catch(e){if(active){loginError(e);setLogin(undefined)}}finally{checking=false}
  }
  void check();window.addEventListener('focus',check);
  return()=>{active=false;clearTimeout(timer);window.removeEventListener('focus',check)};
 },[api,hostId,source,login,identity]);
 async function save(){
  setBusy(true);setError('');
  try{
   if(adding){
    await api('addSubscriptionAccount',{hostId,source,name:name.trim()||suggested,login_id:draft.current});
    draft.current=undefined;
   }else await api('renameSubscriptionAccount',{hostId,source,id,name:name.trim()});
   saved();
  }catch(e){loginError(e)}finally{setBusy(false)}
 }
 return <ProviderDialog title={<><AgentIcon agent={provider.native_agent!} size={21}/>{uiText(adding?'addAccount':'editAlias')} · {provider.name}</>}
    busy={busy} disabled={adding?!identity:!name.trim()||name.trim()===original} error={error} close={close} submit={save}>
  <label className="settings-field"><span>{uiText('accountAliasLabel')}{adding&&<small>{uiText('optional')}</small>}</span>
    <input name="name" autoComplete="off" placeholder={adding?suggested:original} disabled={busy} value={name} onChange={e=>setName(e.target.value)}/>
  </label>
  {adding&&<div className="settings-field"><span>{uiText('account')}</span><div className="provider-auth">
   {identity?<span role="status"><CheckCircle2 size={16}/>{identity.email||uiText('connected')}<PlanBadge plan={identity.plan}/></span>
    :login?<span role="status"><LoaderCircle className="spin" size={15}/>{login.hint}</span>
    :<button type="button" className="settings-button" disabled={starting} onClick={authorize}>{starting?<LoaderCircle className="spin" size={15}/>:<ExternalLink size={15}/>}{uiText('signIn')}</button>}
  </div></div>}
 </ProviderDialog>
}

export function SubscriptionAccounts({api,hostId,onChange,markDirty,provider,enabled=true,detection=0,onAccounts,startExpanded=false}:{startExpanded?:boolean;onAccounts?:(agent:string,rows:Account[])=>void;enabled?:boolean;detection?:number;api:WorkspaceApi;hostId:string;onChange:()=>void;markDirty:(id:string,v:boolean)=>void;provider:ModelProvider}){
 const [accounts,setAccounts]=useState<Account[]>([]),[auto,setAuto]=useState(false),[expanded,setExpanded]=useState(startExpanded||!onAccounts),[error,setError]=useState(''),[editing,setEditing]=useState<string|null>(null),[removing,setRemoving]=useState<string|null>(null),[revision,setRevision]=useState(0);
 const [pendingChange,setPendingChange]=useState<'account'|'policy'>();
 const busy=!!pendingChange;
 const agent=provider.native_agent!,title=provider.name,source=provider.source!;

 useEffect(()=>{if(startExpanded)setExpanded(true)},[startExpanded]);
 useEffect(()=>{markDirty('account-'+source,editing!==null);return()=>markDirty('account-'+source,false)},[editing,markDirty,source]);
 const [terminal,setTerminal]=useState<{id:string;hint:string}>();
 const signedIn=accounts.some(a=>a.native.ready);
 const usage=useProviderUsage(api,hostId,source,enabled&&signedIn&&(!provider.terminal_login||expanded));
 const reloadUsage=usage.reload;
 const pendingIds=useRef(new Set<string>());
 useEffect(()=>{
  if(!enabled)return;
  let active=true,timer:ReturnType<typeof setTimeout>;
  async function read(){
   try{
    const {accounts:rows}=await readStatus(()=>api<{accounts:Account[]}>('subscriptionAccounts',{hostId,source,refresh:!!(revision||detection||pendingIds.current.size)}),()=>active);
    if(!active)return;
    if(rows.some(a=>a.native.ready&&pendingIds.current.has(a.id))){reloadUsage();onChange()}
    if(terminal&&!rows.some(a=>a.id===terminal.id&&!a.native.ready))setTerminal(undefined);
    pendingIds.current=new Set(rows.filter(a=>!a.native.ready&&a.login==='pending').map(a=>a.id));
    setAccounts(rows);onAccounts?.(agent,rows);
    if(pendingIds.current.size)timer=setTimeout(read,2000);
    else if(rows.some(a=>a.native.error||a.native.stale))timer=setTimeout(read,30000);
   }catch(e){if(active)setError(workspaceError(e))}
  }
  void read();
  const refresh=()=>{setRevision(v=>v+1);onChange()};
  if(terminal)window.addEventListener('focus',refresh);
  if(!onAccounts)api<{auto_switch:boolean}>('subscriptionPolicy',{hostId,source}).then(r=>{if(active)setAuto(r.auto_switch)}).catch(e=>{if(active)setError(workspaceError(e))});
  return()=>{active=false;clearTimeout(timer);window.removeEventListener('focus',refresh)};
 },[api,hostId,source,revision,reloadUsage,enabled,detection,terminal]);

 async function perform(fn:()=>Promise<unknown>,change:'account'|'policy'='account'){
  setPendingChange(change);setError('');try{await fn();setRevision(v=>v+1)}catch(e){
  setError(/Provider is in use|Provider selected for next turn/.test(String(e))?uiText('switchAccountFirst'):workspaceError(e))
 }finally{setPendingChange(undefined)}}
 const list=useRef<HTMLDivElement>(null);
 const movedButton=useRef<HTMLButtonElement|null>(null);
 const positions=useRef(new Map<HTMLElement,number>());
 useLayoutEffect(()=>{
   if(busy)return;
   for(const [row,top] of positions.current){
     for(const animation of row.getAnimations())if(animation.id==='account-order')animation.cancel();
     const y=top-row.getBoundingClientRect().top;
     if(y)row.animate([{translate:'0 '+y+'px'},{translate:'0 0'}],{id:'account-order',duration:290,easing:'cubic-bezier(.2,.8,.2,1)'});
   }
   positions.current.clear();
   const button=movedButton.current;
   if(!button)return;
   movedButton.current=null;
   if(document.activeElement!==document.body&&document.activeElement!==button)return;
   const target=button.disabled?button.parentElement?.querySelector<HTMLButtonElement>('button:not(:disabled)'):button;
   target?.focus();
 },[busy,accounts]);
 async function move(index:number,delta:number,button:HTMLButtonElement|null){
   const next=accounts.slice();
   next.splice(index+delta,0,...next.splice(index,1));
   movedButton.current=button;
   await api('reorderSubscriptionAccounts',{hostId,source,ids:next.map(a=>a.id)});
   if(!matchMedia('(prefers-reduced-motion:reduce)').matches){
     list.current?.querySelectorAll<HTMLElement>('.am-account').forEach(row=>positions.current.set(row,row.getBoundingClientRect().top));
   }
   setAccounts(next);onChange();
 }
 const group=React.useId();
 function finishEdit(focus=removing?'remove-'+removing:editing==='new'?'new':'edit-'+editing){
  setEditing(null);setRemoving(null);setError('');
  requestAnimationFrame(()=>document.getElementById(group+focus)?.focus());
 }
 function startEdit(account?:Account){setError('');setEditing(account?.id??'new')}
 function login(a:Account,cancel:boolean){
  void perform(async()=>{
   const result=await api<{terminal?:boolean;interactive_command?:string}>(cancel?'cancelSubscriptionLogin':'loginSubscriptionAccount',{hostId,source,id:a.id});
   if(result.terminal){
    setTerminal({id:a.id,hint:result.interactive_command?uiText('inTheTerminalEnter')+result.interactive_command:uiText('terminalOpened')});
    return;
   }
   if(!cancel)pendingIds.current.add(a.id);
   setAccounts(rows=>rows.map(row=>row.id===a.id?{...row,login:cancel?null:'pending'}:row));
  });
 }
 function remove(id:string){
  void perform(async()=>{
   await api('removeSubscriptionAccount',{hostId,source,id});
   setAccounts(rows=>rows.filter(a=>a.id!==id));finishEdit('new');onChange();
  });
 }
 const [dragged,setDragged]=useState(''),[over,setOver]=useState('');
 // Core always includes the default account. Ordering a partial list is rejected.
 const loading=!accounts.length&&!error;
 const locked=busy||loading||editing!==null||removing!==null;
 const multiple=accounts.length>1;
 return <div className="am-subscription">
  <header className="am-source-header">
   <button type="button" className="am-source-title" aria-expanded={expanded} disabled={locked} onClick={()=>setExpanded(v=>!v)}>
    <AgentIcon agent={agent} size={22}/><strong>{title}{!provider.terminal_login&&uiText('plan')}</strong>
    {expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>}
   </button>
   {onAccounts&&!!accounts.length&&!expanded&&<small className="am-muted">{!signedIn&&!multiple&&!accounts[0].native.error?uiText('cardLogin'):uiText(accounts.length===1?'modelOneAccount':'modelAccountCount',{count:accounts.length})}</small>}
   {multiple&&!onAccounts&&<label className="am-switch">{uiText('autoSwitch')}
    <Switch.Root className="topic-switch" checked={auto} disabled={pendingChange==='account'}
      aria-busy={pendingChange==='policy'} readOnly={pendingChange==='policy'}
      onCheckedChange={value=>perform(async()=>{
        await api('saveSubscriptionPolicy',{hostId,source,auto_switch:value});
        setAuto(value);
      },'policy')}><Switch.Thumb/></Switch.Root>
   </label>}
   {signedIn&&expanded&&<button type="button" className="am-icon am-refresh" disabled={usage.loading} aria-busy={usage.loading} aria-label={uiText('refreshQuota')} onClick={reloadUsage}><RefreshCw size={15} className={usage.loading?'spin':''}/></button>}
   {!accounts.length&&error
     ?<button type="button" className="settings-button" onClick={()=>{setError('');setRevision(v=>v+1)}}>{uiText('retry')}</button>
     :<button type="button" className="settings-button am-add-button" disabled={locked} aria-busy={loading} id={group+'new'} aria-label={uiText('addAccount')} onClick={()=>startEdit()}>
       {loading?<LoaderCircle className="spin" size={15}/>:<Plus size={15}/>}<span>{uiText('addAccount')}</span>
     </button>}
  </header>
 {editing!==null&&<AccountEditor {...{api,hostId,provider,accounts}} id={editing} close={()=>finishEdit()}
   saved={()=>{finishEdit();setExpanded(true);setRevision(v=>v+1);reloadUsage();onChange()}}/>}
 {expanded&&<div ref={list} className="am-accounts" onKeyDown={e=>{if(e.key==='Escape'&&!busy&&removing){e.stopPropagation();finishEdit()}}}>
  {accounts.map((a,index)=>{
   const pending=!a.native.ready&&a.login==='pending';
   const label=a.is_default?uiText('defaultAccount'):a.name;
   const quota=a.native.ready?usage.rows.find(r=>r.id===a.connection_id)?.quota:undefined;
   const email=a.native.ready&&(a.native.email||quota?.email);
   const from=accounts.findIndex(row=>row.id===dragged);
   return <div key={a.id} className="am-account" data-signed={a.native.ready} data-drop={over===a.id&&dragged!==a.id?(from<index?'after':'before'):undefined}
    draggable={!locked&&accounts.length>1}
    onDragStart={e=>{e.dataTransfer.effectAllowed='move';e.dataTransfer.setData('text/plain',a.id);setDragged(a.id)}}
    onDragOver={e=>{if(dragged){e.preventDefault();setOver(a.id)}}}
    onDragEnd={()=>{setDragged('');setOver('')}}
    onDrop={e=>{if(from<0)return;e.preventDefault();setDragged('');setOver('');if(from!==index)void perform(()=>move(from,index-from,null))}}>
    {multiple&&<div className="am-order"><button type="button" disabled={locked||index===0} aria-label={uiText('moveUp',{value:a.name})} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,-1,button))}}><ChevronUp size={16}/></button><button type="button" disabled={locked||index===accounts.length-1} aria-label={uiText('moveDown',{value:a.name})} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,1,button))}}><ChevronDown size={16}/></button></div>}
     <div className="am-identity"><div className="am-account-name"><strong>{label}</strong>
      {a.native.ready&&<PlanBadge plan={a.native.plan||quota?.plan}/>}
      {a.native.stale&&<small className="am-muted">{uiText('cached')}</small>}
      {a.preferred&&<small className="am-badge">{uiText('preferred')}</small>}
      </div>{email&&<span className="am-email" title={email}>{email}</span>}
     </div>
     <div className="am-account-auth">
      {removing===a.id?<div className="settings-row-actions">
       <button type="button" autoFocus className="settings-button settings-cancel" disabled={busy} onClick={()=>finishEdit()}>{uiText('cancelEdit')}</button>
       <button type="button" className="settings-button settings-destructive" disabled={busy} onClick={()=>remove(a.id)}>{uiText('delete')} · {label}</button>
      </div>:<div className="am-login">
       {!a.native.ready&&(pending||a.login==='failed')&&<span className="am-muted" role="status">{pending&&<LoaderCircle size={14} className="spin"/>}{pending?uiText('awaitingApproval'):uiText('loginFailed')}</span>}
       {terminal?.id===a.id&&<span className="am-muted" role="status">{terminal.hint}</span>}
       {(pending||(!a.native.error&&(!a.native.ready||provider.terminal_login)))&&<button type="button" className="settings-button" disabled={locked} onClick={()=>login(a,pending)}>{pending?uiText('cancelSignIn'):a.native.ready?uiText('reconnect'):uiText('signIn')}</button>}
       {!a.is_default&&<button type="button" className="am-icon" aria-label={uiText('editAlias')+' · '+label} disabled={locked} id={group+'edit-'+a.id} onClick={()=>startEdit(a)}><Pencil size={14}/></button>}
       {!a.is_default&&<button type="button" className="am-icon am-remove" aria-label={uiText('deleteAccount')+' · '+label} disabled={locked} id={group+'remove-'+a.id} onClick={()=>{setError('');setRemoving(a.id)}}><Trash2 size={17}/></button>}
      </div>}
      {a.native.error&&!pending&&<span className="settings-error">{a.native.error}</span>}
     </div>
     {a.native.ready&&quota?.status!=='unsupported'&&(provider.terminal_login&&quota?.windows.length?<div className="am-native-meters"><NativeQuota quota={quota} loading={usage.loading}/></div>:<AccountQuota quota={quota} loading={usage.loading} failed={!!usage.error}/>)}
   </div>
  })}
 </div>}{error&&<p className="settings-error" role="alert">{error}</p>}</div>;
}
