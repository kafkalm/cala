import {setupAction,type DriverStatus} from '../../api/setup';
import {InstallProgress,InstallInfo,VersionAction,Latest} from '../../ui/InstallInfo';
import React,{useEffect,useState} from 'react';
import {ExternalLink,GitBranch,Layers,RefreshCw} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';

type GitStatus={installed:boolean;platform:string;version?:string};
export function DeviceGit({api,hostId,zh}:{api:WorkspaceApi;hostId:string;zh:boolean}){
  const [status,setStatus]=useState<GitStatus>(),[error,setError]=useState(''),[busy,setBusy]=useState(true),[revision,setRevision]=useState(0);
  useEffect(()=>{
    let active=true;
    setBusy(true);setError('');
    api<GitStatus>('gitStatus',{hostId}).then(value=>{if(active)setStatus(value)}).catch(e=>{if(active){setStatus(undefined);setError(String(e))}}).finally(()=>{if(active)setBusy(false)});
    return()=>{active=false};
  },[api,hostId,revision]);
  const platform=status?.platform==='macos'?'mac':status?.platform==='windows'?'windows':status?.platform==='linux'?'linux':'';
  return <section className="settings-section">
    <h2>{zh?'开发工具':'Developer tools'}</h2>
    <div className="settings-list"><div className="settings-row device-git-row" aria-busy={busy}>
      <GitBranch size={22} aria-hidden="true"/>
      <div className="settings-identity"><strong>Git</strong><small role="status">{status?(status.installed?(zh?'已安装 · 新任务使用 Worktree':'Installed · Worktrees for new tasks'):(zh?'未安装 · 任务使用项目目录':'Not installed · Tasks use the project directory')):(error?(zh?'检测失败':'Check failed'):'')}</small></div>
      <div className="settings-row-actions">
        {status?.installed?<GitUpdate key={revision} {...{api,hostId,zh}} current={status.version} className="settings-button"/>:status&&<><a className="settings-button" href={'https://git-scm.com/install/'+platform} target="_blank" rel="noreferrer">{zh?'安装指南':'Install guide'}<ExternalLink size={14} aria-hidden="true"/></a><InstallInfo zh={zh}>{zh?'打开此设备对应的 Git 官方安装指南。':'Open the official Git installation guide for this device.'}</InstallInfo></>}
        <button type="button" className="settings-button" disabled={busy} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={14} aria-hidden="true"/>{busy?(zh?'检测中…':'Checking…'):(zh?'重新检测':'Check again')}</button>
      </div>
    </div>
    {!hostId&&window.calaSetup&&<DesktopDriver zh={zh} revision={revision}/>}
    </div>
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </section>;
}

export function DesktopDriver({zh,revision,setup=false,onInstalled}:{zh:boolean;revision:number;setup?:boolean;onInstalled?:()=>void}){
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
      if(!result?.installed||result.available)throw Error(zh?'未检测到目标版本':'Target version not detected');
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
      <div className={setup?'setup-name':'settings-identity'}><strong>cua-driver</strong><small>{zh?'桌面操作':'Desktop control'}</small></div>
      <span className="agent-version-changes">{driver?.current}{driver?.available&&' → '+driver.target}</span>
      <div className="install-actions">
        {stage==='checking'?<small>{zh?'检测中…':'Checking…'}</small>:stage?<InstallProgress stage={stage} zh={zh}/>:!driver?<button className={button} onClick={()=>setRetry(n=>n+1)}>{zh?'重试检测':'Retry check'}</button>
        :driver.installed&&!driver.available?<Latest zh={zh}/>
        :<><button className={button} onClick={install}>{driver.installed?(zh?'更新':'Update'):(zh?'安装':'Install')}</button>
          <InstallInfo zh={zh} label={zh?'cua-driver 说明':'cua-driver details'}>{zh?'运行官方安装程序，安装 ':'Run the official installer for '}cua-driver {driver.target}</InstallInfo></>}
      </div>
    </div>
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </>;
}

type GitPlan={supported?:boolean;current?:string;latest?:string;command?:string;operation?:{status:string;error?:string}};
export function GitUpdate({api,hostId='',zh,current,className}:{api:WorkspaceApi;hostId?:string;zh:boolean;current?:string;className:string}){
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
  if(error)return <span className="install-actions"><button className={className} title={error} onClick={()=>{setError('');setPlan(undefined);setRevision(n=>n+1)}}>{zh?'重试检测':'Retry check'}</button></span>;
  if(plan?.supported===false)return <span className="agent-version-changes">{current}</span>;
  return <>
    <VersionAction {...{zh,className}} current={plan?.current||current} latest={plan?.latest} command={plan?.command} checking={!plan} stage={plan?.operation?.status==='running'?'updating':undefined} onUpdate={update}/>
    {plan?.operation?.error&&<small className="settings-error" role="alert">{plan.operation.error}</small>}
  </>;
}
