import {WorktreeSettings} from './WorktreeSettings';
import {mobileDeviceToken} from '../../api/mobileHost';
import {ConfirmAction} from '../../ui/ConfirmAction';
import {DeviceMap,type MapPeer} from './DeviceMap';
import {DeviceProjects} from './DeviceProjects';
import {RemoteConnect,type RemoteProject} from './RemoteConnect';
import {DeviceInvite} from './DeviceInvite';
import {DeviceGit} from './DeviceGit';
import {DeviceExecution} from './DeviceExecution';
import React,{useEffect,useState} from 'react';
import {Monitor,Plus,RefreshCw} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {type WorkspaceApi} from '../topics/AgentPicker';

type Peer={host_id:string;name:string;state:string};
type Device={id:string;name:string;host_id?:string|null};
export function DevicesPage({api,appearance,openProject,spaceId,compact}:{compact?:boolean;api:WorkspaceApi;appearance:Appearance;openProject:(host:string,project:RemoteProject)=>Promise<void>;spaceId:string}) {
  const zh=appearance.locale==='zh-CN',tr=(en:string,cn:string)=>zh?cn:en;
  const hostControls=!mobileDeviceToken();
  const [peers,setPeers]=useState<Peer[]>([]),[hostId,setHostId]=useState('');
  const [devices,setDevices]=useState<Device[]>([]),[pairing,setPairing]=useState(false);
  const [invite,setInvite]=useState<Pick<Peer,'host_id'|'name'>>();
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{if(!hostControls||busy)return;let active=true,timer:ReturnType<typeof setTimeout>;async function refreshPeers(){let delay=5000;try{const [result,incoming]=await Promise.all([api<{peers:Peer[]}>('peers'),api<{devices:Device[]}>('devices')]);if(active){setPeers(result.peers);setDevices(incoming.devices);
    setHostId(id=>result.peers.some(peer=>peer.host_id===id)||incoming.devices.some(device=>(device.host_id||('grant:'+device.id))===id)?id:'');
    if(result.peers.some(peer=>peer.state==='connecting'))delay=1000}}catch(e){if(active)setError(String(e))}finally{if(active)timer=setTimeout(refreshPeers,delay)}}void refreshPeers();return()=>{active=false;clearTimeout(timer)}},[api,revision,hostControls,busy]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');try{await action()}finally{setRevision(v=>v+1);setBusy(false)}}
  function closeAllow(){setInvite(undefined);setRevision(v=>v+1)}
  const island=<Monitor size={24} aria-hidden="true"/>;
  const byHost=new Map<string,MapPeer>(peers.map(peer=>[peer.host_id,{...peer,outgoing:true,grants:[]}]));
  for(const device of devices){
    const key=device.host_id||('grant:'+device.id);
    const relation=byHost.get(key)??{host_id:key,name:device.name,state:'unknown',outgoing:false,grants:[]};
    relation.grants.push(device.id);
    byHost.set(key,relation);
  }
  const relations=Array.from(byHost.values());
  const selected=relations.find(p=>p.host_id===hostId);
  return <div className="settings-page-content">
    <header className="settings-page-heading device-page-heading"><h1>{tr('Devices','设备')}</h1>{hostControls&&<div className="settings-row-actions"><button type="button" className="settings-button settings-refresh" disabled={busy} aria-label={tr('Refresh devices','刷新设备')} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button><button type="button" className="settings-button" aria-haspopup="dialog" disabled={busy} onClick={()=>setPairing(v=>!v)}><Plus size={16}/>{tr('Add device','添加设备')}</button></div>}</header>
    {pairing&&<RemoteConnect api={api} zh={zh} close={()=>setPairing(false)} connected={()=>setRevision(v=>v+1)} onPaired={peer=>{setPeers(rows=>[...rows.filter(row=>row.host_id!==peer.host_id),{...peer,state:'connecting'}]);setHostId(peer.host_id);setPairing(false)}}/>}
    {invite&&<DeviceInvite api={api} zh={zh} close={closeAllow} hostId={invite.host_id} name={invite.name}/>}
    <DeviceMap api={api} peers={relations} selected={hostId} select={setHostId} disabled={busy} zh={zh}/>
    {selected&&<section className="device-selected"><header><div>{island}<h2>{selected.name}</h2></div><div>
      {selected.outgoing&&selected.state==='online'&&<button className="settings-button" aria-haspopup="dialog" disabled={busy} onClick={()=>setInvite(selected)}>{tr('Invite new device','邀请新设备')}</button>}
      {selected.outgoing&&<ConfirmAction key={hostId+'-out'} zh={zh} name={selected.name} label={tr('Unpair from device','解除对这台设备的配对')} busy={busy} confirm={()=>perform(async()=>{await api('removePeer',{id:hostId,grantId:selected.device_id});setHostId('')})}/>}{selected.grants.length>0&&<ConfirmAction key={hostId+'-in'} zh={zh} name={selected.name} label={tr('Revoke access','撤销对方访问')} busy={busy} confirm={()=>perform(async()=>{for(const id of selected.grants){await api('revokeDevice',{id});setDevices(rows=>rows.filter(device=>device.id!==id))}setHostId('')})}/>}</div></header>{selected.state==='online'&&<DeviceProjects key={hostId} api={api} hostId={hostId} spaceId={spaceId} zh={zh} openProject={openProject}/>}</section>}
    {!hostId&&<button className="settings-button" aria-haspopup="dialog" onClick={()=>setInvite({host_id:'',name:''})}>{hostControls?tr('Allow other devices to connect','允许其他设备连接'):tr('Invite new device','邀请新设备')}</button>}


    {(!hostId||selected?.state==='online')&&<>
      <DeviceGit key={'git-'+hostId} api={api} hostId={hostId} zh={zh}/>
      {!compact&&<WorktreeSettings key={'worktrees-'+hostId} api={api} hostId={hostId} zh={zh}/>}
      <DeviceExecution key={hostId} api={api} hostId={hostId} zh={zh}/>
    </>}
    {error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
