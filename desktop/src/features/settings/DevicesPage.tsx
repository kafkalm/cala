import {uiText} from '../../i18n';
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
import {KeyRound,Monitor,Plus,RefreshCw} from 'lucide-react';
import {type WorkspaceApi} from '../topics/AgentPicker';

type Peer={host_id:string;name:string;state:string};
type Device={id:string;name:string;host_id?:string|null};
export function DevicesPage({api,openProject,spaceId,compact}:{compact?:boolean;api:WorkspaceApi;openProject:(host:string,project:RemoteProject)=>Promise<void>;spaceId:string}) {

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
  return <div className="settings-page-content device-settings">
    <header className="settings-page-heading device-page-heading">
      <h1>{uiText('devices')}</h1>
      <div className="settings-row-actions">
        {hostControls&&<button type="button" className="settings-button settings-refresh" disabled={busy}
          aria-label={uiText('refreshDevices')} onClick={()=>setRevision(v=>v+1)}><RefreshCw size={16}/></button>}
        {!hostId&&<button type="button" className="settings-button" aria-haspopup="dialog"
          title={hostControls?uiText('allowOtherDevicesToConnect'):undefined} onClick={()=>setInvite({host_id:'',name:''})}>
          <KeyRound size={15} aria-hidden="true"/>{uiText(hostControls?'pairingCode':'inviteNewDevice')}
        </button>}
        {hostControls&&<button type="button" className="settings-button" aria-haspopup="dialog" disabled={busy}
          onClick={()=>setPairing(true)}><Plus size={16} aria-hidden="true"/>{uiText('addDevice')}</button>}
      </div>
    </header>
    {pairing&&<RemoteConnect api={api} close={()=>setPairing(false)} connected={()=>setRevision(v=>v+1)} onPaired={peer=>{setPeers(rows=>[...rows.filter(row=>row.host_id!==peer.host_id),{...peer,state:'connecting'}]);setHostId(peer.host_id);setPairing(false)}}/>}
    {invite&&<DeviceInvite api={api} close={closeAllow} hostId={invite.host_id} name={invite.name}/>}
    <DeviceMap api={api} peers={relations} selected={hostId} select={setHostId} disabled={busy}/>
    {selected&&<section className="device-selected"><header><div>{island}<h2>{selected.name}</h2></div><div>
      {selected.outgoing&&selected.state==='online'&&<button className="settings-button" aria-haspopup="dialog" disabled={busy} onClick={()=>setInvite(selected)}>{uiText('inviteNewDevice')}</button>}
      {selected.outgoing&&<ConfirmAction key={hostId+'-out'} name={selected.name} label={uiText('unpairFromDevice')} busy={busy} confirm={()=>perform(async()=>{await api('removePeer',{id:hostId,grantId:selected.device_id});setHostId('')})}/>}{selected.grants.length>0&&<ConfirmAction key={hostId+'-in'} name={selected.name} label={uiText('revokeAccess')} busy={busy} confirm={()=>perform(async()=>{for(const id of selected.grants){await api('revokeDevice',{id});setDevices(rows=>rows.filter(device=>device.id!==id))}setHostId('')})}/>}</div></header>{selected.state==='online'&&<DeviceProjects key={hostId} api={api} hostId={hostId} spaceId={spaceId} openProject={openProject}/>}</section>}
    {(!hostId||selected?.state==='online')&&<>
      <DeviceGit key={'git-'+hostId} api={api} hostId={hostId}/>
      {!compact&&<WorktreeSettings key={'worktrees-'+hostId} api={api} hostId={hostId}/>}
      <DeviceExecution key={hostId} api={api} hostId={hostId}/>
    </>}
    {error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
