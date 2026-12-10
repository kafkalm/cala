import React,{useEffect,useId,useRef,useState} from 'react';
import {ArrowLeft,ArrowRight,FolderOpen,LoaderCircle,Plus,Terminal,X} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import type {WorkspaceApi} from '../topics/AgentPicker';
export type RemoteProject={id:string;name:string;workdir?:string;space_id:string};
type Peer={host_id:string;name:string;reverse_connected?:boolean};
export function pairingError(error:unknown,zh:boolean){
 const message=(error instanceof Error?error.message:String(error)).replace(/^Error invoking remote method 'cala:spaces': (?:Error: )?/,'').replace(/^HTTP \d+[: ·]*/,'');
 const translated:Record<string,string>={'Code expired or not found':'配对码已过期或不存在','Enter an eight-digit code':'请输入 8 位配对码','Cannot pair host with itself':'这是本机的配对码，请在另一台电脑输入','Invalid or expired pairing invite':'配对码已使用或过期，请生成新码','Cala Pair is unavailable. Try again.':'暂时无法连接 Cala Pair，请重试','Too many attempts. Try again in a minute.':'尝试次数过多，请稍后重试'};
 return zh?(translated[message]||message):message;
}
export function RemoteConnect({api,zh,close,connected,openProject,onPaired,spaceId='personal'}:{api:WorkspaceApi;zh:boolean;close:()=>void;connected:()=>void;onPaired?:(peer:Peer)=>void;openProject:(host:string,project:RemoteProject)=>Promise<void>;spaceId?:string}){
 const tr=(en:string,cn:string)=>zh?cn:en,id=useId();
 const [mode,setMode]=useState<'code'|'ssh'>('code'),[code,setCode]=useState(''),[target,setTarget]=useState(''),[aliases,setAliases]=useState<string[]>([]);
 const [busy,setBusy]=useState(false),[error,setError]=useState(''),[peer,setPeer]=useState<Peer>(),[projects,setProjects]=useState<RemoteProject[]>([]),[loaded,setLoaded]=useState(false),[add,setAdd]=useState(false),[folder,setFolder]=useState('');
 const [allowControl,setAllowControl]=useState(false),[partial,setPartial]=useState<Peer>();
 const input=useRef<HTMLInputElement>(null),pending=useRef(false);
 useEffect(()=>{if(mode==='ssh')void api<string[]>('sshAliases').then(setAliases).catch(()=>{})},[mode,api]);
 async function load(p:Peer){setLoaded(false);const data=await api<{projects:RemoteProject[]}>('deviceSnapshot',{hostId:p.host_id});setProjects(data.projects.filter(project=>project.space_id===spaceId&&!project.id.startsWith('inspiration')));setLoaded(true)}
 async function reloadProjects(p:Peer){setBusy(true);setError('');try{await load(p)}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}
 async function connect(value=code){if(pending.current)return;pending.current=true;setBusy(true);setError('');try{const p=await api<Peer>(mode==='code'?'pairCode':'pairSshPeer',mode==='code'?{code:value,allow_control:allowControl}:{target:target.trim()});connected();if(allowControl&&mode==='code'&&!p.reverse_connected){setPartial(p);return}if(onPaired){onPaired(p);return}setPeer(p);await load(p)}catch(e){setError(pairingError(e,zh))}finally{pending.current=false;setBusy(false)}}
 function changeCode(value:string){const next=value.replace(/[^0-9]/g,'').slice(0,8);setCode(next);setError('');if(next.length===8)void connect(next)}

 async function open(project:RemoteProject){setBusy(true);setError('');try{await openProject(peer!.host_id,project);close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}
 return <Modal className="remote-connect" aria-labelledby={id+'-title'} onClose={()=>{if(!busy)close()}}>
  <header className="remote-heading remote-simple-heading"><h2 id={id+'-title'}>{peer?tr('Open a project','打开项目'):mode==='ssh'?tr('Connect via SSH','通过 SSH 连接'):tr('Add device','添加设备')}</h2><button type="button" className="remote-close" aria-label={tr('Close','关闭')} disabled={busy} onClick={close}><X size={20}/></button></header>
  {partial?<><p role="status">{tr("Device connected. The other device could not connect back.","已连接对方设备，但对方未能连接本机。")}</p><button type="button" className="settings-button" onClick={()=>{if(onPaired){onPaired(partial);return}setPeer(partial);setPartial(undefined);void reloadProjects(partial)}}>{tr("Continue","继续")}</button></>:peer?<>
   <div className="remote-peer"><span className="remote-online"/>{peer.name}</div>
   <div className="remote-projects">{projects.map(p=><button type="button" key={p.id} className="settings-project-item" disabled={busy} onClick={()=>void open(p)}><FolderOpen size={20}/><span><strong>{p.name}</strong><small>{p.workdir}</small></span><ArrowRight size={16}/></button>)}</div>
   {!loaded&&busy&&<span role="status">{tr('Loading projects…','正在加载项目…')}</span>}{!loaded&&!busy&&<button className="settings-button" onClick={()=>void reloadProjects(peer)}>{tr('Retry','重试')}</button>}
   {!add?<button type="button" className="remote-alternative" disabled={busy||!loaded} onClick={()=>setAdd(true)}><Plus size={16}/>{tr('Add a project','添加项目')}</button>:<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{const path=folder.trim();const p=await api<RemoteProject>('project',{hostId:peer.host_id,name:path.split('/').filter(Boolean).pop()||'Project',workdir:path,space_id:spaceId});await openProject(peer.host_id,p);close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}><label className="settings-field" htmlFor={id+'-folder'}>{tr('Remote folder','远程文件夹')}<input id={id+'-folder'} required autoFocus placeholder="/home/user/project" value={folder} onChange={e=>setFolder(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}>{tr('Open project','打开项目')}</button></form>}
  </>:<form className="settings-form remote-form" onSubmit={e=>{e.preventDefault();if(mode==='ssh'?target.trim():code.length===8)void connect()}} aria-busy={busy}>
   {mode==='code'&&<p className="remote-code-instructions">{tr('On the other device, open Cala → Settings → Devices → Allow other devices to connect.','在另一台设备打开 Cala → 设置 → 设备 → 允许其他设备连接。')}</p>}
   <label className="settings-field" htmlFor={id+'-input'}>{mode==='code'?tr('Pairing code','配对码'):tr('SSH host','SSH 主机')}</label>
   {mode==='code'?<PairingCodeInput inputRef={input} id={id+'-input'} value={code} onChange={changeCode} disabled={busy} invalid={!!error} describedBy={error?id+'-error':undefined}/>:<input ref={input} id={id+'-input'} required placeholder="user@host" value={target} onChange={e=>setTarget(e.target.value)} list={aliases.length?id+'-aliases':undefined} autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={busy}/>}
   {mode==='code'&&<label className="remote-control-option"><input type="checkbox" checked={allowControl} disabled={busy} onChange={e=>setAllowControl(e.target.checked)}/>{tr('Allow the other device to control this computer','允许对方操控本机')}</label>}
   {aliases.length>0&&<datalist id={id+'-aliases'}>{aliases.map(a=><option key={a} value={a}/>)}</datalist>}
   {(mode==='ssh'||!!error)&&<button className="settings-button settings-primary remote-submit" disabled={busy||(mode==='code'?code.length!==8:!target.trim())}>{busy?<><LoaderCircle className="setup-spin" size={16}/>{tr('Connecting…','连接中…')} {mode==='ssh'&&target.trim()}</>:<>{error?tr('Retry','重试'):tr('Connect','连接')}<ArrowRight size={16}/></>}</button>}
   {mode==='code'&&<div className="remote-code-action" role="status">{busy?<><LoaderCircle className="setup-spin" size={16}/>{tr('Connecting…','连接中…')}</>:<button type="button" className="remote-paste" onClick={()=>void navigator.clipboard.readText().then(changeCode).catch(()=>{input.current?.focus();setError(tr('Paste the code into the field.','请在输入框中粘贴配对码。'))})}>{tr('Paste code','粘贴配对码')}</button>}</div>}
   <button type="button" className="remote-alternative" disabled={busy} onClick={()=>{setMode(mode==='code'?'ssh':'code');setError('')}}>{mode==='code'?<><Terminal size={16}/>{tr('Connect via SSH','通过 SSH 连接')}</>:<><ArrowLeft size={16}/>{tr('Use a pairing code','使用配对码')}</>}</button>
  </form>}
  {error&&<p id={id+'-error'} className="settings-error" role="alert">{error}</p>}
 </Modal>;
}

function PairingCodeInput({inputRef,id,value,onChange,disabled,invalid,describedBy}:{inputRef:React.RefObject<HTMLInputElement|null>;id:string;value:string;onChange:(value:string)=>void;disabled:boolean;invalid:boolean;describedBy?:string}){
 const [focused,setFocused]=useState(false),[selection,setSelection]=useState({start:0,end:0});
 function syncSelection(){const field=inputRef.current;if(field)setSelection({start:field.selectionStart??0,end:field.selectionEnd??0})}
 return <div className="pairing-code-field" data-disabled={disabled} data-invalid={invalid}>
  <input ref={inputRef} id={id} className="remote-code-input" required inputMode="numeric" autoComplete="one-time-code" spellCheck={false} value={value} onChange={e=>onChange(e.target.value)} onSelect={syncSelection} onFocus={()=>{setFocused(true);syncSelection()}} onBlur={()=>setFocused(false)} disabled={disabled} aria-invalid={invalid} aria-describedby={describedBy}/>
  <div className="pairing-code-cells" aria-hidden="true">{Array.from({length:8},(_,index)=><React.Fragment key={index}>{index===4&&<span className="pairing-code-separator">–</span>}<span className="pairing-code-cell" data-active={focused&&!disabled&&(selection.start===selection.end?index===Math.min(selection.start,7):index>=selection.start&&index<selection.end)} onPointerDown={e=>{if(disabled)return;e.preventDefault();const field=inputRef.current;if(field){field.focus();const start=Math.min(index,value.length);field.setSelectionRange(start,Math.min(start+1,value.length));syncSelection()}}}>{value[index]||''}</span></React.Fragment>)}</div>
 </div>;
}
