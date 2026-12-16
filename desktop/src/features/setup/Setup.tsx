import {uiText} from '../../i18n';
import {DesktopDriver,GitUpdate} from '../settings/DeviceGit';
import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {type AgentInstallation as Agent,AgentUpdate,AgentInstall,InstallInfo,installDescription} from '../../ui/InstallInfo';
import React,{useCallback,useEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {ConnectorInstall,useConnectorInstallations} from '../settings/ConnectorInstall';
import {Checkbox} from '@base-ui/react/checkbox';
import {ArrowLeft,ArrowRight,Check,ExternalLink,GitBranch,Monitor,MousePointer2,Layers,RefreshCw,LoaderCircle} from 'lucide-react';
import {AgentIcon,agentNames} from '../topics/AgentPicker';
import {AccountQuota,NativeQuota,useProviderUsage} from '../settings/ProviderUsage';
import {SubscriptionAccounts} from '../settings/AgentModelsSettings';
import {ProvidersPage,type ModelProvider} from '../settings/ProvidersPage';
import {LanguageMap} from '../../ui/LanguageMap';
import {ThemeSwitch} from '../../ui/ThemeSwitch';
import {CalaWordmark} from '../../ui/CalaWordmark';
import {useAppearance} from '../../useAppearance';
import {workspaceApi} from '../../api/workspace';
import {setupStatus,setupAction,type SetupStatus} from '../../api/setup';
export type {SetupStatus} from '../../api/setup';
const agentName=(id:string)=>id==='claude'?'Claude Code':agentNames[id]||id;
const sources:Record<string,string>={codex:'OpenAI',claude:'Anthropic',opencode:'OpenCode',agy:'Google',pi:'Pi',dsh:'DeepSeek'};
const api=<T,>(action:string,args?:unknown)=>workspaceApi<T>(action,args);
const noChange=()=>{};
export function Setup({initial,complete}:{initial:SetupStatus;complete:()=>void}){
 const appearance=useAppearance(),{darkMode}=appearance;

 const {agents,setAgents,install,pollError}=useAgentOperations(api);
 const [step,setStep]=useState(0),[git,setGit]=useState<{installed:boolean;platform:string;version?:string}>(),[selected,setSelected]=useState<string[]>([]),[loading,setLoading]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(''),[native,setNative]=useState(initial);
 const installed=agents.filter(a=>a.installed);
 const usage=useProviderUsage(api,'','api',step===1&&installed.length>0);
 const apiSources=[...new Set(installed.flatMap(agent=>agent.api_sources??[]))];
 const [versionCheck,setVersionCheck]=useState(0);
 const [providers,setProviders]=useState<ModelProvider[]>([]);
 const title=useRef<HTMLHeadingElement>(null),alive=useRef(true),checking=useRef(false);
 useEffect(()=>{alive.current=true;return()=>{alive.current=false}},[]);
 useEffect(()=>{title.current?.focus();setNotice('')},[step]);
 const inspect=useCallback(async(refresh=false)=>{
  if(checking.current)return;checking.current=true;
  setLoading(true);setError('');
  try{
   {const [g,a,p]=await Promise.allSettled([api<{installed:boolean;platform:string;version?:string}>('gitStatus'),api<{agents:Agent[]}>('agentInstallations',{refresh}),api<{providers:ModelProvider[]}>('providers')]);if(alive.current){if(g.status==='fulfilled')setGit(g.value);if(a.status==='fulfilled'){setAgents(a.value.agents);if(refresh)setVersionCheck(n=>n+1)}if(p.status==='fulfilled')setProviders(p.value.providers);const failed=[g,a,p].find(r=>r.status==='rejected');if(failed?.status==='rejected')setError(String(failed.reason));}}
   const s=await setupStatus();if(alive.current)setNative(s);
  }catch(e){if(alive.current)setError(String(e))}finally{checking.current=false;if(alive.current)setLoading(false)}
 },[initial.local]);
 useEffect(()=>{void inspect()},[inspect]);
 useEffect(()=>{const refresh=()=>void inspect();window.addEventListener('focus',refresh);return()=>window.removeEventListener('focus',refresh)},[inspect]);
 async function act(action:string){
  setError('');setNotice('');
  setBusy(action);
  try{await setupAction(action);if(alive.current){await inspect();if(action==='install-git'||action==='grant')setNotice(uiText('finishSystemSetup'));}}
  catch(e){if(alive.current)setError(String(e))}finally{if(alive.current)setBusy('')}
 }
 const pending=agents.filter(a=>selected.includes(a.id)&&!a.installed&&a.installable&&a.operation?.status!=='running');
 const [tab,setTab]=useState(0);
 const tabs=[uiText('agentLabel'),uiText('tools'),uiText('connectors')];
 const connectors=useConnectorInstallations(api,versionCheck);
 const steps=[uiText('setupEnvironment'),uiText('accountsAPI'),...(native.systemActions?[uiText('desktopPermissions')]:[])];
 function move(direction:1|-1){
  const next=tab+direction;
  if(step===0&&next>=0&&next<tabs.length){setTab(next);return}
  if(step===1&&direction===-1)setTab(tabs.length-1);
  if(step+direction===steps.length)void finish();
  else setStep(step+direction);
 }
 const link=(url:string,label:string)=><a href={url} target="_blank" rel="noreferrer">{label}<ExternalLink size={12}/></a>;
 async function finish(){setBusy('complete');try{await setupAction('complete');complete()}catch(e){setError(String(e));setBusy('')}}
 return <main className="setup-page" data-theme={darkMode?'dark':'light'}>
  <div className="setup-layout">
   <aside className="setup-aside">
    <div className="setup-brand"><CalaWordmark/><p>{uiText('setUpYourWorkspace')}</p></div>
    <nav className="setup-steps" aria-label={uiText('setupProgress')}>{steps.map((label,i)=><button key={label} type="button" aria-current={step===i?'step':undefined} onClick={()=>setStep(i)}><span className="setup-step-number">{step>i?<Check size={15}/>:i+1}</span><span>{label}{i===2&&<small>{uiText('optional')}</small>}</span></button>)}</nav>
    <div className="setup-aside-footer"><ThemeSwitch appearance={appearance}/><LanguageMap appearance={appearance}/></div>
   </aside>
   <Tabs.Root render={<section/>} className="setup-main" aria-labelledby="setup-title" value={tab} onValueChange={value=>setTab(Number(value))}>
    <header>
     <h1 className={step===0?'sr-only':undefined} id="setup-title" ref={title} tabIndex={-1}>{steps[step]}</h1>
     {step===0&&<Tabs.List className="setup-tabs" aria-label={steps[0]}>
       {tabs.map((label,index)=><Tabs.Tab key={index} value={index}>{label}{index===2&&<small>{uiText('optional')}</small>}</Tabs.Tab>)}
       <Tabs.Indicator/>
     </Tabs.List>}{step!==1&&<button className="setup-icon-button" disabled={loading} onClick={()=>void inspect(true)} aria-label={uiText('checkAgain')} title={uiText('checkAgain')}><RefreshCw size={17} className={loading?'setup-spin':''}/></button>}</header>
    <div className="setup-content">
    {step===0?<>
     <Tabs.Panel value={0} keepMounted>
     <div className="setup-agent-list">
     {agents.map(a=><div className="setup-agent" key={a.id}><div className="setup-row">
      <div className="setup-check-slot">{!a.installed&&a.installable&&<Checkbox.Root className="setup-checkbox" checked={selected.includes(a.id)} disabled={a.operation?.status==='running'} onCheckedChange={checked=>setSelected(ids=>checked?[...ids,a.id]:ids.filter(id=>id!==a.id))} aria-label={uiText('select')+(agentNames[a.id]||a.id)}><Checkbox.Indicator><Check size={12}/></Checkbox.Indicator></Checkbox.Root>}</div>
      {hasComponentGroup(a)?<AgentComponentGroup api={api} revision={versionCheck} agent={a} agentName={agentName(a.id)} button="setup-button" onAction={(id,update)=>void install(a.id,update,id)}>
        <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span>
        <strong>{agentName(a.id)}</strong>
      </AgentComponentGroup>:<>
      <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span><div className="setup-name"><strong>{agentName(a.id)}</strong><small>{installDescription(a)||link(a.guide_url,sources[a.id]||a.id)}</small></div>
      {a.installed
        ? <AgentUpdate api={api} revision={versionCheck} agent={a} className="setup-button" onUpdate={()=>void install(a.id,true)}/>
        : <span className="install-actions"><AgentInstall agent={a} className="setup-button" checking={loading} refresh={()=>void inspect(true)} install={()=>void install(a.id)}/></span>}
      </>}
     </div>{a.operation?.error&&<p className="setup-row-error">{a.operation.error}</p>}</div>)}
     {loading&&!agents.length&&<p role="status">{uiText('checkingLocalTools')}</p>}
     </div>
     </Tabs.Panel>
     <Tabs.Panel value={1} keepMounted>
     <div className="setup-row setup-tool">
       <span className="setup-check-slot"/><span className="setup-tool-icon"><GitBranch size={22}/></span>
       <div className="setup-name"><strong>Git</strong><small>{uiText('versionControl')}</small></div>
       {git?.installed&&<GitUpdate key={versionCheck} api={api} current={git.version} className="setup-button"/>}
       {git&&!git.installed&&<span className="install-actions">{native.systemActions&&native.local?<button className="setup-button" disabled={!!busy} onClick={()=>void act('install-git')}>{uiText('install')}<ExternalLink size={13}/></button>:link('https://git-scm.com/install/',uiText('install'))}<InstallInfo>{native.systemActions&&native.local&&native.platform==='darwin'?<>{uiText('installGitThroughAppleCommandLineTools')}<code>xcode-select --install</code></>:uiText('openTheOfficialGitInstallationGuide')}</InstallInfo></span>}</div>
     {native.systemActions&&native.local&&native.platform==='darwin'&&<DesktopDriver revision={versionCheck} setup onInstalled={()=>setNative(s=>({...s,driver:true}))}/>}
     </Tabs.Panel>
     <Tabs.Panel value={2} keepMounted>
       <ConnectorInstall service="feishu" state={connectors} setup/>
       <ConnectorInstall service="slack" state={connectors} setup/>
     </Tabs.Panel>
    </>:step===2?<>
     <div className="setup-permission-intro"><Monitor size={22}/><span>{uiText('letAgentsSeeYourScreenAndUse')}</span></div>
     {[...(native.driver?[{id:'grant',label:'cua-driver',icon:<Layers size={21}/>,status:uiText('desktopControl'),action:uiText('configurePermissions')}]:[]),{id:'screen',label:uiText('screenRecording'),icon:<Monitor size={21}/>,status:uiText('checkInSystemSettings'),action:uiText('openSettings')},{id:'accessibility',label:uiText('accessibility'),icon:<MousePointer2 size={21}/>,status:uiText('checkInSystemSettings'),action:uiText('openSettings')}].map(row=><div className="setup-row setup-permission" key={row.id}><span className="setup-tool-icon">{row.icon}</span><div className="setup-name"><strong>{row.label}</strong><small>{row.status}</small></div><button className="setup-button" disabled={!!busy||native.platform!=='darwin'} onClick={()=>void act(row.id)}>{busy===row.id?<LoaderCircle size={14} className="setup-spin"/>:null}{busy===row.id?uiText('working'):row.action}</button></div>)}
     {native.platform!=='darwin'&&<p>{uiText('workspaceAvailable')}</p>}
    </>:null}
    <div className="setup-providers" hidden={step!==1}>{installed.map(agent=>{
      const plan=providers.find(p=>p.native_agent===agent.id&&p.source);
      if(plan)return <SubscriptionAccounts enabled={step===1} key={plan.id} api={api} hostId="" onChange={noChange} markDirty={noChange} provider={plan}/>;
      const native=providers.find(p=>p.builtin&&p.agents.includes(agent.id));
      return native?.actions.includes('login')&&<NativeAccount key={native.id} agent={agent.id} provider={native.id} hasQuota={!!agent.native_quota} enabled={step===1}/>;
    })}
    {apiSources.length>0&&<ProvidersPage sources={apiSources} usage={usage} api={api} hostId=""/>}
    {!loading&&!installed.length&&!error&&<button className="setup-back" onClick={()=>{setTab(0);setStep(0)}}><ArrowLeft size={15}/>{uiText('installAnAgent')}</button>}</div>
    {(error||pollError)&&<div className="setup-error" role="alert">{error||pollError}<button onClick={()=>void inspect(true)}>{uiText('checkAgain')}</button></div>}
    {notice&&<p className="setup-notice" role="status">{notice}</p>}
    </div>
    <footer>
     {(step>0||tab>0)&&<button className="setup-back" onClick={()=>move(-1)}><ArrowLeft size={15}/>{uiText('previousStep')}</button>}
     {step===0&&tab===0&&pending.length>0&&<span className="install-actions"><button className="setup-button" onClick={()=>{void Promise.allSettled(pending.map(a=>install(a.id)));setSelected([])}}>{uiText('installSelected')} ({pending.length})</button><InstallInfo>{pending.map(agent=><code key={agent.id}>{agent.install_command||agent.id}</code>)}</InstallInfo></span>}
     <button className="setup-primary" disabled={busy==='complete'} onClick={()=>move(1)}>{step<steps.length-1?uiText('continue'):uiText('enterWorkspace')}<ArrowRight size={16}/></button>
    </footer>
   </Tabs.Root>
  </div>
 </main>;
}

function NativeAccount({agent,provider,hasQuota,enabled}:{agent:string;provider:string;hasQuota:boolean;enabled:boolean}){
 const usage=useProviderUsage(api,'',provider,enabled&&hasQuota);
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
   const result=await api<{interactive_command?:string}>('loginProvider',{id:provider});
   refreshOnReturn.current=hasQuota;
   const command=result.interactive_command;
   setFeedback(command?uiText('inTheTerminalEnter')+command:uiText('terminalOpened'));
  }catch(e){setError(String(e))}finally{setOpening(false)}
 }
 return <div className="am-subscription setup-native">
  <header className="am-source-header">
   <span className="am-source-title"><AgentIcon agent={agent} size={22}/><strong>{agentName(agent)}</strong></span>
   {feedback&&<span className="am-muted" role="status">{feedback}</span>}
   {hasQuota&&quota?.status!=='unsupported'&&<button className="am-icon am-refresh" disabled={usage.loading} aria-busy={usage.loading} aria-label={uiText('refreshQuota')} onClick={usage.reload}><RefreshCw size={15} className={usage.loading?'setup-spin':''}/></button>}
   <button type="button" className="settings-button" disabled={opening} onClick={configure}>
    {opening?<LoaderCircle className="setup-spin" size={15}/>:<ExternalLink size={15}/>}{uiText('setUpAccount')}
   </button>
  </header>
  {error&&<div className="setup-error" role="alert">{error}</div>}
  {hasQuota&&quota?.status!=='unsupported'&&(quota?.windows.length?<>
    <div className="am-native-account"><strong>{uiText('defaultAccount')}</strong>{quota.email&&<span title={quota.email} className="am-email">{quota.email}</span>}</div>
    <NativeQuota quota={quota} loading={usage.loading}/>
  </>:<div className="am-native-account"><AccountQuota loading={usage.loading} failed={!!usage.error||quota?.status==='unavailable'}/></div>)}
 </div>;
}
