import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {type AgentInstallation as Agent,AgentUpdate,AgentInstallInfo,InstallInfo,installDescription} from '../../ui/InstallInfo';
import {RemoteConnect} from '../settings/RemoteConnect';
import React,{useCallback,useEffect,useRef,useState} from 'react';
import {Checkbox} from '@base-ui/react/checkbox';
import {ArrowLeft,ArrowRight,Check,ExternalLink,GitBranch,Monitor,MousePointer2,Layers,RefreshCw,LoaderCircle} from 'lucide-react';
import {AgentIcon,agentNames} from '../topics/AgentPicker';
import {SubscriptionAccounts} from '../settings/AgentModelsSettings';
import {ProvidersPage,type ModelProvider} from '../settings/ProvidersPage';
import {LanguageMap} from '../../ui/LanguageMap';
import {setupText} from '../../i18n/setup';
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
const noDefaults={};
export function Setup({initial,complete}:{initial:SetupStatus;complete:()=>void}){
 const appearance=useAppearance(),{darkMode,locale}=appearance,zh=locale==='zh-CN';
 const t=(cn:string,en:string)=>setupText(locale,cn,en);
 const {agents,setAgents,install,pollError}=useAgentOperations(api);
 const [step,setStep]=useState(0),[git,setGit]=useState<{installed:boolean;platform:string}>(),[selected,setSelected]=useState<string[]>([]),[loading,setLoading]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(''),[native,setNative]=useState(initial);
 const [versionCheck,setVersionCheck]=useState(0);
 const [remote,setRemote]=useState(false);
 const [providers,setProviders]=useState<ModelProvider[]>([]);
 const title=useRef<HTMLHeadingElement>(null),alive=useRef(true),checking=useRef(false);
 useEffect(()=>{alive.current=true;return()=>{alive.current=false}},[]);
 useEffect(()=>{title.current?.focus();setNotice('')},[step]);
 const inspect=useCallback(async()=>{
  if(checking.current)return;checking.current=true;
  setLoading(true);setError('');
  try{
   {const [g,a,p]=await Promise.allSettled([api<{installed:boolean;platform:string}>('gitStatus'),api<{agents:Agent[]}>('agentInstallations'),api<{providers:ModelProvider[]}>('providers')]);if(alive.current){if(g.status==='fulfilled')setGit(g.value);if(a.status==='fulfilled')setAgents(a.value.agents);if(p.status==='fulfilled')setProviders(p.value.providers);const failed=[g,a,p].find(r=>r.status==='rejected');if(failed?.status==='rejected')setError(String(failed.reason));}}
   const s=await setupStatus();if(alive.current)setNative(s);
  }catch(e){if(alive.current)setError(String(e))}finally{checking.current=false;if(alive.current)setLoading(false)}
 },[initial.local]);
 useEffect(()=>{void inspect()},[inspect]);
 useEffect(()=>{const refresh=()=>void inspect();window.addEventListener('focus',refresh);return()=>window.removeEventListener('focus',refresh)},[inspect]);
 async function act(action:string){
  setError('');setNotice('');
  setBusy(action);
  try{await setupAction(action);if(alive.current){await inspect();if(action==='install-git'||action==='grant')setNotice(t('请在系统窗口完成操作，然后重新检测。','Finish in the system window, then check again.'));}}
  catch(e){if(alive.current)setError(String(e))}finally{if(alive.current)setBusy('')}
 }
 const pending=agents.filter(a=>selected.includes(a.id)&&!a.installed&&a.installable&&a.operation?.status!=='running');
 const steps=[t('工具与 Agent','Tools & agents'),t('模型来源','Model sources'),...(native.systemActions?[t('桌面权限','Desktop permissions')]:[])];
 const link=(url:string,label:string)=><a href={url} target="_blank" rel="noreferrer">{label}<ExternalLink size={12}/></a>;
 async function finish(){setBusy('complete');try{await setupAction('complete');complete()}catch(e){setError(String(e));setBusy('')}}
 return <main className="setup-page" data-theme={darkMode?'dark':'light'}>
  <div className="setup-layout" style={{backgroundImage:`url("${window.CalaSetupImage}")`}}>
   <aside className="setup-aside">
    <div className="setup-brand"><CalaWordmark/><p>{t('设置工作区','Set up your workspace')}</p></div>
    <nav className="setup-steps" aria-label={t('配置步骤','Setup progress')}>{steps.map((label,i)=><button key={label} type="button" aria-current={step===i?'step':undefined} onClick={()=>setStep(i)}><span className="setup-step-number">{step>i?<Check size={15}/>:i+1}</span><span>{label}{i===2&&<small>{t('可选','Optional')}</small>}</span></button>)}</nav>
    <div className="setup-aside-footer"><ThemeSwitch appearance={appearance}/><LanguageMap appearance={appearance}/></div>
   </aside>
   {remote&&<RemoteConnect api={api} zh={zh} close={()=>setRemote(false)} connected={()=>{}} openProject={async(host,project)=>{sessionStorage.setItem('cala.openRemoteProject',JSON.stringify({host,project}));await finish()}}/>}
   <section className="setup-main" aria-labelledby="setup-title">
    <header><div><h1 id="setup-title" ref={title} tabIndex={-1}>{steps[step]}</h1></div>{step!==1&&<button className="setup-icon-button" disabled={loading} onClick={()=>{setVersionCheck(n=>n+1);void inspect()}} aria-label={t('重新检测','Check again')} title={t('重新检测','Check again')}><RefreshCw size={17} className={loading?'setup-spin':''}/></button>}</header>
    <div className="setup-content">
    {step===0?<>
          <h2>Git</h2><div className="setup-row setup-git"><span className="setup-tool-icon"><GitBranch size={22}/></span><div className="setup-name"><strong>Git</strong><small>{git?.installed?t('版本控制已就绪','Version control ready'):t('版本控制','Version control')}</small></div><span className="setup-status" data-ready={git?.installed||undefined}>{git?.installed?<><Check size={13}/>{t('已安装','Installed')}</>:git?'':loading?t('检测中…','Checking…'):t('未知','Unknown')}</span>{git&&!git.installed&&<span className="install-actions">{native.systemActions&&native.local?<button className="setup-button" disabled={!!busy} onClick={()=>void act('install-git')}>{t('安装','Install')}<ExternalLink size={13}/></button>:link('https://git-scm.com/install/',t('安装','Install'))}<InstallInfo zh={zh}>{native.systemActions&&native.local&&native.platform==='darwin'?<>{t('通过 Apple Command Line Tools 安装 Git','Install Git through Apple Command Line Tools')}<code>xcode-select --install</code></>:t('打开 Git 官方安装指南。','Open the official Git installation guide.')}</InstallInfo></span>}</div>
     <div className="setup-section-heading"><h2>Agent</h2>{pending.length>0&&<span className="install-actions"><button className="setup-button" onClick={()=>{void Promise.allSettled(pending.map(a=>install(a.id)));setSelected([])}}>{t('安装所选','Install selected')} ({pending.length})</button><InstallInfo zh={zh}>{pending.map(agent=><code key={agent.id}>{agent.install_command||agent.id}</code>)}</InstallInfo></span>}</div>
     <div className="setup-agent-list">
     {agents.map(a=><div className="setup-agent" key={a.id}><div className="setup-row">
      <div className="setup-check-slot">{!a.installed&&a.installable&&<Checkbox.Root className="setup-checkbox" checked={selected.includes(a.id)} disabled={a.operation?.status==='running'} onCheckedChange={checked=>setSelected(ids=>checked?[...ids,a.id]:ids.filter(id=>id!==a.id))} aria-label={t('选择安装 ','Select ')+(agentNames[a.id]||a.id)}><Checkbox.Indicator><Check size={12}/></Checkbox.Indicator></Checkbox.Root>}</div>
      {hasComponentGroup(a)?<AgentComponentGroup api={api} revision={versionCheck} agent={a} zh={zh} agentName={agentName(a.id)} button="setup-button" onAction={(id,update)=>void install(a.id,update,id)}>
        <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span>
        <strong>{agentName(a.id)}{a.version?' '+a.version:''}</strong>
      </AgentComponentGroup>:<>
      <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span><div className="setup-name"><strong>{agentName(a.id)}{a.version?' '+a.version:''}</strong><small>{installDescription(a,zh)||link(a.guide_url,sources[a.id]||a.id)}</small></div>
      <span className="setup-status" data-ready={a.installed&&a.operation?.status!=='running'||undefined}>{a.operation?.status==='running'&&!a.installed?<><LoaderCircle className="setup-spin" size={13}/>{t('安装中','Installing')}</>:a.installed?<><Check size={13}/>{t('已安装','Installed')}</>:null}</span>
      {a.installed?<AgentUpdate api={api} revision={versionCheck} agent={a} zh={zh} className="setup-button" onUpdate={()=>void install(a.id,a.installed)}/>:a.operation?.status==='running'?null:<span className="install-actions">{a.installable?<button className="setup-button" disabled={a.operation?.status==='running'} onClick={()=>void install(a.id,a.installed)}>{a.operation?.status==='failed'?t('重试','Retry'):t('安装','Install')}</button>:<span className="setup-link-action">{link(a.guide_url,t('安装指南','Install guide'))}</span>}<AgentInstallInfo agent={a} zh={zh}/></span>}
      </>}
     </div>{a.operation?.error&&<p className="setup-row-error">{a.operation.error}</p>}</div>)}
     {loading&&!agents.length&&<p role="status">{t('正在检测本机工具…','Checking local tools…')}</p>}
     </div>
    </>:step===2?<>
     <div className="setup-permission-intro"><Monitor size={22}/><span>{t('让 Agent 查看屏幕、操作应用','Let agents see your screen and use apps')}</span></div>
     {[{id:'install-driver',label:t('桌面操作组件','Desktop component'),icon:<Layers size={21}/>,status:native.driver?t('已安装','Installed'):t('未安装','Not installed'),action:native.driver?t('配置权限','Configure'):t('安装','Install')},{id:'screen',label:t('屏幕录制','Screen recording'),icon:<Monitor size={21}/>,status:t('在系统设置中查看','Check in system settings'),action:t('打开设置','Open settings')},{id:'accessibility',label:t('辅助功能','Accessibility'),icon:<MousePointer2 size={21}/>,status:t('在系统设置中查看','Check in system settings'),action:t('打开设置','Open settings')}].map(row=><div className="setup-row setup-permission" key={row.id}><span className="setup-tool-icon">{row.icon}</span><div className="setup-name"><strong>{row.label}</strong><small>{row.status}</small></div><button className="setup-button" disabled={!!busy||native.platform!=='darwin'} onClick={()=>void act(row.id==='install-driver'&&native.driver?'grant':row.id)}>{busy===row.id?<LoaderCircle size={14} className="setup-spin"/>:null}{busy===row.id?t('处理中…','Working…'):row.action}</button>{row.id==='install-driver'&&!native.driver&&<InstallInfo zh={zh}>{t('运行官方安装程序，安装 cua-driver 以操作桌面。','Run the official installer for cua-driver to control the desktop.')}</InstallInfo>}</div>)}
     {native.platform!=='darwin'&&<p>{t('当前平台可直接进入工作区。','You can enter the workspace on this platform.')}</p>}
    </>:null}
    <div className="setup-providers" hidden={step!==1}>{providers.filter(p=>p.native_agent&&p.source).map(provider=><SubscriptionAccounts key={provider.id} api={api} hostId="" zh={zh} defaults={noDefaults} onChange={noChange} markDirty={noChange} provider={provider}/>)}<ProvidersPage api={api} hostId="" zh={zh} apiOnly/></div>
    {(error||pollError)&&<div className="setup-error" role="alert">{error||pollError}<button onClick={()=>void inspect()}>{t('重新检测','Check again')}</button></div>}
    {notice&&<p className="setup-notice" role="status">{notice}</p>}
    </div>
    <footer>{step>0?<button className="setup-back" onClick={()=>setStep(step-1)}><ArrowLeft size={15}/>{t('上一步','Back')}</button>:native.systemActions&&<button className="setup-back" onClick={()=>setRemote(true)}><Monitor size={15}/>{t('连接远程电脑','Connect a remote computer')}</button>}<button className="setup-primary" disabled={busy==='complete'} onClick={()=>step<steps.length-1?setStep(step+1):void finish()}>{step<steps.length-1?t('继续','Continue'):t('进入工作区','Enter workspace')}<ArrowRight size={16}/></button></footer>
   </section>
  </div>
 </main>;
}
