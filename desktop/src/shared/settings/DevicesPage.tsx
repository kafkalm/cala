import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {canManageDevices} from '../../api/host';
import { Switch } from '@base-ui/react/switch';
import {MeshInfo} from './PairingMode';
import {ConfirmAction} from '../../ui/ConfirmAction';
import {DeviceMap,type MapPeer} from './DeviceMap';
import {DeviceProjects} from './DeviceProjects';
import {RemoteConnect,type RemoteProject} from './RemoteConnect';
import {DeviceInvite} from './DeviceInvite';
import type {DeviceToolsProps} from './DeviceGit';
import {SessionRetention} from './SessionRetention';
import {DeviceExecution,type KeepAwake} from './DeviceExecution';
import {RemoteAccess} from './RemoteAccess';
import React,{useEffect,useState} from 'react';
import {KeyRound,Monitor,Plus,RefreshCw} from 'lucide-react';


type Peer={host_id:string;name:string;state:string};
type Device={online?:boolean;mobile_model?:string|null;mesh?:boolean;id:string;name:string;host_id?:string|null};
type DevicesPageProps = {
  api: WorkspaceApi;
  openProject: (host: string, project: RemoteProject) => Promise<void>;
  spaceId: string;
  tools: React.ComponentType<DeviceToolsProps>;
  PairingMark?: React.ComponentProps<typeof DeviceInvite>['PairingMark'];
};

export function DevicesPage({ api, openProject, spaceId, tools: Tools, PairingMark }: DevicesPageProps) {
  const hostControls=canManageDevices();
  const [peers,setPeers]=useState<Peer[]>([]),[hostId,setHostId]=useState('');
  const [awake,setAwake]=useState<KeepAwake>();
  const [devices,setDevices]=useState<Device[]>([]),[pairing,setPairing]=useState(false);
  const [invite,setInvite]=useState<Pick<Peer,'host_id'|'name'>>();
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{if(!hostControls||busy)return;let active=true,timer:ReturnType<typeof setTimeout>;async function refreshPeers(){let delay=5000;try{const [result,incoming]=await Promise.all([api<{peers:Peer[]}>('peers'),api<{devices:Device[];keep_awake?:KeepAwake}>('devices')]);if(active){setPeers(result.peers);setDevices(incoming.devices);setAwake(incoming.keep_awake);
    setHostId(id=>result.peers.some(peer=>peer.host_id===id)||incoming.devices.some(device=>(device.host_id||('grant:'+device.id))===id)?id:'');
    if(result.peers.some(peer=>peer.state==='connecting'))delay=1000}}catch(e){if(active)setError(String(e))}finally{if(active)timer=setTimeout(refreshPeers,delay)}}void refreshPeers();return()=>{active=false;clearTimeout(timer)}},[api,revision,hostControls,busy]);
  async function perform(action:()=>Promise<void>){setBusy(true);setError('');try{await action()}finally{setRevision(v=>v+1);setBusy(false)}}
  function closeAllow(){setInvite(undefined);setRevision(v=>v+1)}
  const island=<Monitor size={24} aria-hidden="true"/>;
  const byHost=new Map<string,MapPeer>(peers.map(peer=>[peer.host_id,{...peer,outgoing:true,grants:[]}]));
  for(const device of devices){
    const key=device.host_id||('grant:'+device.id);
    const relation=byHost.get(key)??{host_id:key,mobile_model:device.mobile_model,name:device.name,state:device.online?'online':'unknown',outgoing:false,grants:[]};
    relation.grants.push(device.id);
    byHost.set(key,relation);
  }
  const relations=Array.from(byHost.values());
  const selected=relations.find(p=>p.host_id===hostId);
  const remoteOnline=selected?.outgoing&&selected.state==='online';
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
    {invite&&<DeviceInvite PairingMark={PairingMark} api={api} close={closeAllow} hostId={invite.host_id} name={invite.name}/>}
    <DeviceMap api={api} peers={relations} selected={hostId} select={setHostId} disabled={busy}/>
    {hostControls&&!hostId&&<RemoteAccess api={api} revision={revision}/>}
    {selected&&<section className="device-selected"><header><div>{island}<h2>{selected.name}</h2></div><div>
      {selected.grants.length>0&&<div className="remote-control-option">{uiText('calaMesh')}<MeshInfo/><Switch.Root aria-label={uiText('calaMesh')} className="topic-switch" checked={selected.grants.every(id=>devices.some(d=>d.id===id&&d.mesh))} disabled={busy} onCheckedChange={mesh=>void perform(async()=>{
        for(const id of selected.grants){
          await api('meshGrant',{id,mesh});
          setDevices(rows=>rows.map(d=>d.id===id?{...d,mesh}:d));
        }
      }).catch(e=>setError(String(e)))}><Switch.Thumb/></Switch.Root></div>}
      {remoteOnline&&<button className="settings-button" aria-haspopup="dialog" disabled={busy} onClick={()=>setInvite(selected)}>{uiText('inviteNewDevice')}</button>}
      {selected.outgoing&&<ConfirmAction key={hostId+'-out'} name={selected.name} label={uiText('unpairFromDevice')} busy={busy} confirm={()=>perform(async()=>{await api('removePeer',{id:hostId,grantId:selected.device_id});setHostId('')})}/>}{selected.grants.length>0&&<ConfirmAction key={hostId+'-in'} name={selected.name} label={uiText('revokeAccess')} busy={busy} confirm={()=>perform(async()=>{for(const id of selected.grants){await api('revokeDevice',{id});setDevices(rows=>rows.filter(device=>device.id!==id))}setHostId('')})}/>}</div></header>{remoteOnline&&<DeviceProjects key={hostId} api={api} hostId={hostId} spaceId={spaceId} openProject={openProject}/>}</section>}
    {(!hostId||remoteOnline)&&<>
      <Tools key={'tools-'+hostId} api={api} hostId={hostId}/>
      <SessionRetention key={'retention-'+hostId} api={api} hostId={hostId}/>
      <DeviceExecution key={hostId} api={api} hostId={hostId}
        awake={hostControls && !hostId && awake ? {...awake,busy,save:enabled=>perform(async()=>{
          setAwake(await api<KeepAwake>('saveKeepAwake',{enabled}));
        })} : undefined}/>
    </>}
    {error&&<p role="alert" className="settings-error">{error}</p>}
  </div>;
}
