import {InstallInfo} from '../../ui/InstallInfo';
import React,{useEffect,useState} from 'react';
import {ExternalLink,GitBranch,RefreshCw} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';

type GitStatus={installed:boolean;platform:string};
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
        {status&&!status.installed&&<><a className="settings-button" href={'https://git-scm.com/install/'+platform} target="_blank" rel="noreferrer">{zh?'安装指南':'Install guide'}<ExternalLink size={14} aria-hidden="true"/></a><InstallInfo zh={zh}>{zh?'打开此设备对应的 Git 官方安装指南。':'Open the official Git installation guide for this device.'}</InstallInfo></>}
        <button type="button" className="settings-button" disabled={busy} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={14} aria-hidden="true"/>{busy?(zh?'检测中…':'Checking…'):(zh?'重新检测':'Check again')}</button>
      </div>
    </div></div>
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </section>;
}
