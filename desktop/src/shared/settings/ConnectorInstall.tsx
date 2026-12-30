import React,{useEffect,useState} from 'react';
import {Info} from 'lucide-react';
import {Popover} from '@base-ui/react/popover';
import {uiText} from '../../i18n';
import {ConnectionIcon} from './ConnectionIcon';
import {workspaceError} from '../../api/workspace';
import type {WorkspaceApi} from '../../api/workspace';

export type Service='feishu'|'slack';
export type Provider=Service|'lark';
export function extensionFor(provider:Provider):Service{return provider==='lark'?'feishu':provider}
export function providerName(provider:Provider){return provider==='feishu'?uiText('feishu'):provider==='lark'?'Lark':'Slack'}
type Extensions=Record<Service,{installed:boolean;ready:boolean;external:boolean}>;
type Action='install'|'uninstall';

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
    <Popover.Portal container={document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner" align="start" alignOffset={-12} sideOffset={6} collisionPadding={12}>
        <Popover.Popup className="connector-info-popup" initialFocus={false}>{description}</Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

type Props = {service: Service; state: ReturnType<typeof useConnectorInstallations>};
export function ConnectorInstall({service, state}: Props) {
  const extension = state.extensions?.[service];
  const name = service === 'feishu' ? uiText('feishuAndLark') : 'Slack';
  const status = state.failed ? 'unknown' : !extension ? 'checking' : extension.external ? 'systemManaged'
    : extension.ready ? 'installed' : 'notInstalled';
  return <div data-read-only className="connector-heading">
    <div className="connector-name">
      <h2><ConnectionIcon kind={service}/><strong>{name}</strong></h2>
      <ConnectorInfo service={service}/>
    </div>
    <span className="install-actions"><small role="status">{uiText(status)}</small></span>
  </div>;
}
