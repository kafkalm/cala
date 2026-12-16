import React,{useEffect,useState} from 'react';
import {Check,Download,Info} from 'lucide-react';
import {Popover} from '@base-ui/react/popover';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {InstallProgress} from '../../ui/InstallInfo';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';

export type Service='feishu'|'slack';
type Installed=Record<Service,boolean>;

export function useConnectorInstallations(api:WorkspaceApi,revision=0){
  const [installed,setInstalled]=useState<Installed>();
  const [failed,setFailed]=useState(false);
  const [operations,setOperations]=useState<Partial<Record<Service,{busy?:boolean;error?:string}>>>({});
  const [retry,setRetry]=useState(0);
  useEffect(()=>{
    let active=true;
    setFailed(false);
    void api<Installed>('connectorInstallations').then(value=>{
      if(active)setInstalled(value);
    },()=>{if(active)setFailed(true)});
    return ()=>{active=false};
  },[api,revision,retry]);
  async function install(service:Service){
    setOperations(prev=>({...prev,[service]:{busy:true}}));
    try{
      const result=await api<Installed>('installConnector',{service});
      if(!result[service])throw Error(uiText('installationFailedRetry'));
      setInstalled(prev=>({...prev??result,[service]:true}));
      setOperations(prev=>({...prev,[service]:{}}));
    }catch(e){
      setOperations(prev=>({...prev,[service]:{error:workspaceError(e)}}));
    }
  }
  return {installed,failed,operations,install,recheck:()=>setRetry(n=>n+1)};
}

function ConnectorInfo({service}:{service:Service}){
  const [open,setOpen]=useState(false);
  const description=uiText(service==='feishu'?'feishuPurpose':'slackPurpose');
  return <Popover.Root open={open} onOpenChange={setOpen}>
    <Popover.Trigger className="install-info-trigger" aria-label={description} openOnHover
      onFocus={e=>{if(e.currentTarget.matches(':focus-visible'))setOpen(true)}}
      onBlur={()=>setOpen(false)}><Info size={16}/></Popover.Trigger>
    <Popover.Portal container={document.querySelector('.connector-dialog')??document.querySelector('.setup-page')??document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner" align="start" alignOffset={-12} sideOffset={6} collisionPadding={12}>
        <Popover.Popup className="connector-info-popup" initialFocus={false}>{description}</Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

export function ConnectorInstall({service,state,setup=false}:{service:Service;state:ReturnType<typeof useConnectorInstallations>;setup?:boolean}){
  const {busy,error}=state.operations[service]??{};
  const name=service==='feishu'?uiText('feishu'):'Slack';
  const button=setup?'setup-button':'settings-button';
  return <>
    <div className={setup?'setup-row setup-tool connector-install':'settings-row connector-install'}>
      {setup&&<ConnectionIcon kind={service}/>}
      <div className="connector-name">{setup?<strong>{name}</strong>:uiText('connectors')}<ConnectorInfo service={service}/></div>
      {busy?<InstallProgress stage="installing"/>:state.failed?<button type="button" className={button} onClick={state.recheck}>{uiText('retryCheck')}</button>
        :!state.installed?<small role="status">{uiText('checking')}</small>
        :state.installed[service]?<span className="install-latest" role="status"><Check size={13}/>{uiText('installed')}</span>
        :<button className={button} type="button" onClick={()=>void state.install(service)}><Download size={14}/>{uiText(error?'retry':'install')}</button>}
    </div>
    {error&&<p className={setup?'setup-row-error':'settings-error'} role="alert">{error}</p>}
  </>;
}
