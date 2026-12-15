import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {type AgentLaunch,type AgentInstallation as Installation,AgentUpdate,AgentInstall,installDescription} from '../../ui/InstallInfo';
import React,{useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react';
import {mobileDeviceToken} from '../../api/mobileHost';
import {Dialog} from '@base-ui/react/dialog';
import {Switch} from '@base-ui/react/switch';
import {CircleMinus,Eye,EyeOff,ChevronUp,ChevronDown,ChevronRight,Layers,LoaderCircle,Monitor,Pencil,Plus,RefreshCw,Tag,Trash2} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentIcon,AgentPicker,agentNames,type AgentSelection,type WorkspaceApi} from '../topics/AgentPicker';
import {AccountQuota,useProviderUsage} from './ProviderUsage';
import {ProvidersPage,type ModelProvider} from './ProvidersPage';

type Selection={provider_id:string;model?:string;reasoning_effort?:string};
type Peer={host_id:string;name:string;state:string};
const names:Record<string,string>={...agentNames,claude:'Claude Code',dsh:'DSH'};
export function AgentModelsSettings({api}:{api:WorkspaceApi;}){
 const [hostId,setHostId]=useState(''),[peers,setPeers]=useState<Peer[]>([]),[peerError,setPeerError]=useState(''),[pending,setPending]=useState<string|null>(null);
 const dirty=useRef(new Set<string>());
 const markDirty=useCallback((id:string,value:boolean)=>{if(value)dirty.current.add(id);else dirty.current.delete(id)},[]);
 useEffect(()=>{if(mobileDeviceToken())return;let active=true;const read=()=>api<{peers:Peer[]}>('peers').then(r=>{if(active){setPeers(r.peers);setPeerError('')}}).catch(e=>{if(active)setPeerError(String(e))});void read();const timer=setInterval(read,15000);return()=>{active=false;clearInterval(timer)}},[api]);
 const online=!hostId||peers.some(p=>p.host_id===hostId&&p.state==='online');
 function switchHost(id:string){if(dirty.current.size){setPending(id);return}setHostId(id)}
 return <div className="settings-page-content agent-models-page"><header className="settings-page-heading"><h1>{uiText('agentsLabel')}</h1>{!mobileDeviceToken()&&<ChoicePicker label={uiText('executionDevice')} hideLabel value={hostId} onChange={switchHost} items={[{value:'',label:uiText('thisDevice'),icon:<Monitor size={16}/>},...peers.map(p=>({value:p.host_id,label:p.name+(p.state==='online'?'':uiText('offline')),icon:<Monitor size={16}/>}))]}/>}</header>
 {peerError&&<p className="settings-error" role="alert">{peerError}</p>}
 {online?<DeviceModels key={hostId} {...{api,hostId,markDirty}}/>:<div className="settings-empty" role="status">{uiText('deviceOffline')}</div>}
 <Dialog.Root open={pending!==null} onOpenChange={open=>{if(!open)setPending(null)}}><Dialog.Portal container={document.querySelector('.workspace-app')}><Dialog.Backdrop className="am-backdrop"/><Dialog.Popup className="am-confirm"><Dialog.Title>{uiText('discardUnsavedChanges')}</Dialog.Title><div className="settings-row-actions"><Dialog.Close className="settings-button">{uiText('keepEditing')}</Dialog.Close><button type="button" className="settings-button settings-primary" onClick={()=>{dirty.current.clear();setHostId(pending!);setPending(null)}}>{uiText('discardSwitch')}</button></div></Dialog.Popup></Dialog.Portal></Dialog.Root>
 </div>;
}
function DeviceModels({api,hostId,markDirty}:{api:WorkspaceApi;hostId:string;markDirty:(id:string,value:boolean)=>void}){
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
 const componentGroup=(a:Installation)=>hasComponentGroup(a)?<AgentComponentGroup api={api} hostId={hostId} agent={a} revision={versionRevision} agentName={names[a.id]||a.id} button="settings-button" onAction={(id,update)=>void install(a.id,update,id)}>
   <span title={uiText('versionsInstallation')}>{a.installed&&a.version?<><span className="sr-only">{uiText('versionsInstallation')} · </span>{a.version}</>:uiText('versionsInstallation')}</span>
 </AgentComponentGroup>:null;
 const manage=()=>document.getElementById('model-sources')?.scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth',block:'start'});
 return <><section className="am-panel"><header className="am-section-title"><h2><Layers size={20}/>{uiText('versionsInstallation')}</h2><button type="button" className="settings-button" disabled={loading} aria-busy={loading} onClick={refresh}><RefreshCw size={14} className={loading?'spin':undefined}/>{uiText('detectAgain')}</button></header>
 {loading&&!agents.length?<p role="status" className="am-state">{uiText('detecting')}</p>:<>
 <div className="am-column-head"><strong>{uiText('installed')}</strong><span>{uiText('modelSource')}</span><span>{uiText('defaultModel')}</span></div>
 {!agents.some(a=>a.installed)&&!loading&&!error&&<p className="am-state">{uiText('noInstalledAgentsDetected')}</p>}
 {agents.filter(a=>a.installed).map(a=><AgentRow key={a.id} installation={a} components={componentGroup(a)} revision={versionRevision} update={()=>void install(a.id,true)} selection={defaults[a.id]} {...{api,hostId,providers,markDirty,manage}} onSaved={(s,launch)=>{
   setDefaults(d=>({...d,[a.id]:s}));
   if(launch)setAgents(rows=>rows.map(row=>row.id===a.id?{...row,launch}:row));
 }}/>)}
 {agents.some(a=>!a.installed)&&<><h3 className="am-available-title">{uiText('availableToInstall')}</h3>{agents.filter(a=>!a.installed).map(a=><InstallRow key={a.id} {...{api,hostId}} agent={a} components={componentGroup(a)} install={()=>install(a.id)} refresh={refresh}/>)}</>}
 </>}{(error||pollError)&&<p className="settings-error" role="alert">{error||pollError}</p>}
 </section><section id="model-sources" className="am-panel"><header className="am-section-title"><h2><Layers size={20}/>{uiText('modelSources')}</h2></header>{catalogError&&<p role="alert" className="settings-error">{catalogError}</p>}{providers.filter(p=>p.native_agent&&p.source).map(provider=><SubscriptionAccounts key={provider.id} {...{api,hostId,markDirty,provider}} onChange={reloadCatalog} detection={revision}/>)}<ProvidersPage {...{api,hostId,usage,providers}} onChanged={reloadCatalog} onDirty={markApiDirty}/></section></>;
}
type Variable={id:number;key:string;value:string|null;visible?:boolean};
const variables=(launch?:AgentLaunch):Variable[]=>launch?.environment.map((key,id)=>({key,id,value:null}))??[];
function AgentRow({installation:a,components,revision,update,selection,api,hostId,providers,markDirty,onSaved,manage}:{installation:Installation;components:React.ReactNode;revision:number;update:()=>void;selection?:Selection|null;api:WorkspaceApi;hostId:string;providers:ModelProvider[];markDirty:(id:string,value:boolean)=>void;onSaved:(s:Selection|null,launch?:AgentLaunch)=>void;manage:()=>void}){
 const native=providers.find(p=>p.native_agent===a.id)?.id||'native-'+a.id;
 const effective=selection?{...selection,provider_id:selection.provider_id==='native-'+a.id?native:selection.provider_id}:null;
 const saved:AgentSelection={agent:a.id,...(effective||{provider_id:native}),permission_mode:a.launch?.permission_mode};
 const [draft,setDraft]=useState(saved),[expanded,setExpanded]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('');
 const [args,setArgs]=useState(a.launch?.arguments??''),[env,setEnv]=useState(()=>variables(a.launch));
 const nextId=useRef(env.length);
 const modelChanged=draft.provider_id!==saved.provider_id||draft.model!==saved.model||draft.reasoning_effort!==saved.reasoning_effort;
 const launchChanged=a.launch&&(args!==a.launch.arguments||draft.permission_mode!==saved.permission_mode||
   env.length!==a.launch.environment.length||env.some(({key,value},i)=>value!==null||key!==a.launch!.environment[i]));
 const dirty=!!(modelChanged||launchChanged);
 function reset(){
   setDraft(saved);setArgs(a.launch?.arguments??'');setEnv(variables(a.launch));nextId.current=a.launch?.environment.length??0;setError('');
 }
 useEffect(()=>{markDirty(a.id,dirty);return()=>markDirty(a.id,false)},[dirty,a.id,markDirty]);
 useEffect(()=>{if(!dirty)reset()},[JSON.stringify(selection),JSON.stringify(a.launch),a.id,native]);
 function updateVariable(id:number,patch:Partial<Variable>){
   setEnv(list=>list.map(row=>row.id===id?{...row,...patch}:row));setNotice('');setError('');
 }
 const sources=providers.filter(p=>p.kind==='api'||p.native_agent).filter(p=>p.agents.includes(a.id));
 function change(v:AgentSelection){setDraft(v);setExpanded(true);setNotice('')}
 async function chooseSource(id:string){
  const previous=draft;change({...draft,provider_id:id,model:undefined,reasoning_effort:undefined});
  if(!previous.model)return;
  setBusy(true);setError('');try{const catalog=await api<{models:{id:string;reasoning_efforts?:string[]}[]}>('models',{hostId,agent:a.id,provider_id:id});const same=catalog.models.find(m=>m.id===previous.model);if(same)setDraft({...previous,provider_id:id,reasoning_effort:same.reasoning_efforts?.includes(previous.reasoning_effort||'')?previous.reasoning_effort:undefined})}catch(e){setError(workspaceError(e))}finally{setBusy(false)}
 }
 async function save(e:React.FormEvent){
   e.preventDefault();
   if(!dirty||busy)return;
   const {agent,permission_mode,...s}=draft;
   if(launchChanged&&env.some(({key},i)=>!/^[a-z_][a-z_0-9]*$/i.test(key)||env.findIndex(v=>v.key===key)!==i)){
     setError(uiText('invalidEnvironment'));return;
   }
   setBusy(true);setError('');setNotice('');
   try{
     let launch=a.launch;
     if(launchChanged){
       launch=await api<AgentLaunch>('saveAgentLaunch',{hostId,agent,arguments:args,permission_mode,environment:Object.fromEntries(env.map(v=>[v.key,v.value]))});
       setEnv(variables(launch));nextId.current=launch.environment.length;
       onSaved(selection??null,launch);
     }
     if(modelChanged){
       const own=s.provider_id?.startsWith('native-')&&!s.model;
       const r=await api<{selection:Selection|null}>(own?'resetAgentDefault':'saveAgentDefault',{hostId,agent,...s});
       setDraft({agent,...(r.selection||{provider_id:native}),permission_mode});onSaved(r.selection,launch);
     }
     setNotice(uiText('saved'));
   }catch(e){
     const message=workspaceError(e);
     setError(/Launch arguments conflict/.test(message)?uiText('managedArguments'):/Invalid launch arguments/.test(message)?uiText('invalidArguments'):message);
   }finally{setBusy(false)}
 }
 return <form className="am-agent" data-expanded={expanded} aria-label={names[a.id]} onSubmit={save}><div className="am-agent-grid"><button type="button" className="am-agent-name" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}><AgentIcon agent={a.id} size={24}/><strong>{names[a.id]}</strong><ChevronRight size={14}/></button>
 {components||<div className="am-version-status"><AgentUpdate api={api} hostId={hostId} revision={revision} agent={a} className="settings-button" onUpdate={update}/></div>}
 <ChoicePicker label={uiText('modelSource')} hideLabel value={draft.provider_id||native} disabled={busy} onChange={id=>void chooseSource(id)} items={[...(native.startsWith('native-')?[{value:native,label:uiText('cLIConfiguration')}]:[]),...sources.map(p=>({value:p.id,label:p.native_agent?p.name+uiText('plan'):p.name}))]} action={{label:uiText('manageSources'),onClick:manage}}/>
 <div className="am-model"><AgentPicker value={draft} onChange={change} {...{api,hostId}} installed={{ids:[a.id]}} permissionModes={a.launch?.permission_modes} label={uiText('defaultModel')} chooseProvider={false} disabled={busy}/></div>
