import React,{useEffect,useState} from 'react';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
import {Popover} from '@base-ui/react/popover';
import {Check,ExternalLink,Info,LoaderCircle} from 'lucide-react';

type AgentPlan = {id:string;version?:string;path?:string;install_command?:string};

export function installDescription(agent:AgentPlan, zh:boolean) {
  if (agent.id==='pi' && agent.version && !agent.path)
    return zh?'安装 openma-pi-acp，让 Cala 使用已安装的 Pi。':'Install openma-pi-acp so Cala can use your existing Pi.';
  if (agent.id==='pi' && !agent.path)
    return zh?'安装 Pi 和 openma-pi-acp，让 Cala 使用 Pi。':'Install Pi and openma-pi-acp so Cala can use Pi.';
  return '';
}

export function InstallInfo({zh,children,label=zh?'安装说明':'Installation details'}:{zh:boolean;label?:string;children:React.ReactNode}) {
  return <Popover.Root>
    <Popover.Trigger className="install-info-trigger" aria-label={label} openOnHover>
      <Info size={15} aria-hidden="true"/>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.setup-page')??document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner" align="end" sideOffset={5} collisionPadding={12}>
        <Popover.Popup className="base-popup install-info-popup" aria-label={label}>{children}</Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

type InstallProps={agent:AgentInstallation;zh:boolean;className:string;install:()=>void;refresh:()=>void;checking?:boolean};
export function AgentInstall({agent,zh,className,install,refresh,checking}:InstallProps){
  if(agent.operation?.status==='running')return <InstallProgress stage={agent.operation.stage} zh={zh}/>;
  if(agent.path&&agent.error)return <button type="button" className={className} disabled={checking} title={agent.error} onClick={refresh}>
    {zh?'重试检测':'Retry check'}
  </button>;
  const retry=agent.operation?.status==='failed';
  return <>
    {agent.installable?<button type="button" className={className} onClick={install}>
      {retry?(zh?'重试':'Retry'):(zh?'安装':'Install')}
    </button>:<a className={className} href={agent.guide_url} target="_blank" rel="noreferrer">
      {zh?'安装指南':'Install guide'}<ExternalLink size={12}/>
    </a>}
    <InstallInfo zh={zh}>{agent.install_command
      ? <>{installDescription(agent,zh)}<code>{agent.install_command}</code></>
      : zh?'打开官方安装指南。':'Open the official installation guide.'}</InstallInfo>
  </>;
}

export type InstallationComponent = {
  name?:string;
  requirement?:string;
  installed:boolean;
  version?:string;
  install_command?:string;
  update_command?:string;
  guide_url?:string;
};

export type AgentInstallation = AgentPlan & {
  api_sources?:string[];
  native_quota?:boolean;
  installed:boolean;
  installable:boolean;
  components?:Record<string,InstallationComponent>;
  update_command?:string;
  guide_url:string;
  error?:string;
  operation?:{component?:string;status:string;stage?:string;error?:string};
};

type ComponentVersion = {id?:string;name:string;current:string;latest:string;available:boolean;error?:boolean};

export function useVersions(api:WorkspaceApi,hostId:string,agent:AgentInstallation,revision:number) {
  const components=Object.entries(agent.components??{});
  const installed=components.length?components.some(([,part])=>part.installed):agent.installed;
  const fingerprint=JSON.stringify(components.map(([id,part])=>[id,part.installed,part.version]));
  const [versions,setVersions]=useState<ComponentVersion[]>(),[failed,setFailed]=useState(false),[retry,setRetry]=useState(0);
  const running=agent.operation?.status==='running';
  const [finishing,setFinishing]=useState(false);
  useEffect(()=>{
    let active=true;
    if(running){setFinishing(true);return}
    if(!installed)setFinishing(false);
    if(agent.operation?.status!=='complete')setVersions(undefined);
    setFailed(false);
    if(installed)void api<{components:ComponentVersion[]}>('agentVersions',{hostId,agent:agent.id})
      .then(data=>{if(active)setVersions(data.components)})
      .catch(()=>{if(active){setVersions(undefined);setFailed(true)}})
      .finally(()=>{if(active)setFinishing(false)});
    return ()=>{active=false};
  },[api,hostId,agent.id,agent.path,agent.version,installed,agent.operation?.status,running,fingerprint,revision,retry]);
  return {versions,failed,running:running||(finishing&&agent.operation?.status==='complete'),retry:()=>setRetry(n=>n+1)};
}

export function InstallProgress({stage,zh}:{stage?:string;zh:boolean}) {
  return <span className="install-progress" role="status">
    {stage==='installing'?(zh?'安装中':'Installing'):(zh?'更新中':'Updating')}
    <LoaderCircle size={14} className="setup-spin" aria-hidden="true"/>
  </span>;
}

export function AgentUpdate({api,hostId='',revision,agent,zh,onUpdate,className}:{api:WorkspaceApi;hostId?:string;revision:number;agent:AgentInstallation;zh:boolean;onUpdate:()=>void;className:string}) {
  const {versions,failed,running,retry}=useVersions(api,hostId,agent,revision);
  const version=versions?.[0];
  if(failed)return <span className="install-actions"><button type="button" className={className} onClick={retry}>{zh?'重试检测':'Retry check'}</button></span>;
  return <VersionAction current={version?.current||agent.version?.match(/\d+\.\d+\.\d+[^\s]*/)?.[0]} latest={version?.available?version.latest:undefined}
    command={agent.update_command} checking={!versions} stage={running?agent.operation?.stage:undefined} {...{zh,className,onUpdate}}/>;
}

export function Latest({zh}:{zh:boolean}){
  return <span className="install-latest" role="status"><Check size={13} aria-hidden="true"/>{zh?'已是最新':'Up to date'}</span>;
}

type VersionProps={current?:string;latest?:string;command?:string;checking?:boolean;stage?:string;zh:boolean;className:string;onUpdate:()=>void};
export function VersionAction({current,latest,command,checking,stage,zh,className,onUpdate}:VersionProps){
  return <>
    <span className="agent-version-changes">{current}{latest&&' → '+latest}</span>
    <span className="install-actions">
      {stage?<InstallProgress stage={stage} zh={zh}/>:checking?<small role="status">{zh?'检测中…':'Checking…'}</small>
        :!latest?<Latest zh={zh}/>:command?<><button type="button" className={className} onClick={onUpdate}>{zh?'更新':'Update'}</button>
          <InstallInfo zh={zh} label={zh?'更新说明':'Update details'}><code>{command}</code></InstallInfo></>
        :<small>{zh?'由系统管理':'System managed'}</small>}
    </span>
  </>;
}
