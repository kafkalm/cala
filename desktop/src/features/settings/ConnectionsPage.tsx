import {uiText} from '../../i18n';
import React,{useEffect,useState} from 'react';
import {Plus,RefreshCw,Monitor} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';

type Connection={id:string;name:string;status?:{running?:boolean;configured?:boolean};phase?:string;hostId?:string;deviceName?:string};
type Catalog={feishu:Connection[];slack:Connection[];devices:{name:string;available:boolean;error?:string}[]};
export function ConnectionsPage({api,connectFeishu}:{api:WorkspaceApi;connectFeishu:(id:string)=>Promise<void>}) {

  const [feishu,setFeishu]=useState<Connection[]>([]),[slack,setSlack]=useState<Connection[]>([]);
  const [adding,setAdding]=useState(false),[kind,setKind]=useState<'feishu'|'slack'>('feishu');
  const [busy,setBusy]=useState(false),[loading,setLoading]=useState(true),[error,setError]=useState('');
  const [revision,setRevision]=useState(0);
  useEffect(()=>{let active=true;setLoading(true);setError('');
    void (async()=>{
      try{
        const catalog=await api<Catalog>('workspaceCatalog');
        const feishu=await Promise.all(catalog.feishu.map(async row=>{
          if(row.hostId)return row;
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
  async function add(event:React.FormEvent<HTMLFormElement>){event.preventDefault();const data=new FormData(event.currentTarget);
    await perform(async()=>{
      const name=String(data.get('name')).trim();if(!name)return;
      if(kind==='feishu'){
        const account=await api<Connection>('createAccount',{name});setAdding(false);await connectRow(account.id,()=>connectFeishu(account.id));
      }else{
        const id=crypto.randomUUID();await api('configureSlack',{id,name,app_token:data.get('app_token'),bot_token:data.get('bot_token'),owner_id:data.get('owner_id')});setAdding(false);await connectRow(id,()=>api('startSlack',{id}));
      }
    });
  }
  return <div className="settings-page-content">
    <header className="settings-page-heading"><h1>{uiText('connections')}</h1><div className="settings-row-actions"><button type="button" className="settings-button settings-refresh" aria-label={uiText('refreshConnections')} disabled={loading||busy} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button" aria-expanded={adding} onClick={()=>setAdding(v=>!v)}><Plus size={16}/>{uiText('addConnection')}</button></div></header>
    {adding&&<form className="settings-form" onSubmit={add}>
      <ChoicePicker label={uiText('service')} value={kind} onChange={setKind} items={[{value:'feishu',label:uiText('feishu'),icon:<ConnectionIcon kind="feishu"/>},{value:'slack',label:'Slack',icon:<ConnectionIcon kind="slack"/>}]}/>
      <label className="settings-field">{uiText('spaceName')}<input name="name" required maxLength={80} autoFocus/></label>
      {kind==='slack'&&([['app_token',uiText('appToken')],['bot_token',uiText('botToken')],['owner_id',uiText('memberID')]] as const).map(([key,label])=><label className="settings-field" key={key}>{label}<input name={key} type={key==='owner_id'?'text':'password'} required spellCheck={false} autoComplete="off"/></label>)}
      <div className="settings-row-actions"><button className="settings-button settings-cancel" type="button" onClick={()=>setAdding(false)}>{uiText('cancelEdit')}</button><button className="settings-button settings-primary" type="submit" disabled={busy}>{uiText('connect')}</button></div>
    </form>}
    {loading&&<p role="status" className="settings-status">{uiText('loading')}</p>}
    {(['feishu','slack'] as const).map(service=><section className="settings-section" key={service}>
      <h2>{service==='feishu'?uiText('feishu'):'Slack'}</h2><div className="settings-list">
        {(service==='feishu'?feishu:slack).map(row=>{
          const connected=service==='feishu'?row.phase==='connected':row.status?.running===true;
          return <div className="settings-row" key={`${row.hostId||'local'}/${row.id}`}><ConnectionIcon kind={service}/><div className="settings-identity"><strong>{row.name}</strong><small><Monitor size={13}/>{row.deviceName||uiText('thisDevice')}</small></div>
            <div className="settings-row-actions">{!row.hostId&&rowError?.id===row.id&&<span role="alert" className="settings-error">{rowError.message}</span>}<span className="settings-status" data-state={connected?'connected':'idle'}>{connected?uiText('connected'):((service==='feishu'&&!row.phase)||(service==='slack'&&row.status?.running===undefined)||row.phase==='unknown')?uiText('unknown'):service==='feishu'&&['connecting','configure','scan'].includes(row.phase||'')?uiText('connectingLabel'):service==='feishu'&&row.phase==='error'?uiText('connectionFailed'):uiText('notConnectedLabel')}</span>
              {!row.hostId&&<button className="settings-button" type="button" disabled={busy} onClick={()=>void perform(()=>connectRow(row.id,()=>service==='feishu'?connectFeishu(row.id):api(connected?'stopSlack':'startSlack',{id:row.id})))}>{connected?(service==='slack'?uiText('disconnect'):uiText('reconnect')):uiText('connect')}</button>}</div></div>;
        })}
        {!loading&&!(service==='feishu'?feishu:slack).length&&<button type="button" className="settings-empty-action" onClick={()=>{setKind(service);setAdding(true)}}><Plus size={16}/>{uiText('connect')} {service==='slack'?'Slack':uiText('feishu')}</button>}
      </div></section>)}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </div>;
}