</div>
 {a.operation?.error&&<p className="settings-error" role="alert">{a.operation.error}</p>}
 {expanded&&<div className="am-agent-details">
   {a.launch&&<>
     <label className="settings-field am-launch-line"><span>{uiText('launchArguments')}</span>
       <input name="arguments" disabled={busy} autoComplete="off" autoCapitalize="none" spellCheck={false} value={args} onChange={e=>{setArgs(e.target.value);setNotice('');setError('')}}/>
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
             setEnv(env.filter(v=>v.id!==id));setError('');setNotice('');
             requestAnimationFrame(()=>parent.querySelector<HTMLButtonElement>('.am-add-variable')?.focus());
           }}><CircleMinus size={16}/></button>
         </div>)}
         <button type="button" className="am-add-variable" disabled={busy} onClick={e=>{
           const parent=e.currentTarget.parentElement!;
           setEnv([...env,{id:nextId.current++,key:'',value:''}]);setNotice('');
           requestAnimationFrame(()=>parent.querySelector<HTMLInputElement>('.am-variable:last-of-type>input')?.focus());
         }}><Plus size={15}/>{uiText('addVariable')}</button>
       </div>
     </div>
   </>}
   <footer>{notice&&<span role="status" className="am-state">{notice}</span>}
     <button type="button" className="settings-button settings-cancel" disabled={busy} onClick={()=>{reset();setNotice('');setExpanded(false)}}>{uiText('cancelEdit')}</button>
     <button type="submit" className="settings-button settings-primary" disabled={busy||!dirty}>{busy?<LoaderCircle className="spin" size={16}/>:uiText('save')}</button>
   </footer>
 </div>}
 {error&&<p className="settings-error" role="alert">{error}</p>}
 </form>;
}
function InstallRow({agent:a,components,api,hostId,install,refresh}:{agent:Installation;components:React.ReactNode;api:WorkspaceApi;hostId:string;install:()=>void;refresh:()=>void}){
 const [log,setLog]=useState<string|null>(null),[error,setError]=useState(''),[path,setPath]=useState(''),[details,setDetails]=useState(false);
 const running=a.operation?.status==='running';
 async function logs(){try{setLog((await api<{log:string}>('agentInstallLog',{hostId,agent:a.id})).log)}catch(e){setError(workspaceError(e))}}
 const status=a.error?uiText('detectionFailed')
   :a.operation?.status==='failed'?uiText('installationFailed')
   :a.id==='pi'&&a.version&&!a.path?'Pi '+a.version+' · '+installDescription(a)
   :uiText('notInstalled');
 return <div className="am-install"><div className="am-install-row">
   <button type="button" className="am-agent-name" onClick={()=>setDetails(v=>!v)} aria-expanded={details}><AgentIcon agent={a.id} size={24}/><strong>{names[a.id]}</strong></button>
   {components||(!running&&<span className="am-muted" role="status">{status}</span>)}
   {(!components||a.operation)&&<div className="settings-row-actions">
     {a.operation&&<button type="button" className="settings-button" onClick={logs}>{uiText('viewLog')}</button>}
     {!components&&<AgentInstall agent={a} className="settings-button" {...{install,refresh}}/>}
   </div>}
 </div>
 {(a.error||a.operation?.error||error)&&<p className="settings-error" role="alert">{error||a.operation?.error||a.error}</p>}
 {details&&<form className="am-path-form" aria-label={uiText('setExecutablePath')} onSubmit={async e=>{e.preventDefault();setError('');try{await api('agentExecutable',{hostId,agent:a.id,path});refresh()}catch(e){setError(workspaceError(e))}}}><label className="settings-field">{uiText('executablePath')}<input name="path" required value={path} onChange={e=>setPath(e.target.value)} spellCheck={false}/></label><button className="settings-button" type="submit">{uiText('detect')}</button><button type="button" className="settings-button" onClick={async()=>{try{await api('agentExecutable',{hostId,agent:a.id,path:''});refresh()}catch(e){setError(workspaceError(e))}}}>{uiText('useDetectedPath')}</button></form>}
 {log!==null&&<div className="am-log"><header>{names[a.id]}<button type="button" className="settings-button" onClick={logs}>{uiText('refresh')}</button><button type="button" className="settings-button" onClick={()=>setLog(null)}>{uiText('collapsePanel')}</button></header><pre tabIndex={0}>{log||'…'}</pre></div>}
 </div>;
}
type Account={id:string;preferred?:boolean;connection_id?:string;is_default:boolean;name:string;native:{ready:boolean;error?:string;plan?:string;email?:string};login?:string|null};
export function SubscriptionAccounts({api,hostId,onChange,markDirty,provider,enabled=true,detection=0}:{enabled?:boolean;detection?:number;api:WorkspaceApi;hostId:string;onChange:()=>void;markDirty:(id:string,v:boolean)=>void;provider:ModelProvider}){
 const [accounts,setAccounts]=useState<Account[]>([]),[auto,setAuto]=useState(false),[expanded,setExpanded]=useState(true),[error,setError]=useState(''),[editing,setEditing]=useState<string|null>(null),[removing,setRemoving]=useState<string|null>(null),[name,setName]=useState(''),[revision,setRevision]=useState(0);
 const [pendingChange,setPendingChange]=useState<'account'|'policy'>();
 const busy=!!pendingChange;
 const agent=provider.native_agent!,title=provider.name,source=provider.source!;

 const adding=editing==='new';
 const original=accounts.find(a=>a.id===editing)?.name??'';
 useEffect(()=>{markDirty('account-'+source,editing!==null&&name!==original);return()=>markDirty('account-'+source,false)},[editing,name,original,markDirty,source]);
 const signedIn=accounts.some(a=>a.native.ready);
 const usage=useProviderUsage(api,hostId,source,enabled&&signedIn);
 const reloadUsage=usage.reload;
 const pendingIds=useRef(new Set<string>());
 useEffect(()=>{
  if(!enabled)return;
  let active=true,timer:ReturnType<typeof setTimeout>;
  async function read(){
   try{
    const {accounts:rows}=await api<{accounts:Account[]}>('subscriptionAccounts',{hostId,source,refresh:!!(revision||detection||pendingIds.current.size)});
    if(!active)return;
    if(rows.some(a=>a.native.ready&&pendingIds.current.has(a.id)))reloadUsage();
    pendingIds.current=new Set(rows.filter(a=>!a.native.ready&&a.login==='pending').map(a=>a.id));
    setAccounts(rows);
    if(pendingIds.current.size)timer=setTimeout(read,2000);
   }catch(e){if(active)setError(workspaceError(e))}
  }
  void read();
  api<{auto_switch:boolean}>('subscriptionPolicy',{hostId,source}).then(r=>{if(active)setAuto(r.auto_switch)}).catch(e=>{if(active)setError(workspaceError(e))});
  return()=>{active=false;clearTimeout(timer)};
 },[api,hostId,source,revision,reloadUsage,enabled,detection]);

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
   setAccounts(next);
 }
 const group=React.useId();
 function finishEdit(focus=removing?'remove-'+removing:editing==='new'?'new':'edit-'+editing){
  setEditing(null);setRemoving(null);setName('');setError('');
  requestAnimationFrame(()=>document.getElementById(group+focus)?.focus());
 }
 function startEdit(account?:Account){
  setError('');setName(account?.name??'');setEditing(account?.id??'new');
 }
 function saveAlias(){
  void perform(async()=>{
   let alias=name.trim();
   if(adding){
    let n=accounts.length+1;
    while(accounts.some(a=>a.name===title+' '+n))n++;
    alias ||= title+' '+n;
    const {id}=await api<{id:string}>('addSubscriptionAccount',{hostId,source,name:alias});
    setAccounts(rows=>[...rows,{id,name:alias,is_default:false,native:{ready:false}}]);
   }else{
    await api('renameSubscriptionAccount',{hostId,source,id:editing,name:alias});
    setAccounts(rows=>rows.map(a=>a.id===editing?{...a,name:alias}:a));
   }
   finishEdit();onChange();
  });
 }
 function login(a:Account,cancel:boolean){
  void perform(async()=>{
   await api(cancel?'cancelSubscriptionLogin':'loginSubscriptionAccount',{hostId,source,id:a.id});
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
 const editor=<form className="am-add-account" aria-label={title+uiText('accountAlias')} onSubmit={e=>{e.preventDefault();saveAlias()}}>
  <label className="am-alias"><Tag size={15}/><input autoFocus name="name" autoComplete="off" aria-label={uiText('accountAliasLabel')} placeholder={adding?uiText('accountAliasOptional'):uiText('accountAliasLabel')} disabled={busy} value={name} onChange={e=>setName(e.target.value)}/></label>
  <div className="settings-row-actions"><button type="button" className="settings-button settings-cancel" disabled={busy} onClick={()=>finishEdit()}>{uiText('cancelEdit')}</button>
  <button type="submit" className="settings-button settings-primary" disabled={busy||(!adding&&(!name.trim()||name.trim()===original))}>{busy&&<LoaderCircle className="spin" size={14}/>}{adding?uiText('add'):uiText('save')}</button></div>
 </form>;
 const [dragged,setDragged]=useState(''),[over,setOver]=useState('');
 // Core always includes the default account. Ordering a partial list is rejected.
 const loading=!accounts.length&&!error;
 const locked=busy||loading||editing!==null||removing!==null;
 const only=accounts.length===1?accounts[0]:undefined;
 const signInOnly=only?.is_default&&!only.native.ready&&!only.native.error&&only.login!=='pending'&&only.login!=='failed';
 const multiple=accounts.length>1;
 return <div className="am-subscription">
  <header className="am-source-header">
   <button type="button" className="am-source-title" aria-expanded={signInOnly?undefined:expanded} disabled={signInOnly||locked} onClick={()=>setExpanded(v=>!v)}>
    <AgentIcon agent={agent} size={22}/><strong>{title}{uiText('plan')}</strong>
    {!signInOnly&&(expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>)}
   </button>
   {multiple&&<label className="am-switch">{uiText('autoSwitch')}
    <Switch.Root className="topic-switch" checked={auto} disabled={pendingChange==='account'}
      aria-busy={pendingChange==='policy'} readOnly={pendingChange==='policy'}
      onCheckedChange={value=>perform(async()=>{
        await api('saveSubscriptionPolicy',{hostId,source,auto_switch:value});
        setAuto(value);
      },'policy')}><Switch.Thumb/></Switch.Root>
   </label>}
   {signedIn&&<button type="button" className="am-icon am-refresh" disabled={usage.loading} aria-busy={usage.loading} aria-label={uiText('refreshQuota')} onClick={reloadUsage}><RefreshCw size={15} className={usage.loading?'spin':''}/></button>}
   {signInOnly&&<button type="button" className="settings-button" disabled={locked} onClick={()=>{setExpanded(true);login(only,false)}}>{uiText('signIn')}</button>}
   {!accounts.length&&error
     ?<button type="button" className="settings-button" onClick={()=>{setError('');setRevision(v=>v+1)}}>{uiText('retry')}</button>
     :<button type="button" className="settings-button am-add-button" disabled={locked} aria-busy={loading} id={group+'new'} aria-label={uiText('addAccount')} onClick={()=>{setExpanded(true);startEdit()}}>
       {loading?<LoaderCircle className="spin" size={15}/>:<Plus size={15}/>}<span>{uiText('addAccount')}</span>
     </button>}
  </header>
 {expanded&&<div ref={list} className="am-accounts" onKeyDown={e=>{if(e.key==='Escape'&&!e.nativeEvent.isComposing&&!busy&&(editing||removing)){e.stopPropagation();finishEdit()}}}>
  {adding&&editor}
  {!signInOnly&&accounts.map((a,index)=>{
   const pending=!a.native.ready&&a.login==='pending';
   const label=a.is_default?uiText('defaultAccount'):a.name;
   const quota=a.native.ready?usage.rows.find(r=>r.id===a.connection_id)?.quota:undefined;
   const email=a.native.ready&&(a.native.email||quota?.email);
   const plan=a.native.ready&&(a.native.plan||quota?.plan)?.replace(/^(ChatGPT|Claude) /i,'').replace(/[_-]/g,' ').replace(/\b[a-z]/g,c=>c.toUpperCase());
   const from=accounts.findIndex(row=>row.id===dragged);
   return <div key={a.id} className="am-account" data-signed={a.native.ready} data-drop={over===a.id&&dragged!==a.id?(from<index?'after':'before'):undefined}
    draggable={!locked&&accounts.length>1}
    onDragStart={e=>{e.dataTransfer.effectAllowed='move';e.dataTransfer.setData('text/plain',a.id);setDragged(a.id)}}
    onDragOver={e=>{if(dragged){e.preventDefault();setOver(a.id)}}}
    onDragEnd={()=>{setDragged('');setOver('')}}
    onDrop={e=>{if(from<0)return;e.preventDefault();setDragged('');setOver('');if(from!==index)void perform(()=>move(from,index-from,null))}}>
    {multiple&&<div className="am-order"><button type="button" disabled={locked||index===0} aria-label={uiText('moveUp',{value:a.name})} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,-1,button))}}><ChevronUp size={16}/></button><button type="button" disabled={locked||index===accounts.length-1} aria-label={uiText('moveDown',{value:a.name})} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,1,button))}}><ChevronDown size={16}/></button></div>}
    {editing===a.id?editor:<>
     <div className="am-identity"><div className="am-account-name"><strong>{label}</strong>
      {plan&&<span className="am-plan" data-tier={plan.split(' ')[0].toLowerCase()}>{plan}</span>}
      {a.preferred&&<small className="am-badge">{uiText('preferred')}</small>}
      </div>{email&&<span className="am-email" title={email}>{email}</span>}
     </div>
     <div className="am-account-auth">
      {removing===a.id?<div className="settings-row-actions">
       <button type="button" autoFocus className="settings-button settings-cancel" disabled={busy} onClick={()=>finishEdit()}>{uiText('cancelEdit')}</button>
       <button type="button" className="settings-button settings-destructive" disabled={busy} onClick={()=>remove(a.id)}>{uiText('delete')} · {label}</button>
      </div>:<div className="am-login">
       {!a.native.ready&&(pending||a.login==='failed')&&<span className="am-muted" role="status">{pending&&<LoaderCircle size={14} className="spin"/>}{pending?uiText('awaitingApproval'):uiText('loginFailed')}</span>}
       {!a.native.ready&&<button type="button" className="settings-button" disabled={locked} onClick={()=>login(a,pending)}>{pending?uiText('cancelSignIn'):uiText('signIn')}</button>}
       {!a.is_default&&<button type="button" className="am-icon" aria-label={uiText('editAlias')+' · '+label} disabled={locked} id={group+'edit-'+a.id} onClick={()=>startEdit(a)}><Pencil size={14}/></button>}
       {!a.is_default&&<button type="button" className="am-icon am-remove" aria-label={uiText('deleteAccount')+' · '+label} disabled={locked} id={group+'remove-'+a.id} onClick={()=>{setError('');setRemoving(a.id)}}><Trash2 size={17}/></button>}
      </div>}
      {a.native.error&&!pending&&<span className="settings-error">{a.native.error}</span>}
     </div>
     {a.native.ready&&<AccountQuota quota={quota} loading={usage.loading} failed={!!usage.error}/>}
    </>}
   </div>
  })}
 </div>}{error&&<p className="settings-error" role="alert">{error}</p>}</div>;
}
