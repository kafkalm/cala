import {uiText} from '../../i18n';
import {GitUpdate} from '../../shared/settings/DeviceGit';
import {useAgentOperations} from '../../ui/useAgentOperations';
import {AgentComponentGroup,hasComponentGroup} from '../../ui/AgentComponentGroup';
import {type AgentInstallation as Agent,AgentUpdate,AgentInstall,InstallInfo,installDescription} from '../../ui/InstallInfo';
import {useCallback,useEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {ConnectorInstall,useConnectorInstallations} from '../../shared/settings/ConnectorInstall';
import {Checkbox} from '@base-ui/react/checkbox';
import {ArrowLeft,ArrowRight,Check,ExternalLink,GitBranch,RefreshCw} from 'lucide-react';
import {AgentIcon,agentNames} from '../../shared/topics/AgentPicker';
import {useProviderUsage} from '../../shared/settings/ProviderUsage';
import {NativeAccount,SubscriptionAccounts} from '../../shared/settings/AgentModelsSettings';
import {ProvidersPage,type ModelProvider} from '../../shared/settings/ProvidersPage';
import {LanguageMap} from '../../ui/LanguageMap';
import {ThemeSwitch} from '../../ui/ThemeSwitch';
import CalaWordmark from '@assets/shared/brand/cala-wordmark.inline.svg';
import {useAppearance} from '../../useAppearance';
import {workspaceApi} from '../../api/workspace';
import {completeSetup} from '../../api/setup';
const agentName=(id:string)=>id==='claude'?'Claude Code':agentNames[id]||id;
const sources:Record<string,string>={codex:'OpenAI',claude:'Anthropic',opencode:'OpenCode',agy:'Google',pi:'Pi',dsh:'DeepSeek'};
const api=<T,>(action:string,args?:unknown)=>workspaceApi<T>(action,args);
const noChange=()=>{};
export function Setup({complete}:{complete:()=>void}){
 const appearance=useAppearance(),{darkMode}=appearance;

 const {agents,setAgents,install,pollError}=useAgentOperations(api);
 const [step,setStep]=useState(0),[git,setGit]=useState<{installed:boolean;platform:string;version?:string}>(),[selected,setSelected]=useState<string[]>([]),[loading,setLoading]=useState(false),[error,setError]=useState('');
 const installed=agents.filter(a=>a.installed);
 const usage=useProviderUsage(api,'','api',step===1&&installed.length>0);
 const apiSources=[...new Set(installed.flatMap(agent=>agent.api_sources??[]))];
 const [versionCheck,setVersionCheck]=useState(0);
 const [providers,setProviders]=useState<ModelProvider[]>([]);
 const title=useRef<HTMLHeadingElement>(null),alive=useRef(true),checking=useRef(false);
 useEffect(()=>{alive.current=true;return()=>{alive.current=false}},[]);
 useEffect(()=>{title.current?.focus()},[step]);
 const inspect=useCallback(async(refresh=false)=>{
  if(checking.current)return;checking.current=true;
  setLoading(true);setError('');
  try{
   const [git,agents,providers]=await Promise.allSettled([
    api<{installed:boolean;platform:string;version?:string}>('gitStatus'),
    api<{agents:Agent[]}>('agentInstallations',{refresh}),
    api<{providers:ModelProvider[]}>('providers'),
   ]);
   if(!alive.current)return;
   if(git.status==='fulfilled')setGit(git.value);
   if(agents.status==='fulfilled'){
    setAgents(agents.value.agents);
    if(refresh)setVersionCheck(n=>n+1);
   }
   if(providers.status==='fulfilled')setProviders(providers.value.providers);
   const failed=[git,agents,providers].find(r=>r.status==='rejected');
   if(failed?.status==='rejected')setError(String(failed.reason));
  }catch(e){if(alive.current)setError(String(e))}finally{checking.current=false;if(alive.current)setLoading(false)}
 },[setAgents]);
 useEffect(()=>{void inspect()},[inspect]);
 useEffect(()=>{
  const refresh=()=>void inspect();
  window.addEventListener('focus',refresh);
  return()=>window.removeEventListener('focus',refresh);
 },[inspect]);
 const pending=agents.filter(a=>selected.includes(a.id)&&!a.installed&&a.installable&&a.operation?.status!=='running');
 const [tab,setTab]=useState(0);
 const tabs=[uiText('agentLabel'),uiText('tools'),uiText('connectors')];
 const connectors=useConnectorInstallations(api,versionCheck);
 const steps=[uiText('setupEnvironment'),uiText('accountsAPI')];
 function move(direction:1|-1){
  const next=tab+direction;
  if(step===0&&next>=0&&next<tabs.length){setTab(next);return}
  if(step===1&&direction===-1)setTab(tabs.length-1);
  if(step+direction===steps.length)finish();
  else setStep(step+direction);
 }
 const link=(url:string,label:string)=><a href={url} target="_blank" rel="noreferrer">{label}<ExternalLink size={12}/></a>;
 function finish(){
  try{completeSetup();complete()}catch(e){setError(String(e))}
 }
 return <main className="setup-page" data-theme={darkMode?'dark':'light'}>
  <div className="setup-layout">
   <aside className="setup-aside">
    <div className="setup-brand"><CalaWordmark/><p>{uiText('setUpYourWorkspace')}</p></div>
    <nav className="setup-steps" aria-label={uiText('setupProgress')}>{steps.map((label,i)=><button key={label} type="button" aria-current={step===i?'step':undefined} onClick={()=>setStep(i)}><span className="setup-step-number">{step>i?<Check size={15}/>:i+1}</span><span>{label}</span></button>)}</nav>
    <div className="setup-aside-footer"><ThemeSwitch appearance={appearance}/><LanguageMap appearance={appearance}/></div>
   </aside>
   <Tabs.Root render={<section/>} className="setup-main" aria-labelledby="setup-title" value={tab} onValueChange={value=>setTab(Number(value))}>
    <header>
     <h1 className={step===0?'sr-only':undefined} id="setup-title" ref={title} tabIndex={-1}>{steps[step]}</h1>
     {step===0&&<Tabs.List className="setup-tabs" aria-label={steps[0]}>
       {tabs.map((label,index)=><Tabs.Tab key={index} value={index}>{label}{index===2&&<small>{uiText('optional')}</small>}</Tabs.Tab>)}
       <Tabs.Indicator/>
     </Tabs.List>}{step===0&&<button className="setup-icon-button" disabled={loading} onClick={()=>void inspect(true)} aria-label={uiText('checkAgain')} title={uiText('checkAgain')}><RefreshCw size={17} className={loading?'setup-spin':''}/></button>}</header>
    <div className="setup-content">
    {step===0&&<>
     <Tabs.Panel value={0} keepMounted>
     <div className="setup-agent-list">
     {agents.map(a=><div className="setup-agent" key={a.id}><div className="setup-row">
      <div className="setup-check-slot">{!a.installed&&a.installable&&<Checkbox.Root className="setup-checkbox" checked={selected.includes(a.id)} disabled={a.operation?.status==='running'} onCheckedChange={checked=>setSelected(ids=>checked?[...ids,a.id]:ids.filter(id=>id!==a.id))} aria-label={uiText('select')+(agentNames[a.id]||a.id)}><Checkbox.Indicator><Check size={12}/></Checkbox.Indicator></Checkbox.Root>}</div>
      {hasComponentGroup(a)?<AgentComponentGroup api={api} revision={versionCheck} agent={a} agentName={a.name||agentName(a.id)} button="setup-button" onAction={(id,update)=>void install(a.id,update,id)}>
        <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span>
        <strong>{a.name||agentName(a.id)}</strong>
      </AgentComponentGroup>:<>
      <span className="setup-tool-icon"><AgentIcon agent={a.id}/></span><div className="setup-name"><strong>{a.name||agentName(a.id)}</strong><small>{a.custom?a.path:installDescription(a)||link(a.guide_url,sources[a.id]||a.id)}</small></div>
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
       {git&&!git.installed&&<span className="install-actions">
        {link('https://git-scm.com/install/',uiText('install'))}
        <InstallInfo>{uiText('openTheOfficialGitInstallationGuide')}</InstallInfo>
       </span>}
     </div>
     </Tabs.Panel>
     <Tabs.Panel value={2} keepMounted>
       <ConnectorInstall service="feishu" state={connectors} setup/>
       <ConnectorInstall service="slack" state={connectors} setup/>
     </Tabs.Panel>
    </>}
    <div className="setup-providers" hidden={step!==1}>{installed.map(agent=>{
      const plan=providers.find(p=>p.native_agent===agent.id&&p.source);
      if(plan)return <SubscriptionAccounts enabled={step===1} key={plan.id} api={api} hostId="" onChange={noChange} markDirty={noChange} provider={plan}/>;
      return <NativeAccount key={agent.id} api={api} hostId="" agent={agent} providers={providers} enabled={step===1} startExpanded/>;
    })}
    {apiSources.length>0&&<ProvidersPage sources={apiSources} usage={usage} api={api} hostId=""/>}
    {!loading&&!installed.length&&!error&&<button className="setup-back" onClick={()=>{setTab(0);setStep(0)}}><ArrowLeft size={15}/>{uiText('installAnAgent')}</button>}</div>
    {(error||pollError)&&<div className="setup-error" role="alert">{error||pollError}<button onClick={()=>void inspect(true)}>{uiText('checkAgain')}</button></div>}
    </div>
    <footer>
     {(step>0||tab>0)&&<button className="setup-back" onClick={()=>move(-1)}><ArrowLeft size={15}/>{uiText('previousStep')}</button>}
     {step===0&&tab===0&&pending.length>0&&<span className="install-actions"><button className="setup-button" onClick={()=>{void Promise.allSettled(pending.map(a=>install(a.id)));setSelected([])}}>{uiText('installSelected')} ({pending.length})</button><InstallInfo>{pending.map(agent=><code key={agent.id}>{agent.install_command||agent.id}</code>)}</InstallInfo></span>}
     <button className="setup-primary" onClick={()=>move(1)}>{step<steps.length-1?uiText('continue'):uiText('enterWorkspace')}<ArrowRight size={16}/></button>
    </footer>
   </Tabs.Root>
  </div>
 </main>;
}
