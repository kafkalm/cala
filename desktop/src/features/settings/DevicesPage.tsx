import {Tabs} from '@base-ui/react/tabs';
import {DeviceInvite} from './DeviceInvite';
import {DeviceExecution} from './DeviceExecution';
import React,{useEffect,useState} from 'react';
import {Laptop,Monitor,Plus,RefreshCw} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {type WorkspaceApi} from '../topics/AgentPicker';

type Peer={host_id:string;name:string;state:string};
type Device={id:string;name:string};
export function DevicesPage({api,appearance}:{api:WorkspaceApi;appearance:Appearance}) {
  const zh=appearance.locale==='zh-CN',tr=(en:string,cn:string)=>zh?cn:en;
  const [peers,setPeers]=useState<Peer[]>([]),[hostId,setHostId]=useState('');
  const [devices,setDevices]=useState<Device[]>([]),[pairing,setPairing]=useState(false);
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{let active=true;void api<{peers:Peer[]}>('peers').then(result=>{if(active)setPeers(result.peers)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,revision]);
  useEffect(()=>{let active=true;void api<{devices:Device[]}>('devices').then(r=>{if(active)setDevices(r.devices)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,revision]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');setNotice('');try{await action();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
  async function pair(event:React.FormEvent<HTMLFormElement>){event.preventDefault();const data=new FormData(event.currentTarget);
    let qr:unknown;try{qr=JSON.parse(String(data.get('invitation')))}catch{setError(tr('Enter a valid device invitation.','请输入有效的设备邀请。'));return}
    await perform(async()=>{await api('pairPeer',{qr_payload:qr,name:String(data.get('name')).trim(),device_name:'Cala desktop'});setPairing(false)});
  }
  const selected=peers.find(p=>p.host_id===hostId);
  return <div className="settings-page-content">
    <header className="settings-page-heading"><h1>{tr('Devices','设备')}</h1><div className="settings-row-actions"><button type="button" className="settings-button" disabled={busy} aria-label={tr('Refresh devices','刷新设备')} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button settings-primary" onClick={()=>setPairing(v=>!v)}><Plus size={16}/>{tr('Pair device','配对设备')}</button></div></header>
    {pairing&&<Tabs.Root defaultValue="connect"><Tabs.List className="project-settings-tabs" aria-label={tr('Pair device','配对设备')}><Tabs.Tab value="connect">{tr('Connect','连接')}</Tabs.Tab><Tabs.Tab value="invite">{tr('Invite','邀请')}</Tabs.Tab></Tabs.List><Tabs.Panel value="invite"><DeviceInvite api={api} zh={zh}/></Tabs.Panel><Tabs.Panel value="connect"><form className="settings-form" onSubmit={pair}><label className="settings-field">{tr('Device name','设备名称')}<input name="name" required autoFocus maxLength={80}/></label><label className="settings-field">{tr('Device invitation','设备邀请')}<textarea name="invitation" required rows={3} spellCheck={false}/></label><div className="settings-row-actions"><button type="button" className="settings-button" onClick={()=>setPairing(false)}>{tr('Cancel','取消')}</button><button type="submit" className="settings-button settings-primary" disabled={busy}>{tr('Pair','配对')}</button></div></form></Tabs.Panel></Tabs.Root>}
    <div className="settings-device-tabs" aria-label={tr('Devices','设备')}>
      <button type="button" className="settings-device-tab" disabled={busy} aria-pressed={!hostId} onClick={()=>setHostId('')}><Laptop size={23}/><span>{tr('This device','本机')}</span><span className="settings-status" data-state="connected">{tr('Local','本机')}</span></button>
      {peers.map(peer=><button type="button" className="settings-device-tab" key={peer.host_id} disabled={busy} aria-pressed={hostId===peer.host_id} onClick={()=>setHostId(peer.host_id)}><Monitor size={23}/><span>{peer.name}</span><span className="settings-status" data-state={peer.state==='online'?'connected':'idle'}>{peer.state==='online'?tr('Online','在线'):peer.state==='offline'?tr('Offline','离线'):peer.state==='unauthorized'?tr('Pair again','需重新配对'):tr('Connecting','连接中')}</span></button>)}
    </div>
    {selected&&<button type="button" disabled={busy} className="settings-button" onClick={()=>void perform(async()=>{await api('removePeer',{id:hostId});setHostId('')})}>{tr('Unpair device','解除配对')}</button>}
    {!hostId&&devices.length>0&&<section className="settings-section"><h3>{tr('Authorized devices','已授权设备')}</h3><div className="settings-list">{devices.map(device=><div className="settings-row" key={device.id}><Monitor size={20}/><strong className="settings-identity">{device.name}</strong><button type="button" className="settings-button" disabled={busy} onClick={()=>void perform(async()=>{await api('revokeDevice',{id:device.id})})}>{tr('Revoke access','撤销授权')}</button></div>)}</div></section>}

    <DeviceExecution key={hostId} api={api} hostId={hostId} zh={zh}/>
    {notice&&<p role="status" className="settings-status">{notice}</p>}{error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
