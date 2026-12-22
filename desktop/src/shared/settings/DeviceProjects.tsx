import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {useEffect,useState} from 'react';
import {ArrowRight,FolderOpen,LoaderCircle,Plus} from 'lucide-react';

import {pairingError,type RemoteProject} from './RemoteConnect';

export function DeviceProjects({api,hostId,spaceId,openProject}:{api:WorkspaceApi;hostId:string;spaceId:string;openProject:(host:string,project:RemoteProject)=>Promise<void>}){
 const [projects,setProjects]=useState<RemoteProject[]>([]),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState(''),[revision,setRevision]=useState(0),[adding,setAdding]=useState(false),[folder,setFolder]=useState('');
 useEffect(()=>{let active=true;setLoading(true);setError('');void api<{projects:RemoteProject[]}>('deviceProjects',{hostId,space:spaceId}).then(data=>{if(active)setProjects(data.projects.filter(p=>p.space_id===spaceId&&!p.id.startsWith('inspiration')))}).catch(e=>{if(active)setError(pairingError(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,spaceId,revision]);
 async function open(project:RemoteProject){setBusy(true);setError('');try{await openProject(hostId,project)}catch(e){setError(pairingError(e))}finally{setBusy(false)}}
 return <section className="device-projects" aria-label={uiText('remoteProjects')} aria-busy={loading||busy}>
  {loading?<div role="status"><LoaderCircle size={18} className="progress-spin"/><span className="sr-only">{uiText('loadingLabel')}</span></div>:projects.length>0?<div className="device-project-list">{projects.map(project=><button type="button" className="settings-project-item" key={project.id} disabled={busy} onClick={()=>void open(project)}><FolderOpen size={20}/><span><strong>{project.name}</strong><small title={project.workdir}>{project.workdir}</small></span><ArrowRight size={16}/></button>)}</div>:null}
  {error&&<div role="alert" className="settings-error">{error} <button type="button" className="settings-button" onClick={()=>setRevision(v=>v+1)}>{uiText('retry')}</button></div>}
  {!loading&&!adding&&<button type="button" className="settings-button device-add-project" disabled={busy} onClick={()=>setAdding(true)}><Plus size={16}/>{uiText('openRemoteFolder')}</button>}
  {adding&&<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{const workdir=folder.trim();const project=await api<RemoteProject>('project',{hostId,workdir,name:workdir.split('/').filter(Boolean).pop()||uiText('project'),space_id:spaceId});await openProject(hostId,project)}catch(e){setError(pairingError(e))}finally{setBusy(false)}}}><label className="settings-field">{uiText('remoteFolder')}<input required autoFocus value={folder} disabled={busy} placeholder="/home/user/project" onChange={e=>setFolder(e.target.value)}/></label><div className="settings-row-actions"><button className="settings-button settings-primary" disabled={busy||!folder.trim()}>{uiText('openProject')}</button><button type="button" className="settings-button settings-cancel" disabled={busy} onClick={()=>setAdding(false)}>{uiText('cancelEdit')}</button></div></form>}
 </section>;
}
