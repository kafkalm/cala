import React,{useEffect,useId,useRef,useState} from 'react';
import {ArrowLeft,ArrowRight,Check,FolderOpen,LoaderCircle,Monitor,Plus,Terminal,X} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import type {WorkspaceApi} from '../topics/AgentPicker';
export type RemoteProject={id:string;name:string;workdir?:string;space_id:string};
type Peer={host_id:string;name:string};
export function pairingError(error:unknown,zh:boolean){
 const message=(error instanceof Error?error.message:String(error)).replace(/^Error invoking remote method 'cala:spaces': (?:Error: )?/,'').replace(/^HTTP \d+[: ·]*/,'');
 const translated:Record<string,string>={'Code expired or not found':'配对码已过期或不存在','Enter an eight-digit code':'请输入 8 位配对码','Cannot pair host with itself':'这是本机的配对码，请在另一台电脑输入','Invalid or expired pairing invite':'配对码已使用或过期，请生成新码','Cala Pair is unavailable. Try again.':'暂时无法连接 Cala Pair，请重试','Too many attempts. Try again in a minute.':'尝试次数过多，请稍后重试'};
 return zh?(translated[message]||message):message;
}
export function RemoteConnect({api,zh,close,connected,openProject,spaceId='personal'}:{api:WorkspaceApi;zh:boolean;close:()=>void;connected:()=>void;openProject:(host:string,project:RemoteProject)=>Promise<void>;spaceId?:string}){
 const tr=(en:string,cn:string)=>zh?cn:en,id=useId();
 const [mode,setMode]=useState<'code'|'ssh'>('code'),[code,setCode]=useState(''),[target,setTarget]=useState(''),[aliases,setAliases]=useState<string[]>([]);
 const [busy,setBusy]=useState(false),[error,setError]=useState(''),[peer,setPeer]=useState<Peer>(),[projects,setProjects]=useState<RemoteProject[]>([]),[loaded,setLoaded]=useState(false),[add,setAdd]=useState(false),[folder,setFolder]=useState('');
 const input=useRef<HTMLInputElement>(null);
 useEffect(()=>{input.current?.focus()},[mode]);
 useEffect(()=>{if(mode==='ssh')void api<string[]>('sshAliases').then(setAliases).catch(()=>{})},[mode,api]);
 async function load(p:Peer){setLoaded(false);const data=await api<{projects:RemoteProject[]}>('deviceSnapshot',{hostId:p.host_id});setProjects(data.projects.filter(project=>project.space_id===spaceId&&!project.id.startsWith('inspiration')));setLoaded(true)}
 async function connect(e:React.FormEvent){e.preventDefault();setBusy(true);setError('');try{const p=await api<Peer>(mode==='code'?'pairCode':'pairSshPeer',mode==='code'?{code}:{target:target.trim()});setPeer(p);connected();await load(p)}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}
 async function open(project:RemoteProject){setBusy(true);setError('');try{await openProject(peer!.host_id,project);close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}
 return <Modal className="remote-connect" aria-labelledby={id+'-title'} onClose={()=>{if(!busy)close()}}>
  <header className="remote-heading"><div className="remote-symbol">{peer?<Check size={24}/>:mode==='ssh'?<Terminal size={24}/>:<Monitor size={24}/>}</div><button type="button" className="remote-close" aria-label={tr('Close','关闭')} disabled={busy} onClick={close}><X size={20}/></button></header>
  <h2 id={id+'-title'}>{peer?tr('Open a project','打开项目'):mode==='ssh'?tr('Connect via SSH','通过 SSH 连接'):tr('Add a computer','添加电脑')}</h2>
  {peer?<>
   <div className="remote-peer"><span className="remote-online"/>{peer.name}</div>
   <div className="remote-projects">{projects.map(p=><button type="button" key={p.id} className="settings-project-item" disabled={busy} onClick={()=>void open(p)}><FolderOpen size={20}/><span><strong>{p.name}</strong><small>{p.workdir}</small></span><ArrowRight size={16}/></button>)}</div>
   {!loaded&&!busy&&<button className="settings-button" onClick={()=>{setBusy(true);setError('');void load(peer).catch(e=>setError(pairingError(e,zh))).finally(()=>setBusy(false))}}>{tr('Retry','重试')}</button>}
   {!add?<button type="button" className="remote-alternative" disabled={busy||!loaded} onClick={()=>setAdd(true)}><Plus size={16}/>{tr('Add a project','添加项目')}</button>:<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{const path=folder.trim();const p=await api<RemoteProject>('project',{hostId:peer.host_id,name:path.split('/').filter(Boolean).pop()||'Project',workdir:path,space_id:spaceId});await openProject(peer.host_id,p);close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}><label className="settings-field" htmlFor={id+'-folder'}>{tr('Remote folder','远程文件夹')}<input id={id+'-folder'} required autoFocus placeholder="/home/user/project" value={folder} onChange={e=>setFolder(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}>{tr('Open project','打开项目')}</button></form>}
  </>:<form className="settings-form remote-form" onSubmit={connect} aria-busy={busy}>
   <label className="settings-field" htmlFor={id+'-input'}>{mode==='code'?tr('Pairing code','配对码'):tr('SSH host','SSH 主机')}</label>
   {mode==='code'?<input ref={input} id={id+'-input'} className="remote-code-input" autoFocus required inputMode="numeric" autoComplete="one-time-code" placeholder="0000 0000" value={code.length>4?code.slice(0,4)+' '+code.slice(4):code} onChange={e=>{setCode(e.target.value.replace(/[\s-]/g,'').replace(/[^0-9]/g,'').slice(0,8));setError('')}} disabled={busy} aria-invalid={!!error} aria-describedby={error?id+'-error':undefined}/>:<input ref={input} id={id+'-input'} required placeholder="user@host" value={target} onChange={e=>setTarget(e.target.value)} list={aliases.length?id+'-aliases':undefined} autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={busy}/>}
   {aliases.length>0&&<datalist id={id+'-aliases'}>{aliases.map(a=><option key={a} value={a}/>)}</datalist>}
   <button className="settings-button settings-primary remote-submit" disabled={busy||(mode==='code'?code.length!==8:!target.trim())}>{busy?<><LoaderCircle className="setup-spin" size={16}/>{tr('Connecting…','连接中…')}</>:<>{tr('Connect','连接')}<ArrowRight size={16}/></>}</button>
   <button type="button" className="remote-alternative" disabled={busy} onClick={()=>{setMode(mode==='code'?'ssh':'code');setError('')}}>{mode==='code'?<><Terminal size={16}/>{tr('Connect via SSH','通过 SSH 连接')}</>:<><ArrowLeft size={16}/>{tr('Use a pairing code','使用配对码')}</>}</button>
  </form>}
  {error&&<p id={id+'-error'} className="settings-error" role="alert">{error}</p>}
 </Modal>;
}
