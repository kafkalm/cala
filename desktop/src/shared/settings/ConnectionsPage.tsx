import { readStatus } from '../../api/readStatus';
import React,{useCallback,useEffect,useState} from 'react';
import {ChevronDown,LoaderCircle,Plus,RefreshCw} from 'lucide-react';
import {Collapsible} from '@base-ui/react/collapsible';
import {Menu} from '@base-ui/react/menu';
import {uiText} from '../../i18n';
import {canManageDevices} from '../../api/host';
import {workspaceError} from '../../api/workspace';
import {AccountLabel,ConnectionIcon} from './ConnectionIcon';
import {ConnectDialog} from './ConnectDialog';
import {ConnectorInstall,type Service,type Provider,providerName,useConnectorInstallations} from './ConnectorInstall';
import {useDevicePicker} from './DevicePicker';
import {FeishuConnections,type FeishuConnection} from './FeishuConnections';
import type {WorkspaceApi} from '../../api/workspace';

type Connection=FeishuConnection & {status?:{running?:boolean;ready?:boolean;enabled?:boolean}};
type Catalog=Record<Service,Connection[]>;
type Props={readOnly?:boolean;api:WorkspaceApi};
const feishuBrands=['feishu','lark'] as const;

function AddBot({service,disabled,add}:{service:Service;disabled:boolean;add:(provider:Provider)=>void}){
  const label=uiText('addRobot');
  const content=<><Plus size={15}/><span>{label}</span></>;
  const props={className:'settings-button am-add-button',disabled,'aria-label':label};
  if(service==='slack')return <button type="button" {...props} onClick={()=>add('slack')}>{content}</button>;
  return <Menu.Root>
    <Menu.Trigger {...props}>{content}<ChevronDown size={14}/></Menu.Trigger>
    <Menu.Portal container={document.querySelector('.workspace-app')}>
      <Menu.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={8}>
        <Menu.Popup className="agent-picker-menu choice-menu base-popup connector-brands" aria-label={label}>
          {feishuBrands.map(provider=>
            <Menu.Item key={provider} nativeButton render={<button type="button"/>} onClick={()=>add(provider)}>
              <ConnectionIcon kind={service}/>{providerName(provider)}
            </Menu.Item>)}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function ConnectionsPage({api,readOnly}:Props){
  const [hostId,setHostId]=useState('');
  const {online,peerError,picker}=useDevicePicker(api,hostId,setHostId);
  const scoped=useCallback<WorkspaceApi>((op,args)=>api(op,{...args as object,hostId}),[api,hostId]);
  return <div className="settings-page-content connections-page agent-models-page">
    {online?<DeviceConnections key={hostId} api={scoped} {...{hostId,picker,readOnly}}/>:
      <><header className="settings-page-heading"><h1>{uiText('connections')}</h1>{picker}</header>
        <div className="settings-empty" role="status">{uiText('deviceOffline')}</div></>}
    {peerError&&<p className="settings-error" role="alert">{peerError}</p>}
  </div>;
}

function DeviceConnections({api,hostId,picker,readOnly}:Props&{hostId:string;picker:React.ReactNode}){
  const [catalog,setCatalog]=useState<Catalog>();
  const [dialog,setDialog]=useState<{initial:Provider;account?:string}>();
  const [expanded,setExpanded]=useState({feishu:true,slack:true});
  const [busy,setBusy]=useState(''),[loading,setLoading]=useState(true),[error,setError]=useState('');
  const [revision,setRevision]=useState(0);
  const [rowError,setRowError]=useState<{key:string;message:string}>();
  const connectors=useConnectorInstallations(api);
  const {extensions,operations,recheck}=connectors;
  useEffect(()=>{
    if(hostId)return;
    window.addEventListener('cala-connectors-changed',recheck);
    return ()=>window.removeEventListener('cala-connectors-changed',recheck);
  },[hostId,recheck]);
  useEffect(()=>{setRowError(undefined)},[extensions]);
  const canConfigureSlack=canManageDevices();
  const refresh=()=>setRevision(v=>v+1);
  useEffect(()=>{
    if(!extensions&&!connectors.failed)return;
    let active=true,timer:ReturnType<typeof setTimeout>;
    setLoading(true);setError('');
    async function read(attempt=0){
      try{
        const result=await readStatus(()=>api<Catalog>('connectionCatalog',{profiles:true}),()=>active);
        if(!active)return;
        setCatalog(result);
        if(attempt<5&&result.feishu.some(row=>row.profile_pending))
          timer=setTimeout(()=>void read(attempt+1),Math.min(1000*2**attempt,6000));
      }catch(e){if(active&&!attempt)setError(workspaceError(e))}
      finally{if(active&&!attempt)setLoading(false)}
    }
    void read();
    return ()=>{active=false;clearTimeout(timer)};
  },[api,revision,extensions,connectors.failed]);
  async function perform(service:Service,id:string,op:string){
    setBusy(service+'/'+id);setRowError(undefined);
    try{await api(op,{id});refresh()}
    catch(e){setRowError({key:service+'/'+id,message:workspaceError(e)})}
    finally{setBusy('')}
  }
  function close(){setDialog(undefined);refresh()}
  function showAccounts(service:Service){
    setExpanded(prev=>({...prev,[service]:true}));
    close();
  }
  async function connectSlack(id:string){
    showAccounts('slack');
    await perform('slack',id,'startSlack');
  }
  useEffect(()=>{
    if(!catalog||dialog||loading||error)return;
    const waiting=(extensions?.slack.ready&&catalog.slack.some(row=>row.status?.enabled&&!row.status.ready))||
      (extensions?.feishu.ready&&catalog.feishu.some(row=>row.enabled&&!['connected','external'].includes(row.phase||'')));
    if(!waiting)return;
    const timer=setTimeout(refresh,2000);
    return ()=>clearTimeout(timer);
  },[catalog,extensions,dialog,loading,error]);
  return <>
    <header className="settings-page-heading"><h1>{uiText('connections')}</h1>
      <div className="settings-row-actions">{picker}
        <button type="button" className="settings-button settings-refresh" aria-label={uiText('refreshConnections')}
          disabled={loading||!!busy} onClick={recheck}><RefreshCw size={16} className={loading?'status-spin':''}/></button>
      </div>
    </header>
    {!readOnly&&dialog&&<ConnectDialog accounts={catalog?.feishu} {...{api,connectors,close}}
      connected={()=>showAccounts('feishu')} connectSlack={canConfigureSlack?connectSlack:undefined} {...dialog}/>}
    {(['feishu','slack'] as const).map(service=>{
      const feishu=service==='feishu',rows=catalog?.[service]??[];
      const usable=!readOnly&&extensions?.[service].ready&&(feishu||canConfigureSlack);
      const disabled=!!busy||!!operations[service]?.action;
      function renderAccount(row:Connection){
        const pending=busy===service+'/'+row.id;
        const connected=feishu?row.phase==='connected':row.status?.running&&row.status.ready!==false;
        const connecting=feishu?['starting','connecting','configure','scan'].includes(row.phase||''):row.status?.running&&!connected;
        const enabled=feishu?row.enabled:row.status?.running&&row.status.enabled;
        const unknown=feishu?!row.phase||row.phase==='unknown':row.status?.running===undefined;
        const status=connected?'connected':unknown?'unknown':connecting?'connectingLabel':row.phase==='error'||enabled?'connectionFailed':'notConnectedLabel';
        const toggle=()=>void perform(service,row.id,feishu?'stopFeishu':enabled?'stopSlack':'startSlack');
        return <div className="settings-row" key={row.id}>
          <div className="settings-identity">
            <strong>{row.avatar_url&&<img key={row.avatar_url} className="connector-avatar" alt="" src={row.avatar_url} loading="lazy"
              referrerPolicy="no-referrer" onError={e=>{e.currentTarget.hidden=true}}/>}<AccountLabel account={{name:row.name}}/></strong>
            <span className="settings-status" aria-busy={pending} data-state={!pending&&connected?'connected':'idle'}>{pending?<LoaderCircle size={14} className="status-spin"/>:uiText(status)}</span>
          </div>
          {usable&&<div className="settings-row-actions">
            {enabled&&<button className="settings-button connector-toggle" type="button" disabled={disabled} onClick={toggle}>{uiText('disconnect')}</button>}
            {(!enabled||row.phase==='scan')&&<button className="settings-button connector-toggle" type="button" disabled={disabled}
              onClick={feishu?()=>setDialog({initial:row.brand??'feishu',account:row.id}):toggle}>{uiText('connect')}</button>}
          </div>}
          {rowError?.key===service+'/'+row.id&&<span role="alert" className="settings-error">{rowError.message}</span>}
        </div>;
      }
      return <Collapsible.Root render={<section/>} className="settings-section settings-list connector-card" key={service}
        open={!!readOnly||expanded[service]} onOpenChange={open=>setExpanded(prev=>({...prev,[service]:open}))}>
        <ConnectorInstall service={service} state={connectors} manage readOnly={readOnly} count={rows.length}>
          {usable&&catalog&&!extensions[service].external&&
            <AddBot service={service} disabled={disabled} add={initial=>setDialog({initial})}/>}
        </ConnectorInstall>
        {readOnly&&catalog&&!rows.length&&extensions?.[service].ready&&
          <div className="settings-row"><span className="settings-status">{uiText('notConnectedLabel')}</span></div>}
        {(rows.length>0||(feishu&&usable&&!!catalog&&extensions?.feishu.ready))&&<Collapsible.Panel className="connector-accounts">
          {feishu?<FeishuConnections
            api={api}
            rows={rows}
            readOnly={readOnly}
            usable={!!usable}
            disabled={disabled}
            busy={busy}
            rowError={rowError}
            onToggle={row=>void perform('feishu',row.id,'stopFeishu')}
            onConnect={row=>setDialog({initial:row.brand??'feishu',account:row.id})}
            onAdd={initial=>setDialog({initial})}
            onChanged={refresh}
          />:rows.map(renderAccount)}
        </Collapsible.Panel>}
      </Collapsible.Root>;
    })}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </>;
}
