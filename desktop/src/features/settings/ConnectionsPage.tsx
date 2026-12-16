import {uiText} from '../../i18n';
import React,{useEffect,useState} from 'react';
import {Plus,RefreshCw,Monitor} from 'lucide-react';
import {ConnectDialog} from './ConnectDialog';
import {ConnectorInstall,type Service,useConnectorInstallations} from './ConnectorInstall';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';

type Connection={id:string;name:string;status?:{running?:boolean;configured?:boolean;ready?:boolean;enabled?:boolean};phase?:string;enabled?:boolean;hostId?:string;deviceName?:string};
type Catalog={feishu:Connection[];slack:Connection[];devices:{name:string;available:boolean;error?:string}[]};
export function ConnectionsPage({api,delegateConnection}:{api:WorkspaceApi;delegateConnection:(id:string)=>Promise<void>}) {

  const [feishu,setFeishu]=useState<Connection[]>([]),[slack,setSlack]=useState<Connection[]>([]);
  const [dialog,setDialog]=useState<{initial:Service;account?:string}>();
  const [busy,setBusy]=useState(false),[loading,setLoading]=useState(true),[error,setError]=useState('');
  const [revision,setRevision]=useState(0);
  const connectors=useConnectorInstallations(api);
  const needsSlack=connectors.installed?.slack===false&&slack.some(row=>!row.hostId);
  useEffect(()=>{let active=true;setLoading(true);setError('');
    void (async()=>{
      try{
        const catalog=await api<Catalog>('workspaceCatalog');
        const feishu=await Promise.all(catalog.feishu.map(async row=>{
          if(row.hostId||row.phase)return row;
          try{return {...row,...await api<{phase:string}>('feishuStatus',{id:row.id})}}catch{return {...row,phase:'unknown'}}
        }));
        if(!active)return;
        setFeishu(feishu);setSlack(catalog.slack);
        setError(catalog.devices.filter(device=>!device.available).map(device=>device.name+': '+(device.error||uiText('unavailable'))).join('\n'));
      }catch(error){if(active)setError(String(error))}
      finally{if(active)setLoading(false)}
    })();return()=>{active=false};
  },[api,revision]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');try{await action();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
  const [rowError,setRowError]=useState<{id:string;message:string}>();
  async function connectRow(id:string,connect:()=>Promise<unknown>){
    setRowError(undefined);
    try{await connect()}catch(e){setRowError({id,message:String(e)})}
  }
  function close(){setDialog(undefined);setRevision(v=>v+1)}
  async function connectSlack(id:string){
    setDialog(undefined);
    await perform(()=>connectRow(id,()=>api('startSlack',{id})));
  }
  useEffect(()=>{
    const waiting=(!needsSlack&&slack.some(row=>!row.hostId&&row.status?.enabled&&row.status.ready!==true))||
      feishu.some(row=>!row.hostId&&row.enabled&&row.phase!=='connected'&&row.phase!=='external');
    if(!waiting||dialog||loading||error)return;
    const timer=setTimeout(()=>setRevision(v=>v+1),2000);
    return ()=>clearTimeout(timer);
  },[slack,feishu,dialog,loading,error,needsSlack]);
  return <div className="settings-page-content">
    <header className="settings-page-heading"><h1>{uiText('connections')}</h1><div className="settings-row-actions"><button type="button" className="settings-button settings-refresh" aria-label={uiText('refreshConnections')} disabled={loading||busy} onClick={()=>{setRevision(v=>v+1);connectors.recheck()}}><RefreshCw size={16}/></button></div></header>
    {dialog&&<ConnectDialog first={!feishu.some(row=>!row.hostId&&row.id==='default')} {...{api,connectors,delegateConnection,close,connectSlack}} {...dialog}/>}
    {loading&&!slack.length&&!feishu.length&&<p role="status" className="settings-status">{uiText('loading')}</p>}
    {(['feishu','slack'] as const).map(service=><section className="settings-section" key={service}>
      <h2>{service==='feishu'?uiText('feishu'):'Slack'}</h2><div className="settings-list">
        {service==='slack'&&needsSlack&&<ConnectorInstall service="slack" state={connectors}/>}
        {(service==='feishu'?feishu:slack).map(row=>{
          const feishuRow=service==='feishu';
          const connected=feishuRow?row.phase==='connected':row.status?.running&&row.status.ready!==false;
          const connecting=feishuRow?['starting','connecting','configure','scan'].includes(row.phase||''):row.status?.running&&!connected;
          const enabled=feishuRow?row.enabled:row.status?.running&&row.status.enabled;
          const unknown=feishuRow?!row.phase||row.phase==='unknown':row.status?.running===undefined;
          const status=connected?'connected':unknown?'unknown':connecting?'connectingLabel':row.phase==='error'||enabled?'connectionFailed':'notConnectedLabel';
          const toggle=()=>void perform(()=>connectRow(row.id,()=>api(feishuRow?'stopFeishu':enabled?'stopSlack':'startSlack',{id:row.id})));
          return <div className="settings-row" key={`${row.hostId||'local'}/${row.id}`}><ConnectionIcon kind={service}/><div className="settings-identity"><strong>{row.name}</strong><small><Monitor size={13}/>{row.deviceName||uiText('thisDevice')}</small></div>
            <div className="settings-row-actions">{!row.hostId&&rowError?.id===row.id&&<span role="alert" className="settings-error">{rowError.message}</span>}<span className="settings-status" data-state={connected?'connected':'idle'}>{uiText(status)}</span>
              {!row.hostId&&(feishuRow||!needsSlack)&&<>
                {enabled&&<button className="settings-button" type="button" disabled={busy} onClick={toggle}>{uiText('disconnect')}</button>}
                {(!enabled||row.phase==='scan')&&<button className="settings-button" type="button" disabled={busy} onClick={feishuRow?()=>setDialog({initial:service,account:row.id}):toggle}>{uiText('connect')}</button>}
              </>}</div></div>;
        })}
        {(!loading||feishu.length+slack.length>0)&&<button type="button" className="settings-empty-action" disabled={busy} onClick={()=>setDialog({initial:service})}><Plus size={16}/>{uiText('connect')} {service==='slack'?'Slack':uiText('feishu')}</button>}
      </div></section>)}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </div>;
}
