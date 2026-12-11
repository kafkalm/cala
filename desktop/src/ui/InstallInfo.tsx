import React,{useEffect,useState} from 'react';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
import {Popover} from '@base-ui/react/popover';
import {Info} from 'lucide-react';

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

export function AgentInstallInfo({agent,zh}:{agent:AgentPlan;zh:boolean}) {
  return <InstallInfo zh={zh}>{agent.install_command
    ? <>{installDescription(agent,zh)}<code>{agent.install_command}</code></>
    : zh?'打开官方安装指南。':'Open the official installation guide.'}</InstallInfo>;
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
  useEffect(()=>{
    let active=true;
    setVersions(undefined);setFailed(false);
    if(!running && installed)void api<{components:ComponentVersion[]}>('agentVersions',{hostId,agent:agent.id})
      .then(data=>{if(active)setVersions(data.components)})
      .catch(()=>{if(active)setFailed(true)});
    return ()=>{active=false};
  },[api,hostId,agent.id,agent.path,agent.version,installed,agent.operation?.status,running,fingerprint,revision,retry]);
  return {versions,failed,running,retry:()=>setRetry(n=>n+1)};
}

export function AgentUpdate({api,hostId='',revision,agent,zh,onUpdate,className}:{api:WorkspaceApi;hostId?:string;revision:number;agent:AgentInstallation;zh:boolean;onUpdate:()=>void;className:string}) {
  const {versions,failed,running,retry}=useVersions(api,hostId,agent,revision);
  if(running)return <small role="status">{zh?'更新中…':'Updating…'}</small>;
  if(failed)return <span className="install-actions"><small role="status">{zh?'版本检测失败':'Version check failed'}</small><button type="button" className={className} onClick={retry}>{zh?'重试':'Retry'}</button></span>;
  if(!versions)return <small role="status">{zh?'正在检查更新…':'Checking for updates…'}</small>;
  const updates=versions.filter(v=>v.available);
  if(!updates.length)return <small role="status">{zh?'已是最新':'Up to date'}</small>;
  return <span className="install-actions agent-updates">
    <span className="agent-version-changes">{updates.map(v=><small key={v.name}>{versions.length>1&&v.name+' '}{v.current} → {v.latest}</small>)}</span>
    {agent.update_command?<><button type="button" className={className} onClick={onUpdate}>{zh?'更新':'Update'}</button>
    <InstallInfo zh={zh} label={zh?'更新说明':'Update details'}><code>{agent.update_command}</code></InstallInfo></>
    :<a className={className} href={agent.guide_url} target="_blank" rel="noreferrer">{zh?'更新指南':'Update guide'}</a>}
  </span>;
}
