import {accountName} from '../../api/accounts';
import React,{useCallback,useEffect,useState} from 'react';
import {Plus,RefreshCw} from 'lucide-react';
import {uiText} from '../../i18n';
import {canManageDevices} from '../../api/host';
import {workspaceError} from '../../api/workspace';
import {ConnectDialog} from './ConnectDialog';
import {ConnectorInstall,type Service,type Provider,providerName,useConnectorInstallations} from './ConnectorInstall';
import {useDevicePicker} from './DevicePicker';
import type {WorkspaceApi} from '../../api/workspace';

type Connection={brand?:'feishu'|'lark';id:string;name:string;status?:{running?:boolean;ready?:boolean;enabled?:boolean};phase?:string;enabled?:boolean};
type Catalog=Record<Service,Connection[]>;
type Props={readOnly?:boolean;api:WorkspaceApi};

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
  const [busy,setBusy]=useState(false),[loading,setLoading]=useState(true),[error,setError]=useState('');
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
    let active=true;
    setLoading(true);setError('');
    void api<Catalog>('connectionCatalog').then(result=>{
      if(active)setCatalog(result);
    },e=>{if(active)setError(workspaceError(e))}).finally(()=>{if(active)setLoading(false)});
    return ()=>{active=false};
  },[api,revision,extensions,connectors.failed]);
  async function perform(service:Service,id:string,op:string){
    setBusy(true);setRowError(undefined);
    try{await api(op,{id});refresh()}
    catch(e){setRowError({key:service+'/'+id,message:workspaceError(e)})}
    finally{setBusy(false)}
  }
  function close(){setDialog(undefined);refresh()}
  async function connectSlack(id:string){
    close();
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
          disabled={loading||busy} onClick={recheck}><RefreshCw size={16} className={loading?'status-spin':''}/></button>
      </div>
    </header>
    {!readOnly&&dialog&&<ConnectDialog accounts={catalog?.feishu} {...{api,connectors,close}}
      connectSlack={canConfigureSlack?connectSlack:undefined} {...dialog}/>}
    {(['feishu','slack'] as const).map(service=>{
      const feishu=service==='feishu',rows=catalog?.[service]??[];
      const usable=!readOnly&&extensions?.[service].ready&&(feishu||canConfigureSlack);
      const disabled=busy||!!operations[service]?.action;
      return <section className="settings-section settings-list connector-card" key={service}>
        <ConnectorInstall service={service} state={connectors} manage readOnly={readOnly}/>
        {readOnly&&catalog&&!rows.length&&extensions?.[service].ready&&
          <div className="settings-row"><span className="settings-status">{uiText('notConnectedLabel')}</span></div>}
        {rows.map(row=>{
          const connected=feishu?row.phase==='connected':row.status?.running&&row.status.ready!==false;
          const connecting=feishu?['starting','connecting','configure','scan'].includes(row.phase||''):row.status?.running&&!connected;
          const enabled=feishu?row.enabled:row.status?.running&&row.status.enabled;
          const unknown=feishu?!row.phase||row.phase==='unknown':row.status?.running===undefined;
          const status=connected?'connected':unknown?'unknown':connecting?'connectingLabel':row.phase==='error'||enabled?'connectionFailed':'notConnectedLabel';
          const toggle=()=>void perform(service,row.id,feishu?'stopFeishu':enabled?'stopSlack':'startSlack');
          return <div className="settings-row" key={row.id}>
            <div className="settings-identity">
              <strong>{accountName(row)}</strong>
              <span className="settings-status" data-state={connected?'connected':'idle'}>{uiText(status)}</span>
            </div>
            {usable&&<div className="settings-row-actions">
              {enabled&&<button className="connector-toggle" type="button" disabled={disabled} onClick={toggle}>{uiText('disconnect')}</button>}
              {(!enabled||row.phase==='scan')&&<button className="connector-toggle" type="button" disabled={disabled}
                onClick={feishu?()=>setDialog({initial:row.brand??'feishu',account:row.id}):toggle}>{uiText('connect')}</button>}
            </div>}
            {rowError?.key===service+'/'+row.id&&<span role="alert" className="settings-error">{rowError.message}</span>}
          </div>;
        })}
        {usable&&catalog&&(feishu&&!extensions.feishu.external?(['feishu','lark'] as const):[service]).map(initial=>
          <button key={initial} type="button" className="settings-empty-action" disabled={disabled} onClick={()=>setDialog({initial})}>
            <Plus size={16}/>{uiText('connect')} {providerName(initial)}
          </button>)}
      </section>;
    })}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </>;
}
