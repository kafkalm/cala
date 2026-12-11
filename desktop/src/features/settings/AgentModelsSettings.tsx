import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {type AgentInstallation as Installation,AgentUpdate,AgentInstallInfo,installDescription} from '../../ui/InstallInfo';
import React,{useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react';
import {mobileDeviceToken} from '../../api/mobileHost';
import {Dialog} from '@base-ui/react/dialog';
import {Switch} from '@base-ui/react/switch';
import {ArrowDown,ArrowUp,ChevronDown,ChevronRight,ExternalLink,Layers,LoaderCircle,Monitor,Plus,RefreshCw} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentIcon,AgentPicker,agentNames,type AgentSelection,type WorkspaceApi} from '../topics/AgentPicker';
import {ProvidersPage,type ModelProvider} from './ProvidersPage';

type Selection={provider_id:string;model?:string;reasoning_effort?:string};
type Peer={host_id:string;name:string;state:string};
const names:Record<string,string>={...agentNames,claude:'Claude Code',dsh:'DSH'};
export function AgentModelsSettings({api,zh}:{api:WorkspaceApi;zh:boolean}){
 const [hostId,setHostId]=useState(''),[peers,setPeers]=useState<Peer[]>([]),[peerError,setPeerError]=useState(''),[pending,setPending]=useState<string|null>(null);
 const dirty=useRef(new Set<string>());
 const markDirty=useCallback((id:string,value:boolean)=>{if(value)dirty.current.add(id);else dirty.current.delete(id)},[]);
 useEffect(()=>{if(mobileDeviceToken())return;let active=true;const read=()=>api<{peers:Peer[]}>('peers').then(r=>{if(active){setPeers(r.peers);setPeerError('')}}).catch(e=>{if(active)setPeerError(String(e))});void read();const timer=setInterval(read,15000);return()=>{active=false;clearInterval(timer)}},[api]);
 const online=!hostId||peers.some(p=>p.host_id===hostId&&p.state==='online');
 function switchHost(id:string){if(dirty.current.size){setPending(id);return}setHostId(id)}
 return <div className="settings-page-content agent-models-page"><header className="settings-page-heading"><h1>{zh?'Agent 与模型':'Agents & models'}</h1>{!mobileDeviceToken()&&<ChoicePicker label={zh?'执行设备':'Execution device'} hideLabel value={hostId} onChange={switchHost} items={[{value:'',label:zh?'这台设备':'This device',icon:<Monitor size={16}/>},...peers.map(p=>({value:p.host_id,label:p.name+(p.state==='online'?'':zh?' · 离线':' · Offline'),icon:<Monitor size={16}/>}))]}/>}</header>
 {peerError&&<p className="settings-error" role="alert">{peerError}</p>}
 {online?<DeviceModels key={hostId} {...{api,hostId,zh,markDirty}}/>:<div className="settings-empty" role="status">{zh?'设备离线':'Device offline'}</div>}
 <Dialog.Root open={pending!==null} onOpenChange={open=>{if(!open)setPending(null)}}><Dialog.Portal container={document.querySelector('.workspace-app')}><Dialog.Backdrop className="am-backdrop"/><Dialog.Popup className="am-confirm"><Dialog.Title>{zh?'放弃未保存的修改？':'Discard unsaved changes?'}</Dialog.Title><div className="settings-row-actions"><Dialog.Close className="settings-button">{zh?'继续编辑':'Keep editing'}</Dialog.Close><button type="button" className="settings-button settings-primary" onClick={()=>{dirty.current.clear();setHostId(pending!);setPending(null)}}>{zh?'放弃并切换':'Discard & switch'}</button></div></Dialog.Popup></Dialog.Portal></Dialog.Root>
 </div>;
}
function DeviceModels({api,hostId,zh,markDirty}:{api:WorkspaceApi;hostId:string;zh:boolean;markDirty:(id:string,value:boolean)=>void}){
 const {agents,setAgents,install,pollError}=useAgentOperations(api,hostId);
 const [providers,setProviders]=useState<ModelProvider[]>([]),[defaults,setDefaults]=useState<Record<string,Selection|null>>({}),[loading,setLoading]=useState(true),[error,setError]=useState(''),[revision,setRevision]=useState(0);
 const markApiDirty=useCallback((value:boolean)=>markDirty('api-source',value),[markDirty]);
 const refresh=useCallback(()=>setRevision(v=>v+1),[]);
 useEffect(()=>{let active=true;setLoading(true);setError('');Promise.all([api<{agents:Installation[]}>('agentInstallations',{hostId}),api<{providers:ModelProvider[]}>('providers',{hostId}),Promise.all(Object.keys(names).map(async agent=>{const r=await api<{selection:Selection|null}>('agentDefault',{hostId,agent});return [agent,r.selection] as const}))]).then(([a,p,d])=>{if(active){setAgents(a.agents);setProviders(p.providers);setDefaults(Object.fromEntries(d))}}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,revision]);
 const componentGroup=(a:Installation)=>hasComponentGroup(a)?<AgentComponentGroup api={api} hostId={hostId} agent={a} revision={revision} zh={zh} agentName={names[a.id]||a.id} button="settings-button" onAction={(id,update)=>void install(a.id,update,id)}>
   <span>{zh?'版本与安装':'Versions & installation'}</span>
 </AgentComponentGroup>:null;
 const manage=()=>document.getElementById('model-sources')?.scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth',block:'start'});
 return <><section className="am-panel"><header className="am-section-title"><h2><Layers size={20}/>Agents</h2><button type="button" className="settings-button" disabled={loading} onClick={refresh}><RefreshCw size={14}/>{zh?'重新检测':'Detect again'}</button></header>
 {loading&&!agents.length?<p role="status" className="am-state">{zh?'正在检测…':'Detecting…'}</p>:<>
 <div className="am-column-head"><strong>{zh?'已安装':'Installed'}</strong><span>{zh?'模型来源':'Model source'}</span><span>{zh?'默认模型':'Default model'}</span></div>
 {!agents.some(a=>a.installed)&&!loading&&!error&&<p className="am-state">{zh?'未检测到已安装的 Agent':'No installed agents detected'}</p>}
 {agents.filter(a=>a.installed).map(a=><AgentRow key={a.id} installation={a} components={componentGroup(a)} revision={revision} update={()=>void install(a.id,true)} selection={defaults[a.id]} {...{api,hostId,zh,providers,markDirty,manage}} onSaved={s=>setDefaults(d=>({...d,[a.id]:s}))}/>)}
 {agents.some(a=>!a.installed)&&<><h3 className="am-available-title">{zh?'可安装':'Available to install'}</h3>{agents.filter(a=>!a.installed).map(a=><InstallRow key={a.id} {...{api,hostId,zh}} agent={a} components={componentGroup(a)} install={()=>install(a.id)} refresh={refresh}/>)}</>}
 </>}{(error||pollError)&&<p className="settings-error" role="alert">{error||pollError}</p>}
 </section><section id="model-sources" className="am-panel"><header className="am-section-title"><h2><Layers size={20}/>{zh?'模型来源':'Model sources'}</h2></header>{providers.filter(p=>p.native_agent&&p.source).map(provider=><SubscriptionAccounts key={provider.id} {...{api,hostId,zh,defaults,markDirty,provider}} onChange={refresh}/>)}<ProvidersPage {...{api,hostId,zh}} apiOnly onChanged={refresh} onDirty={markApiDirty}/></section></>;
}
function AgentRow({installation:a,components,revision,update,selection,api,hostId,zh,providers,markDirty,onSaved,manage}:{installation:Installation;components:React.ReactNode;revision:number;update:()=>void;selection?:Selection|null;api:WorkspaceApi;hostId:string;zh:boolean;providers:ModelProvider[];markDirty:(id:string,value:boolean)=>void;onSaved:(s:Selection|null)=>void;manage:()=>void}){
 const native=providers.find(p=>p.native_agent===a.id)?.id||'native-'+a.id;
 const effective=selection?{...selection,provider_id:selection.provider_id==='native-'+a.id?native:selection.provider_id}:null;
 const saved:AgentSelection={agent:a.id,...(effective||{provider_id:native})};
 const [draft,setDraft]=useState(saved),[expanded,setExpanded]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState(''),[path,setPath]=useState(a.path||'');
 const [savedPath,setSavedPath]=useState(a.path||'');
 const dirty=JSON.stringify(draft)!==JSON.stringify(saved)||path!==savedPath;
 useEffect(()=>{markDirty(a.id,dirty);return()=>markDirty(a.id,false)},[dirty,a.id,markDirty]);
 useEffect(()=>{if(!dirty)setDraft({agent:a.id,...(effective||{provider_id:native})})},[JSON.stringify(selection),a.id,native]);
 const sources=providers.filter(p=>p.kind==='api'||p.native_agent).filter(p=>p.agents.includes(a.id));
 function change(v:AgentSelection){setDraft(v);setExpanded(true);setNotice('')}
 async function chooseSource(id:string){
  const previous=draft;change({...draft,provider_id:id,model:undefined,reasoning_effort:undefined});
  if(!previous.model)return;
  setBusy(true);setError('');try{const catalog=await api<{models:{id:string;reasoning_efforts?:string[]}[]}>('models',{hostId,agent:a.id,provider_id:id});const same=catalog.models.find(m=>m.id===previous.model);if(same)setDraft({...previous,provider_id:id,reasoning_effort:same.reasoning_efforts?.includes(previous.reasoning_effort||'')?previous.reasoning_effort:undefined})}catch(e){setError(String(e))}finally{setBusy(false)}
 }
 async function save(e:React.FormEvent){e.preventDefault();setBusy(true);setError('');try{const {agent,...s}=draft;const own=s.provider_id?.startsWith('native-')&&!s.model;const r=await api<{selection:Selection|null}>(own?'resetAgentDefault':'saveAgentDefault',{hostId,agent,...s});setDraft({agent:a.id,...(r.selection||{provider_id:native})});onSaved(r.selection);setNotice(zh?'已保存':'Saved')}catch(e){setError(String(e))}finally{setBusy(false)}}
 return <form className="am-agent" data-expanded={expanded} aria-label={names[a.id]} onSubmit={save}><div className="am-agent-grid"><button type="button" className="am-agent-name" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}><AgentIcon agent={a.id} size={24}/><strong>{names[a.id]}</strong>{expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>}</button><ChoicePicker label={zh?'模型来源':'Model source'} hideLabel value={draft.provider_id||native} disabled={busy} onChange={id=>void chooseSource(id)} items={[...(native.startsWith('native-')?[{value:native,label:zh?'CLI 配置':'CLI configuration'}]:[]),...sources.map(p=>({value:p.id,label:p.native_agent?p.name+(zh?' 订阅':' plan'):p.name}))]} action={{label:zh?'管理模型来源':'Manage sources',onClick:manage}}/>
 <div className="am-model">{draft.provider_id?.startsWith('native-')&&!draft.model?<span className="am-muted">—</span>:<AgentPicker value={draft} onChange={change} {...{api,hostId}} locale={zh?'zh-CN':'en'} agents={[a.id]} label={zh?'默认模型':'Default model'} hideAccess chooseProvider={false} disabled={busy}/>}</div></div>
 <div className="am-version-status">{components||<AgentUpdate api={api} hostId={hostId} revision={revision} agent={a} zh={zh} className="settings-button" onUpdate={update}/>}</div>
 {a.operation?.error&&<p className="settings-error" role="alert">{a.operation.error}</p>}
 {expanded&&<div className="am-agent-details"><div className="am-detail-line"><span className="am-muted">{a.version||'—'}</span><code title={a.path}>{a.path}</code></div><label className="settings-field">{zh?'可执行文件路径':'Executable path'}<input name="executable" spellCheck={false} value={path} onChange={e=>setPath(e.target.value)}/></label>{path!==savedPath&&<button type="button" className="settings-button" onClick={async()=>{setBusy(true);setError('');try{await api('agentExecutable',{hostId,agent:a.id,path});setSavedPath(path);setNotice(zh?'路径已保存，重新检测后生效':'Path saved; detect again to refresh')}catch(e){setError(String(e))}finally{setBusy(false)}}}>{zh?'保存路径':'Save path'}</button>}<footer><button type="button" className="settings-button" onClick={()=>{setDraft(saved);setPath(savedPath);setExpanded(false);setError('')}}>{zh?'取消':'Cancel'}</button><button type="submit" className="settings-button settings-primary" disabled={busy}>{zh?'保存默认':'Save default'}</button></footer></div>}
 {error&&<p className="settings-error" role="alert">{error}</p>}{notice&&<span className="am-state" role="status">{notice}</span>}
 </form>;
}
function InstallRow({agent:a,components,api,hostId,zh,install,refresh}:{agent:Installation;components:React.ReactNode;api:WorkspaceApi;hostId:string;zh:boolean;install:()=>void;refresh:()=>void}){
 const [log,setLog]=useState<string|null>(null),[error,setError]=useState(''),[path,setPath]=useState(''),[details,setDetails]=useState(false);
 const running=a.operation?.status==='running';
 async function logs(){try{setLog((await api<{log:string}>('agentInstallLog',{hostId,agent:a.id})).log)}catch(e){setError(String(e))}}
 return <div className="am-install"><div className="am-install-row"><button type="button" className="am-agent-name" onClick={()=>setDetails(v=>!v)} aria-expanded={details}><AgentIcon agent={a.id} size={24}/><strong>{names[a.id]}</strong></button>{!components&&<span className="am-muted" role="status">{running?<><LoaderCircle size={14} className="am-spin"/>{a.operation?.stage==='checking'?(zh?'正在检测…':'Checking…'):(zh?'正在安装…':'Installing…')}</>:a.error?(zh?'检测失败':'Detection failed'):a.operation?.status==='failed'?(zh?'安装失败':'Installation failed'):(a.id==='pi'&&a.version&&!a.path?'Pi '+a.version+' · '+installDescription(a,zh):(zh?'未安装':'Not installed'))}</span>}<div className="settings-row-actions">{a.operation&&<button type="button" className="settings-button" onClick={logs}>{zh?'查看日志':'View log'}</button>}{!components&&!running&&(a.installable?<button type="button" className="settings-button" onClick={install}>{a.operation?.status==='failed'?(zh?'重试':'Retry'):(zh?'安装':'Install')}</button>:<a className="settings-button" href={a.guide_url} target="_blank" rel="noreferrer">{zh?'安装指南':'Install guide'}<ExternalLink size={12}/></a>)}{!components&&!running&&<AgentInstallInfo agent={a} zh={zh}/>}</div></div>{components}
 {(a.error||a.operation?.error||error)&&<p className="settings-error" role="alert">{error||a.operation?.error||a.error}</p>}
 {details&&<form className="am-path-form" aria-label={zh?'设置可执行文件路径':'Set executable path'} onSubmit={async e=>{e.preventDefault();setError('');try{await api('agentExecutable',{hostId,agent:a.id,path});refresh()}catch(e){setError(String(e))}}}><label className="settings-field">{zh?'可执行文件路径':'Executable path'}<input name="path" required value={path} onChange={e=>setPath(e.target.value)} spellCheck={false}/></label><button className="settings-button" type="submit">{zh?'检测':'Detect'}</button><button type="button" className="settings-button" onClick={async()=>{try{await api('agentExecutable',{hostId,agent:a.id,path:''});refresh()}catch(e){setError(String(e))}}}>{zh?'恢复自动检测':'Use detected path'}</button></form>}
 {log!==null&&<div className="am-log"><header>{names[a.id]}<button type="button" className="settings-button" onClick={logs}>{zh?'刷新':'Refresh'}</button><button type="button" className="settings-button" onClick={()=>setLog(null)}>{zh?'收起':'Close'}</button></header><pre tabIndex={0}>{log||'…'}</pre></div>}
 </div>;
}
type Account={id:string;connection_id:string;is_default:boolean;name:string;native:{ready:boolean;error?:string};login?:string|null;gateway:{authorized?:boolean;login?:string|null}};
export function SubscriptionAccounts({api,hostId,zh,defaults,onChange,markDirty,provider}:{api:WorkspaceApi;hostId:string;zh:boolean;defaults:Record<string,Selection|null>;onChange:()=>void;markDirty:(id:string,v:boolean)=>void;provider:ModelProvider}){
 const [accounts,setAccounts]=useState<Account[]>([]),[auto,setAuto]=useState(false),[expanded,setExpanded]=useState(true),[error,setError]=useState(''),[busy,setBusy]=useState(false),[adding,setAdding]=useState(false),[name,setName]=useState(''),[revision,setRevision]=useState(0);
 const agent=provider.native_agent!,title=provider.name,source=provider.source!;
 useEffect(()=>{markDirty('new-account-'+source,adding&&!!name);return()=>markDirty('new-account-'+source,false)},[adding,name,markDirty,source]);
 useEffect(()=>{let active=true;let timer:ReturnType<typeof setTimeout>;async function read(){try{const [rows,policy]=await Promise.all([api<{accounts:Account[]}>('subscriptionAccounts',{hostId,source}),api<{auto_switch:boolean}>('subscriptionPolicy',{hostId,source})]);if(active){setAccounts(rows.accounts);setAuto(policy.auto_switch);setError('');if(rows.accounts.some(a=>a.login==='pending'||a.gateway.login==='pending'))timer=setTimeout(read,2000)}}catch(e){if(active)setError(String(e))}}void read();return()=>{active=false;clearTimeout(timer)}},[api,hostId,source,revision]);
 async function perform(fn:()=>Promise<unknown>){setBusy(true);setError('');try{await fn();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
 const movedButton=useRef<HTMLButtonElement|null>(null);
 useLayoutEffect(()=>{
   const button=movedButton.current;
   if(busy||!button)return;
   movedButton.current=null;
   if(document.activeElement!==document.body&&document.activeElement!==button)return;
   const target=button.disabled?button.parentElement?.querySelector<HTMLButtonElement>('button:not(:disabled)'):button;
   target?.focus();
 },[busy,accounts]);
 async function move(index:number,delta:number,button:HTMLButtonElement){
   const next=accounts.slice(),to=index+delta;
   [next[to],next[index]]=[next[index],next[to]];
   await api('reorderSubscriptionAccounts',{hostId,source,ids:next.map(a=>a.id)});
   movedButton.current=button;
   setAccounts(next);
 }
 return <div className="am-subscription"><header className="am-source-header"><button type="button" aria-expanded={expanded} onClick={()=>setExpanded(v=>!v)}><AgentIcon agent={agent} size={24}/><strong>{title}{zh?' 订阅':' plan'}</strong>{expanded?<ChevronDown size={14}/>:<ChevronRight size={14}/>}</button><span className="am-source-users">{Object.entries(defaults).filter(([id,v])=>v?.provider_id===provider.id||(!v&&id===agent)).map(([id])=>names[id]).join('、')}</span><label className="am-switch">{zh?'自动切换':'Auto switch'}<Switch.Root className="topic-switch" checked={auto} disabled={busy} onCheckedChange={value=>perform(async()=>{await api('saveSubscriptionPolicy',{hostId,source,auto_switch:value});setAuto(value)})}><Switch.Thumb/></Switch.Root></label></header>
 {expanded&&<div>{accounts.map((a,index)=><div key={a.id} className="am-account"><div className="am-order"><button type="button" disabled={busy||index===0} aria-label={zh?'上移 '+a.name:'Move up '+a.name} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,-1,button))}}><ArrowUp size={13}/></button><button type="button" disabled={busy||index===accounts.length-1} aria-label={zh?'下移 '+a.name:'Move down '+a.name} onClick={event=>{const button=event.currentTarget;void perform(()=>move(index,1,button))}}><ArrowDown size={13}/></button></div><div><strong>{a.is_default?(zh?'默认账号':'Default account'):a.name}</strong><small className="am-badge">{index===0?(zh?'首选':'Preferred'):(zh?'备用':'Backup')}</small></div><div className="am-account-auth">
 <div className="settings-row-actions"><span className="am-muted">{names[agent]} · {a.login==='pending'?(zh?'登录中…':'Signing in…'):a.native.ready?(zh?'已连接':'Connected'):a.login==='failed'?(zh?'登录失败':'Login failed'):(zh?'未登录':'Signed out')}</span>{!a.native.ready&&<button type="button" className="settings-button" disabled={busy||a.login==='pending'} onClick={()=>perform(()=>api('loginSubscriptionAccount',{hostId,source,id:a.id}))}>{zh?'登录':'Sign in'}</button>}</div>
 {provider.gateway_authorization&&!a.gateway.authorized&&<div className="settings-row-actions"><button type="button" className="settings-button" disabled={busy||a.gateway.login==='pending'} onClick={()=>perform(()=>api('authorizeSubscription',{hostId,id:a.connection_id}))}>{a.gateway.login==='pending'?(zh?'授权中…':'Authorizing…'):a.gateway.login==='failed'?(zh?'重试授权':'Retry authorization'):(zh?'授权':'Authorize')}</button></div>}
 {a.native.error&&<span className="settings-error">{a.native.error}</span>}</div></div>)}
 {adding?<form className="am-add-account" aria-label={title+(zh?' 添加账号':' add account')} onSubmit={e=>{e.preventDefault();void perform(async()=>{await api('addSubscriptionAccount',{hostId,source,name});setAdding(false);setName('');onChange()})}}><label className="settings-field">{zh?'账号名称':'Account name'}<input name="name" required autoFocus value={name} onChange={e=>setName(e.target.value)}/></label><button type="button" className="settings-button" onClick={()=>{setAdding(false);setName('')}}>{zh?'取消':'Cancel'}</button><button type="submit" disabled={busy} className="settings-button settings-primary">{zh?'添加':'Add'}</button></form>:<button type="button" className="am-add-button" onClick={()=>setAdding(true)}><Plus size={14}/>{zh?'添加账号':'Add account'}</button>}
 </div>}{error&&<p className="settings-error" role="alert">{error}</p>}</div>;
}
