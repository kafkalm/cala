import {uiText} from '../../i18n';
import {setupAction,type DriverStatus} from '../../api/setup';
import {InstallProgress,InstallInfo,VersionAction,Latest} from '../../ui/InstallInfo';
import React,{useEffect,useState} from 'react';
import {ExternalLink,GitBranch,Layers,RefreshCw} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';

type GitStatus={installed:boolean;platform:string;version?:string};
export function DeviceGit({api,hostId}:{api:WorkspaceApi;hostId:string;}){
  const [status,setStatus]=useState<GitStatus>(),[error,setError]=useState(''),[busy,setBusy]=useState(true),[revision,setRevision]=useState(0);
  useEffect(()=>{
    let active=true;
    setBusy(true);setError('');
    api<GitStatus>('gitStatus',{hostId}).then(value=>{if(active)setStatus(value)}).catch(e=>{if(active){setStatus(undefined);setError(String(e))}}).finally(()=>{if(active)setBusy(false)});
    return()=>{active=false};
  },[api,hostId,revision]);
  const platform=status?.platform==='macos'?'mac':status?.platform==='windows'?'windows':status?.platform==='linux'?'linux':'';
  return <section className="settings-section">
    <h2>{uiText('developerTools')}</h2>
    <div className="settings-list"><div className="settings-row device-git-row" aria-busy={busy}>
      <GitBranch size={22} aria-hidden="true"/>
      <div className="settings-identity"><strong>Git</strong><small role="status">{status?(status.installed?uiText('installedWorktreesForNewTasks'):uiText('notInstalledTasksUseTheProjectDirectory')):(error?uiText('checkFailed'):'')}</small></div>
      <div className="settings-row-actions">
        {status?.installed?<GitUpdate key={revision} {...{api,hostId}} current={status.version} className="settings-button"/>:status&&<><a className="settings-button" href={'https://git-scm.com/install/'+platform} target="_blank" rel="noreferrer">{uiText('installGuide')}<ExternalLink size={14} aria-hidden="true"/></a><InstallInfo>{uiText('deviceGitInstallGuide')}</InstallInfo></>}
        <button type="button" className="settings-button" disabled={busy} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={14} aria-hidden="true"/>{busy?uiText('checking'):uiText('checkAgain')}</button>
      </div>
    </div>
    {!hostId&&window.calaSetup&&<DesktopDriver revision={revision}/>}
    </div>
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </section>;
}

export function DesktopDriver({revision,setup=false,onInstalled}:{revision:number;setup?:boolean;onInstalled?:()=>void}){
  const [driver,setDriver]=useState<DriverStatus>(),[error,setError]=useState(''),[stage,setStage]=useState('');
  const [retry,setRetry]=useState(0);
  useEffect(()=>{
    let active=true;
    if(stage==='installing'||stage==='updating')return;
    setError('');
    setStage('checking');
    window.calaSetup!('driver-status')
      .then(result=>{if(active)setDriver(result)})
      .catch(e=>{if(active){setDriver(undefined);setError(String(e))}})
      .finally(()=>{if(active)setStage('')});
    return ()=>{active=false};
  },[revision,retry]);
  async function install(){
    setError('');
    setStage(driver?.installed?'updating':'installing');
    try{
      await setupAction('install-driver');
      const result=await window.calaSetup!('driver-status');
      if(!result?.installed||result.available)throw Error(uiText('targetVersionNotDetected'));
      setDriver(result);onInstalled?.();
    }catch(e){setError(String(e))}
    finally{setStage('')}
  }
  if(!driver&&!error)return null;
  const button=setup?'setup-button':'settings-button';
  return <>
    <div className={setup?'setup-row setup-tool':'settings-row device-git-row'}>
      {setup&&<span className="setup-check-slot"/>}
      <span className="setup-tool-icon"><Layers size={22} aria-hidden="true"/></span>
      <div className={setup?'setup-name':'settings-identity'}><strong>cua-driver</strong><small>{uiText('desktopControl')}</small></div>
      <span className="agent-version-changes">{driver?.current}{driver?.available&&' → '+driver.target}</span>
      <div className="install-actions">
        {stage==='checking'?<small>{uiText('checking')}</small>:stage?<InstallProgress stage={stage}/>:!driver?<button className={button} onClick={()=>setRetry(n=>n+1)}>{uiText('retryCheck')}</button>
        :driver.installed&&!driver.available?<Latest/>
        :<><button className={button} onClick={install}>{driver.installed?uiText('update'):uiText('install')}</button>
          <InstallInfo label={uiText('cuaDriverDetails')}>{uiText('runTheOfficialInstallerFor')}cua-driver {driver.target}</InstallInfo></>}
      </div>
    </div>
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </>;
}

type GitPlan={supported?:boolean;current?:string;latest?:string;command?:string;operation?:{status:string;error?:string}};
export function GitUpdate({api,hostId='',current,className}:{api:WorkspaceApi;hostId?:string;current?:string;className:string}){
  const [plan,setPlan]=useState<GitPlan>(),[error,setError]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{
    let active=true,timer:ReturnType<typeof setTimeout>;
    async function poll(){
      try{
        const next=await api<GitPlan>('gitVersions',{hostId});
        if(!active)return;
        setPlan(next);
        if(next.operation?.status==='running')timer=setTimeout(poll,2000);
      }catch(e){if(active)setError(String(e))}
    }
    void poll();
    return ()=>{active=false;clearTimeout(timer)};
  },[api,hostId,revision]);
  async function update(){
    setPlan({operation:{status:'running'}});
    try{await api('updateGit',{hostId});setRevision(n=>n+1)}
    catch(e){setError(String(e))}
  }
  if(error)return <span className="install-actions"><button className={className} title={error} onClick={()=>{setError('');setPlan(undefined);setRevision(n=>n+1)}}>{uiText('retryCheck')}</button></span>;
  if(plan?.supported===false)return <span className="agent-version-changes">{current}</span>;
  return <>
    <VersionAction {...{className}} current={plan?.current||current} latest={plan?.latest} command={plan?.command} checking={!plan} stage={plan?.operation?.status==='running'?'updating':undefined} onUpdate={update}/>
    {plan?.operation?.error&&<small className="settings-error" role="alert">{plan.operation.error}</small>}
  </>;
}
