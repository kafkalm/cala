import React,{useEffect,useState} from 'react';
import {Check,Download,Info,LoaderCircle,Trash2} from 'lucide-react';
import {Popover} from '@base-ui/react/popover';
import {uiText} from '../../i18n';
import {ConnectionIcon} from './ConnectionIcon';
import {workspaceError} from '../../api/workspace';
import {Tooltip} from '@base-ui/react/tooltip';
import {InstallProgress,VersionAction} from '../../ui/InstallInfo';
import type {WorkspaceApi} from '../../api/workspace';

export type Service='feishu'|'slack';
export type Provider=Service|'lark';
export function extensionFor(provider:Provider):Service{return provider==='lark'?'feishu':provider}
export function providerName(provider:Provider){return provider==='feishu'?uiText('feishu'):provider==='lark'?'Lark':'Slack'}
type Extensions=Record<Service,{installed:boolean;ready:boolean;external:boolean;current:string|null;latest:string}>;
type Action='install'|'update'|'uninstall';

export function useConnectorInstallations(api:WorkspaceApi,revision=0){
  const [extensions,setExtensions]=useState<Extensions>();
  const [failed,setFailed]=useState(false);
  const [operations,setOperations]=useState<Partial<Record<Service,{action?:Action;error?:string}>>>({});
  const [retry,setRetry]=useState(0);
  const generation=React.useRef(0);
  useEffect(()=>{
    const request=++generation.current;
    setFailed(false);
    void api<Extensions>('extensions').then(value=>{
      if(request===generation.current)setExtensions(value);
    },()=>{if(request===generation.current)setFailed(true)});
    return ()=>{generation.current++};
  },[api,revision,retry]);
  async function change(service:Service,action:Action){
    setOperations(prev=>({...prev,[service]:{action}}));
    try{
      const result=await api<Extensions>(action+'Extension',{service});
      generation.current++;
      setExtensions(prev=>({...prev??result,[service]:result[service]}));
      setFailed(false);
      if(action!=='uninstall'&&!result[service].ready)throw Error(uiText('installationFailedRetry'));
      setOperations(prev=>({...prev,[service]:{}}));
    }catch(e){
      setOperations(prev=>({...prev,[service]:action==='uninstall'?{}:{error:workspaceError(e)}}));
      if(action==='uninstall')throw e;
    }
  }
  const recheck=React.useCallback(()=>setRetry(n=>n+1),[]);
  return {extensions,failed,operations,change,recheck};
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

function UninstallConnector({service,busy,confirm}:{service:Service;busy:boolean;confirm:()=>Promise<void>}){
  const [open,setOpen]=useState(false);
  const [error,setError]=useState('');
  const label=uiText(service==='feishu'?'uninstallFeishuConnector':'uninstallSlackConnector');
  const container=document.querySelector<HTMLElement>('.workspace-app');
  return <Popover.Root open={open} onOpenChange={v=>{if(!busy){setOpen(v);setError('')}}}>
    <Tooltip.Root disabled={open} disableHoverablePopup>
      <Tooltip.Trigger delay={250} render={<Popover.Trigger className="connector-remove" disabled={busy} aria-label={label}/>}>
        <Trash2 size={16} aria-hidden="true"/>
      </Tooltip.Trigger>
      <Tooltip.Portal container={container}>
        <Tooltip.Positioner className="base-positioner" side="bottom" align="end" sideOffset={5} collisionPadding={8}>
          <Tooltip.Popup role="tooltip" className="base-popup connector-info-popup">{label}</Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
    <Popover.Portal container={container}>
      <Popover.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={10}>
        <Popover.Popup className="base-popup connector-confirm">
          <Popover.Title>{label}</Popover.Title>
          {error&&<p className="settings-error" role="alert">{error}</p>}
          <footer>
            <Popover.Close className="settings-button settings-cancel" disabled={busy}>{uiText('cancelEdit')}</Popover.Close>
            <button className="settings-button settings-destructive" type="button" disabled={busy} onClick={async()=>{
              setError('');
              try{await confirm()}catch(e){setError(workspaceError(e))}
            }}>{busy&&<LoaderCircle className="status-spin" size={14}/>}{uiText('uninstall')}</button>
          </footer>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

type Props={service:Service;state:ReturnType<typeof useConnectorInstallations>;setup?:boolean;manage?:boolean;readOnly?:boolean};
export function ConnectorInstall({service,state,setup=false,manage=false,readOnly=false}:Props){
  const installButton=React.useRef<HTMLButtonElement>(null);
  const {action,error}=state.operations[service]??{};
  const ext=state.extensions?.[service];
  const name=service==='feishu'?uiText('feishuAndLark'):'Slack';
  const button=setup?'setup-button':'settings-button';
  const removable=!readOnly&&manage&&ext?.installed&&!ext.external;
  const title=<><ConnectionIcon kind={service}/><strong>{name}</strong></>;
  return <>
    <div data-read-only={readOnly||undefined} className={manage?'connector-heading':setup?'setup-row setup-tool connector-install':'settings-row connector-install'}>
      {setup&&<ConnectionIcon kind={service}/>}
      <div className="connector-name">
        {manage?<h2>{title}</h2>
          :setup?<strong>{name}</strong>:uiText('connectors')}
        <ConnectorInfo service={service}/>
      </div>
      {readOnly?<span className="install-actions"><small role="status">
        {state.failed?uiText('unknown'):!ext?uiText('checking'):ext.external?uiText('systemManaged'):
          ext.ready?ext.current||uiText('installed'):uiText('notInstalled')}
      </small></span>:removable&&ext.ready&&!state.failed?
        <VersionAction current={ext.current??uiText('unknown')} latest={ext.current===ext.latest?undefined:ext.latest}
          canUpdate disabled={action==='uninstall'} className={button} stage={action==='update'?'updating':undefined}
          onUpdate={()=>void state.change(service,'update')}/>:
        <span className="install-actions">
          {action==='install'?<InstallProgress stage="installing"/>:state.failed?<button type="button" className={button} onClick={state.recheck}>{uiText('retryCheck')}</button>
            :!ext?<small role="status">{uiText('checking')}</small>
            :ext.external?<small>{uiText('systemManaged')}</small>
            :ext.ready?<span className="install-latest" role="status"><Check size={13}/>{uiText('installed')}</span>
            :<button ref={installButton} className={button} type="button" disabled={!!action} onClick={()=>void state.change(service,'install')}><Download size={14}/>{uiText(error?'retry':'install')}</button>}
        </span>}
      {removable&&<UninstallConnector service={service} busy={!!action} confirm={async()=>{
        await state.change(service,'uninstall');
        requestAnimationFrame(()=>installButton.current?.focus());
      }}/>}
    </div>
    {error&&<p className={setup?'setup-row-error':'settings-error'} role="alert">{error}</p>}
  </>;
}
