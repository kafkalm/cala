import {DeviceProjects} from './DeviceProjects';
import {RemoteConnect,type RemoteProject} from './RemoteConnect';
import {Modal} from '../../ui/Modal';
import {DeviceInvite} from './DeviceInvite';
import {DeviceGit} from './DeviceGit';
import {DeviceExecution} from './DeviceExecution';
import React,{useEffect,useState} from 'react';
import {Monitor,Plus,RefreshCw} from 'lucide-react';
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
  useEffect(()=>{let active=true,timer:ReturnType<typeof setTimeout>;async function refreshPeers(){let delay=5000;try{const result=await api<{peers:Peer[]}>('peers');if(active){setPeers(result.peers);if(result.peers.some(peer=>peer.state==='connecting'))delay=1000}}catch(e){if(active)setError(String(e))}finally{if(active)timer=setTimeout(refreshPeers,delay)}}void refreshPeers();return()=>{active=false;clearTimeout(timer)}},[api,revision]);
  useEffect(()=>{let active=true;void api<{devices:Device[]}>('devices').then(r=>{if(active)setDevices(r.devices)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,revision]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');try{await action();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
  function closeAllow(){setAllow(false);setRevision(v=>v+1)}
  const status=(state:string)=>state==='online'?tr('Connected','已连接'):state==='offline'?tr('Offline','离线'):state==='unauthorized'?tr('Pair again','需重新配对'):tr('Connecting…','连接中…');
  const island=<img className="device-island" src="../brand/cala-island-semicircle.svg#transparent" alt=""/>;
  const selected=peers.find(p=>p.host_id===hostId);
  return <div className="settings-page-content">
    <header className="settings-page-heading device-page-heading"><h1>{tr('Devices','设备')}</h1><div className="settings-row-actions"><button type="button" className="settings-button" disabled={busy} aria-label={tr('Refresh devices','刷新设备')} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button settings-primary" disabled={busy} onClick={()=>setPairing(v=>!v)}><Plus size={16}/>{tr('Add device','添加设备')}</button></div></header>
    {pairing&&<RemoteConnect api={api} zh={zh} spaceId={spaceId} close={()=>setPairing(false)} connected={()=>setRevision(v=>v+1)} onPaired={peer=>{setPeers(rows=>[...rows.filter(row=>row.host_id!==peer.host_id),{...peer,state:'connecting'}]);setHostId(peer.host_id);setPairing(false)}} openProject={openProject}/>}
    {allow&&<Modal className="remote-connect" aria-label={tr('Allow other devices to connect','允许其他设备连接')} onClose={closeAllow}><DeviceInvite api={api} zh={zh} close={closeAllow}/></Modal>}
    <div className="device-map" role="group" aria-label={tr('Device connections','设备连接关系')}>
      <div className="device-map-source"><button type="button" className="device-node" disabled={busy} aria-pressed={!hostId} onClick={()=>setHostId('')}>{island}<strong>{tr('This device','此设备')}</strong></button></div>
      {peers.length>0&&<div className="device-map-peers">{peers.map(peer=><div className="device-map-branch" data-state={peer.state} key={peer.host_id}><button type="button" className="device-node" disabled={busy} aria-pressed={hostId===peer.host_id} onClick={()=>setHostId(peer.host_id)}>{island}<span><strong>{peer.name}</strong><small>{status(peer.state)}</small></span><i className="device-state-dot" aria-hidden="true"/></button></div>)}</div>}
    </div>
    {selected&&<section className="device-selected"><header><div>{island}<h2>{selected.name}</h2><span className="settings-status" data-state={selected.state==='online'?'connected':'idle'}>{status(selected.state)}</span></div><button type="button" disabled={busy} className="settings-button" onClick={()=>void perform(async()=>{await api('removePeer',{id:hostId});setHostId('')})}>{tr('Unpair','解除配对')}</button></header>{selected.state==='online'&&<DeviceProjects key={hostId} api={api} hostId={hostId} spaceId={spaceId} zh={zh} openProject={openProject}/>}</section>}
    {!hostId&&<button className="settings-button" onClick={()=>setAllow(true)}>{tr('Allow other devices to connect','允许其他设备连接')}</button>}
    {!hostId&&devices.length>0&&<section className="settings-section"><h3>{tr('Authorized devices','已授权设备')}</h3><div className="settings-list">{devices.map(device=><div className="settings-row" key={device.id}><Monitor size={20}/><strong className="settings-identity">{device.name}</strong><button type="button" className="settings-button" disabled={busy} onClick={()=>void perform(async()=>{await api('revokeDevice',{id:device.id})})}>{tr('Revoke access','撤销授权')}</button></div>)}</div></section>}

    {(!hostId||selected?.state==='online')&&<><DeviceGit key={'git-'+hostId} api={api} hostId={hostId} zh={zh}/><DeviceExecution key={hostId} api={api} hostId={hostId} zh={zh}/></>}
    {error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
