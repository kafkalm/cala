import type {WorkspaceApi} from '../api/workspace';
import {uiText} from '../i18n';
import React,{useEffect,useState} from 'react';

import {Popover} from '@base-ui/react/popover';
import {Check,ExternalLink,Info,LoaderCircle} from 'lucide-react';

type AgentPlan = {id:string;requirement?:string;name?:string;custom?:boolean;version?:string;path?:string;install_command?:string};

export function installDescription(agent:AgentPlan) {
  if(agent.requirement)return uiText('requires')+agent.requirement;
  if (agent.id==='pi' && agent.version && !agent.path)
    return uiText('installPiAdapter');
  if (agent.id==='pi' && !agent.path)
    return uiText('installPiAndAdapter');
  return '';
}

export function InstallInfo({children,label=uiText('installationDetails')}:{label?:string;children:React.ReactNode}) {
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

type InstallProps={agent:AgentInstallation;className:string;install:()=>void;refresh:()=>void;checking?:boolean};
export function AgentInstall({agent,className,install,refresh,checking}:InstallProps){
  if(agent.operation?.status==='running')return <InstallProgress stage={agent.operation.stage}/>;
  if(agent.custom||agent.path&&agent.error)return <button type="button" className={className} disabled={checking} title={agent.error} onClick={refresh}>
    {uiText('retryCheck')}
  </button>;
  const retry=agent.operation?.status==='failed';
  return <>
    {agent.installable?<button type="button" className={className} onClick={install}>
      {retry?uiText('retry'):uiText('install')}
    </button>:<a className={className} href={agent.guide_url} target="_blank" rel="noreferrer">
      {uiText('installGuide')}<ExternalLink size={12}/>
    </a>}
    <InstallInfo>{agent.install_command
      ? <>{installDescription(agent)}<code>{agent.install_command}</code></>
      : uiText('openTheOfficialInstallationGuide')}</InstallInfo>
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

export type AgentLaunch={arguments:string;environment:string[];permission_mode:string;permission_modes:string[]};
export type AgentInstallation = AgentPlan & {
  launch?:AgentLaunch;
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
    if(installed)void api<{components:ComponentVersion[]}>('agentVersions',{hostId,agent:agent.id,refresh:!!(revision||retry)})
      .then(data=>{if(active)setVersions(data.components)})
      .catch(()=>{if(active){setVersions(undefined);setFailed(true)}})
      .finally(()=>{if(active)setFinishing(false)});
    return ()=>{active=false};
  },[api,hostId,agent.id,agent.path,agent.version,installed,agent.operation?.status,running,fingerprint,revision,retry]);
  return {versions,failed,running:running||(finishing&&agent.operation?.status==='complete'),retry:()=>setRetry(n=>n+1)};
}

export function InstallProgress({stage}:{stage?:string;}) {
  return <span className="install-progress" role="status">
    {stage==='installing'?uiText('installing'):uiText('updating')}
    <LoaderCircle size={14} className="progress-spin" aria-hidden="true"/>
  </span>;
}

export function AgentUpdate({api,hostId='',revision,agent,onUpdate,className}:{api:WorkspaceApi;hostId?:string;revision:number;agent:AgentInstallation;onUpdate:()=>void;className:string}) {
  const {versions,failed,running,retry}=useVersions(api,hostId,agent,revision);
  const version=versions?.[0];
  if(failed)return <span className="install-actions"><button type="button" className={className} onClick={retry}>{uiText('retryCheck')}</button></span>;
  return <VersionAction current={version?.current||agent.version?.match(/\d+\.\d+\.\d+[^\s]*/)?.[0]} latest={version?.available?version.latest:undefined}
    command={agent.update_command} checking={!versions} stage={running?agent.operation?.stage:undefined} {...{className,onUpdate}}/>;
}

export function Latest(){
  return <span className="install-latest" role="status"><Check size={13} aria-hidden="true"/>{uiText('upToDate')}</span>;
}

type VersionProps={canUpdate?:boolean;disabled?:boolean;current?:string;latest?:string;command?:string;checking?:boolean;stage?:string;className:string;onUpdate:()=>void};
export function VersionAction({disabled,current,latest,command,canUpdate=!!command,checking,stage,className,onUpdate}:VersionProps){
  return <>
    <span className="agent-version-changes">{current}{latest&&' → '+latest}</span>
    <span className="install-actions">
      {stage?<InstallProgress stage={stage}/>:checking?<small role="status">{uiText('checking')}</small>
        :!latest?<Latest/>:canUpdate?<><button type="button" className={className} disabled={disabled} onClick={onUpdate}>{uiText('update')}</button>
          {command&&<InstallInfo label={uiText('updateDetails')}><code>{command}</code></InstallInfo>}</>
        :<small>{uiText('systemManaged')}</small>}
    </span>
  </>;
}
