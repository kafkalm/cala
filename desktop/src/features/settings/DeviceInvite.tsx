import React,{useEffect,useId,useState} from 'react';
import {Check,CircleX,Copy,LoaderCircle,Monitor,Plus,RefreshCw,X} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {Modal} from '../../ui/Modal';
import {mobileDeviceToken} from '../../api/mobileHost';
import {PairingCodeCells,pairingError} from './RemoteConnect';
const codeLifetime=300;
type Code={code?:string;expires_at?:number;state:string;host_name?:string;paired_name?:string};
type Props={api:WorkspaceApi;zh:boolean;close:()=>void;hostId?:string;name?:string};
export function DeviceInvite({api,zh,close,hostId='',name}:Props){
 const delegated=!!hostId||!!mobileDeviceToken();
 const title=delegated?(zh?'邀请新设备':'Invite new device'):(zh?'允许其他设备连接':'Allow other devices to connect');
 const tr=(en:string,cn:string)=>zh?cn:en,id=useId();
 const [code,setCode]=useState<Code>(),[now,setNow]=useState(Date.now()),[busy,setBusy]=useState(true),[error,setError]=useState(''),[copied,setCopied]=useState(false),[configure,setConfigure]=useState(false),[local,setLocal]=useState(''),[remote,setRemote]=useState('');
 async function copyCode(){
  setError('');
  try{
   if(!navigator.clipboard)throw Error(tr('Select the code to copy it','请选中配对码手动复制'));
   await navigator.clipboard.writeText(code!.code!);
   setCopied(true);
  }catch(e){setError(String(e))}
 }
 async function generate(){setBusy(true);setError('');setCopied(false);try{const row=await api<Code>('createPairingCode',{hostId});setCode(row);setConfigure(false);setNow(Date.now())}catch(e){const message=pairingError(e,zh);if(!delegated&&message.includes('Configure pairing endpoints first')){setConfigure(true);setError('')}else setError(delegated&&/Manage devices on the host|Unsupported peer route/.test(message)?tr('Update Cala on the remote computer','请更新远程电脑上的 Cala'):message)}finally{setBusy(false)}}
 useEffect(()=>{
  void generate();
  const timer=setInterval(()=>setNow(Date.now()),1000);
  return()=>clearInterval(timer);
 },[api,hostId]);
 useEffect(()=>{
  if(code?.state!=='active'||busy)return;
  let stopped=false,timer:ReturnType<typeof setTimeout>;
  async function poll(){
   try{
    const row=await api<Code>('pairingCode',{hostId});
    if(stopped)return;
    if(row.state!=='active'||row.code!==code?.code){setCode(row);setCopied(false);return}
   }catch{/* Retry on the next tick after a temporary disconnect. */}
   if(!stopped)timer=setTimeout(poll,2000);
  }
  timer=setTimeout(poll,2000);
  return()=>{stopped=true;clearTimeout(timer)};
 },[api,hostId,code,busy]);
 const remaining=Math.min(codeLifetime,Math.max(0,Math.ceil((code?.expires_at||0)-now/1000)));
 const active=code?.state==='active'&&remaining>0;
 const time=[Math.floor(remaining/60),remaining%60].map(n=>String(n).padStart(2,'0')).join(':');
 const paired=code?.state==='paired';
 const hostName=name||code?.host_name||title;
 return <Modal className="remote-connect" aria-label={title} onClose={close}>
 <div className="remote-allow">
  <header className="remote-heading"><div className="remote-symbol"><Monitor size={20}/></div><h2>{hostName}</h2><button className="remote-close" aria-label={tr('Close','关闭')} disabled={busy} onClick={close}><X size={20}/></button></header>
  {configure?<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{await api('savePairingEndpoints',{local_url:local.trim(),remote_url:remote.trim()||null});await generate()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}>
   <label className="settings-field" htmlFor={id+'-local'}>{tr('Local network address','局域网地址')}<input id={id+'-local'} type="url" required placeholder="http://192.168.1.10:4318" value={local} onChange={e=>setLocal(e.target.value)} disabled={busy}/></label>
   <label className="settings-field" htmlFor={id+'-remote'}>{tr('Remote address (optional)','远程地址（可选）')}<input id={id+'-remote'} type="url" placeholder="https://" value={remote} onChange={e=>setRemote(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}>{tr('Generate code','生成配对码')}</button>
  </form>:<>
   <div className="remote-code-display" role="status" aria-label={tr('Pairing code','配对码')}>
    {busy?<LoaderCircle className="setup-spin"/>:active?<PairingCodeCells value={code.code!}/>:
     <span className="remote-code-state">{paired?<><Check size={20}/>{[code.paired_name,tr('Connected','已连接')].filter(Boolean).join(' ')}</>:code?.expires_at?tr('Code expired','配对码已过期'):tr('No active code','暂无配对码')}</span>}
   </div>
   <div className="remote-expiry">
    {active&&!busy&&<>
     <div className="remote-expiry-track" role="progressbar" aria-label={tr('Time remaining','剩余时间')}
      aria-valuemin={0} aria-valuemax={codeLifetime} aria-valuenow={remaining} aria-valuetext={time}>
      <span style={{'--remaining':remaining/codeLifetime} as React.CSSProperties}/>
     </div>
     <span aria-hidden="true">{time}</span>
    </>}
   </div>
   <div className="remote-actions">
    <button className="settings-button" disabled={busy} onClick={active?copyCode:paired?close:generate}>
     {active?<>{copied?<Check size={16}/>:<Copy size={16}/>}{copied?tr('Copied','已复制'):tr('Copy code','复制配对码')}</>:paired?<><Check size={16}/>{tr('Done','完成')}</>:<><RefreshCw size={16}/>{tr('Generate code','生成配对码')}</>}
    </button>
    {paired&&<button className="settings-button" disabled={busy} onClick={generate}><Plus size={16}/>{tr('Invite again','继续邀请')}</button>}
    {active&&<button className="settings-button" disabled={busy} onClick={async()=>{setBusy(true);try{await api('cancelPairingCode',{hostId});close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}><CircleX size={16}/>{tr('Cancel pairing','取消配对')}</button>}
   </div>
  </>}
  {error&&<p role="alert" className="settings-error">{error}</p>}
 </div></Modal>;
}
