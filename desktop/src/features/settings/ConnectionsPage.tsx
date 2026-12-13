import React,{useEffect,useState} from 'react';
import {Plus,RefreshCw,Monitor} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';

type Connection={id:string;name:string;status?:{running?:boolean;configured?:boolean};phase?:string;hostId?:string;deviceName?:string};
type Catalog={feishu:Connection[];slack:Connection[];devices:{name:string;available:boolean;error?:string}[]};
export function ConnectionsPage({api,appearance,connectFeishu}:{api:WorkspaceApi;appearance:Appearance;connectFeishu:(id:string)=>Promise<void>}) {
  const zh=appearance.locale==='zh-CN', tr=(en:string,cn:string)=>zh?cn:en;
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
        setError(catalog.devices.filter(device=>!device.available).map(device=>device.name+': '+(device.error||tr('Unavailable','不可用'))).join('\n'));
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
    <header className="settings-page-heading"><h1>{tr('Connections','连接')}</h1><div className="settings-row-actions"><button type="button" className="settings-button settings-refresh" aria-label={tr('Refresh connections','刷新连接')} disabled={loading||busy} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button" aria-expanded={adding} onClick={()=>setAdding(v=>!v)}><Plus size={16}/>{tr('Connect','添加连接')}</button></div></header>
    {adding&&<form className="settings-form" onSubmit={add}>
      <ChoicePicker label={tr('Service','服务')} value={kind} onChange={setKind} items={[{value:'feishu',label:tr('Feishu','飞书'),icon:<ConnectionIcon kind="feishu"/>},{value:'slack',label:'Slack',icon:<ConnectionIcon kind="slack"/>}]}/>
      <label className="settings-field">{tr('Name','名称')}<input name="name" required maxLength={80} autoFocus/></label>
      {kind==='slack'&&([['app_token','App token'],['bot_token','Bot token'],['owner_id','Member ID']] as const).map(([key,label])=><label className="settings-field" key={key}>{label}<input name={key} type={key==='owner_id'?'text':'password'} required spellCheck={false} autoComplete="off"/></label>)}
      <div className="settings-row-actions"><button className="settings-button settings-cancel" type="button" onClick={()=>setAdding(false)}>{tr('Cancel','取消')}</button><button className="settings-button settings-primary" type="submit" disabled={busy}>{tr('Connect','连接')}</button></div>
    </form>}
    {loading&&<p role="status" className="settings-status">{tr('Loading…','加载中…')}</p>}
    {(['feishu','slack'] as const).map(service=><section className="settings-section" key={service}>
      <h2>{service==='feishu'?tr('Feishu','飞书'):'Slack'}</h2><div className="settings-list">
        {(service==='feishu'?feishu:slack).map(row=>{
          const connected=service==='feishu'?row.phase==='connected':row.status?.running===true;
          return <div className="settings-row" key={`${row.hostId||'local'}/${row.id}`}><ConnectionIcon kind={service}/><div className="settings-identity"><strong>{row.name}</strong><small><Monitor size={13}/>{row.deviceName||tr('This device','本机')}</small></div>
            <div className="settings-row-actions">{!row.hostId&&rowError?.id===row.id&&<span role="alert" className="settings-error">{rowError.message}</span>}<span className="settings-status" data-state={connected?'connected':'idle'}>{connected?tr('Connected','已连接'):((service==='feishu'&&!row.phase)||(service==='slack'&&row.status?.running===undefined)||row.phase==='unknown')?tr('Unknown','未知'):service==='feishu'&&['connecting','configure','scan'].includes(row.phase||'')?tr('Connecting','连接中'):service==='feishu'&&row.phase==='error'?tr('Connection failed','连接失败'):tr('Disconnected','未连接')}</span>
              {!row.hostId&&<button className="settings-button" type="button" disabled={busy} onClick={()=>void perform(()=>connectRow(row.id,()=>service==='feishu'?connectFeishu(row.id):api(connected?'stopSlack':'startSlack',{id:row.id})))}>{connected?(service==='slack'?tr('Disconnect','断开'):tr('Reconnect','重新连接')):tr('Connect','连接')}</button>}</div></div>;
        })}
        {!loading&&!(service==='feishu'?feishu:slack).length&&<button type="button" className="settings-empty-action" onClick={()=>{setKind(service);setAdding(true)}}><Plus size={16}/>{tr('Connect','连接')} {service==='slack'?'Slack':tr('Feishu','飞书')}</button>}
      </div></section>)}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </div>;
}
