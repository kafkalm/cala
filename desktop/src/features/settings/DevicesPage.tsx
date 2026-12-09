import {RemoteConnect,type RemoteProject} from './RemoteConnect';
import {Modal} from '../../ui/Modal';
import {DeviceInvite} from './DeviceInvite';
import {DeviceGit} from './DeviceGit';
import {DeviceExecution} from './DeviceExecution';
import React,{useEffect,useState} from 'react';
import {Laptop,Monitor,Plus,RefreshCw} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {type WorkspaceApi} from '../topics/AgentPicker';

type Peer={host_id:string;name:string;state:string};
type Device={id:string;name:string};
export function DevicesPage({api,appearance,openProject,spaceId}:{api:WorkspaceApi;appearance:Appearance;openProject:(host:string,project:RemoteProject)=>Promise<void>;spaceId:string}) {
  const zh=appearance.locale==='zh-CN',tr=(en:string,cn:string)=>zh?cn:en;
  const [peers,setPeers]=useState<Peer[]>([]),[hostId,setHostId]=useState('');
  const [devices,setDevices]=useState<Device[]>([]),[pairing,setPairing]=useState(false);
  const [allow,setAllow]=useState(false);
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{let active=true;void api<{peers:Peer[]}>('peers').then(result=>{if(active)setPeers(result.peers)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,revision]);
  useEffect(()=>{let active=true;void api<{devices:Device[]}>('devices').then(r=>{if(active)setDevices(r.devices)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,revision]);
  useEffect(()=>{
    if(!peers.some(peer=>peer.state==='connecting')) return;
    const timer=setTimeout(()=>setRevision(v=>v+1),1000);
    return ()=>clearTimeout(timer);
  },[peers]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');try{await action();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
  function closeAllow(){setAllow(false);setRevision(v=>v+1)}
  const selected=peers.find(p=>p.host_id===hostId);
  return <div className="settings-page-content">
    <header className="settings-page-heading device-page-heading"><h1>{tr('Devices','设备')}</h1><div className="settings-row-actions"><button type="button" className="settings-button" disabled={busy} aria-label={tr('Refresh devices','刷新设备')} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button settings-primary" disabled={busy} onClick={()=>setPairing(v=>!v)}><Plus size={16}/>{tr('Add a computer','添加电脑')}</button></div></header>
    {pairing&&<RemoteConnect api={api} zh={zh} spaceId={spaceId} close={()=>setPairing(false)} connected={()=>setRevision(v=>v+1)} openProject={openProject}/>}
    {allow&&<Modal className="remote-connect" aria-label={tr('Allow other devices to connect','允许其他设备连接')} onClose={closeAllow}><DeviceInvite api={api} zh={zh} close={closeAllow}/></Modal>}
    <div className="settings-device-tabs" aria-label={tr('Devices','设备')}>
      <button type="button" className="settings-device-tab" disabled={busy} aria-pressed={!hostId} onClick={()=>setHostId('')}><Laptop size={23}/><span>{tr('This device','本机')}</span><span className="settings-status" data-state="connected">{tr('Local','本机')}</span></button>
      {peers.map(peer=><button type="button" className="settings-device-tab" key={peer.host_id} disabled={busy} aria-pressed={hostId===peer.host_id} onClick={()=>setHostId(peer.host_id)}><Monitor size={23}/><span>{peer.name}</span><span className="settings-status" data-state={peer.state==='online'?'connected':'idle'}>{peer.state==='online'?tr('Online','在线'):peer.state==='offline'?tr('Offline','离线'):peer.state==='unauthorized'?tr('Pair again','需重新配对'):tr('Connecting','连接中')}</span></button>)}
    </div>
    {selected&&<button type="button" disabled={busy} className="settings-button" onClick={()=>void perform(async()=>{await api('removePeer',{id:hostId});setHostId('')})}>{tr('Unpair device','解除配对')}</button>}
    {!hostId&&<button className="settings-button" onClick={()=>setAllow(true)}>{tr('Allow other devices to connect','允许其他设备连接')}</button>}
    {!hostId&&devices.length>0&&<section className="settings-section"><h3>{tr('Authorized devices','已授权设备')}</h3><div className="settings-list">{devices.map(device=><div className="settings-row" key={device.id}><Monitor size={20}/><strong className="settings-identity">{device.name}</strong><button type="button" className="settings-button" disabled={busy} onClick={()=>void perform(async()=>{await api('revokeDevice',{id:device.id})})}>{tr('Revoke access','撤销授权')}</button></div>)}</div></section>}

    <DeviceGit key={'git-'+hostId} api={api} hostId={hostId} zh={zh}/>
    <DeviceExecution key={hostId} api={api} hostId={hostId} zh={zh}/>
    {error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
