import {uiText} from '../../i18n';
import React,{useEffect,useId,useState} from 'react';
import {Check,CircleX,Copy,LoaderCircle,Monitor,Plus,RefreshCw,X} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {Modal} from '../../ui/Modal';
import {mobileDeviceToken} from '../../api/mobileHost';
import {PairingCodeCells,pairingError} from './RemoteConnect';
const codeLifetime=300;
type Code={code?:string;expires_at?:number;state:string;host_name?:string;paired_name?:string};
type Props={api:WorkspaceApi;close:()=>void;hostId?:string;name?:string};
export function DeviceInvite({api,close,hostId='',name}:Props){
 const delegated=!!hostId||!!mobileDeviceToken();
 const title=delegated?(uiText('inviteNewDevice')):(uiText('allowOtherDevicesToConnect'));
 const id=useId();
 const [code,setCode]=useState<Code>(),[now,setNow]=useState(Date.now()),[busy,setBusy]=useState(true),[error,setError]=useState(''),[copied,setCopied]=useState(false),[configure,setConfigure]=useState(false),[local,setLocal]=useState(''),[remote,setRemote]=useState('');
 async function copyCode(){
  setError('');
  try{
   if(!navigator.clipboard)throw Error(uiText('selectCodeToCopy'));
   await navigator.clipboard.writeText(code!.code!);
   setCopied(true);
  }catch(e){setError(String(e))}
 }
 async function generate(){setBusy(true);setError('');setCopied(false);try{const row=await api<Code>('createPairingCode',{hostId});setCode(row);setConfigure(false);setNow(Date.now())}catch(e){const message=pairingError(e);if(!delegated&&message.includes('Configure pairing endpoints first')){setConfigure(true);setError('')}else setError(delegated&&/Manage devices on the host|Unsupported peer route/.test(message)?uiText('updateRemoteCala'):message)}finally{setBusy(false)}}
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
  <header className="remote-heading"><div className="remote-symbol"><Monitor size={20}/></div><h2>{hostName}</h2><button className="remote-close" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={20}/></button></header>
  {configure?<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{await api('savePairingEndpoints',{local_url:local.trim(),remote_url:remote.trim()||null});await generate()}catch(e){setError(pairingError(e))}finally{setBusy(false)}}}>
   <label className="settings-field" htmlFor={id+'-local'}>{uiText('localNetworkAddress')}<input id={id+'-local'} type="url" required placeholder="http://192.168.1.10:4318" value={local} onChange={e=>setLocal(e.target.value)} disabled={busy}/></label>
   <label className="settings-field" htmlFor={id+'-remote'}>{uiText('remoteAddressOptional')}<input id={id+'-remote'} type="url" placeholder="https://" value={remote} onChange={e=>setRemote(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}>{uiText('generateCode')}</button>
  </form>:<>
   <div className="remote-code-display" role="status" aria-label={uiText('pairingCode')}>
    {busy?<LoaderCircle className="setup-spin"/>:active?<PairingCodeCells value={code.code!}/>:
     <span className="remote-code-state">{paired?<><Check size={20}/>{[code.paired_name,uiText('connected')].filter(Boolean).join(' ')}</>:code?.expires_at?uiText('codeExpired'):uiText('noActiveCode')}</span>}
   </div>
   <div className="remote-expiry">
    {active&&!busy&&<>
     <div className="remote-expiry-track" role="progressbar" aria-label={uiText('timeRemaining')}
      aria-valuemin={0} aria-valuemax={codeLifetime} aria-valuenow={remaining} aria-valuetext={time}>
      <span style={{'--remaining':remaining/codeLifetime} as React.CSSProperties}/>
     </div>
     <span aria-hidden="true">{time}</span>
    </>}
   </div>
   <div className="remote-actions">
    <button className="settings-button" disabled={busy} onClick={active?copyCode:paired?close:generate}>
     {active?<>{copied?<Check size={16}/>:<Copy size={16}/>}{copied?uiText('copied'):uiText('copyCode')}</>:paired?<><Check size={16}/>{uiText('boardDone')}</>:<><RefreshCw size={16}/>{uiText('generateCode')}</>}
    </button>
    {paired&&<button className="settings-button" disabled={busy} onClick={generate}><Plus size={16}/>{uiText('inviteAgain')}</button>}
    {active&&<button className="settings-button" disabled={busy} onClick={async()=>{setBusy(true);try{await api('cancelPairingCode',{hostId});close()}catch(e){setError(pairingError(e))}finally{setBusy(false)}}}><CircleX size={16}/>{uiText('cancelPairing')}</button>}
   </div>
  </>}
  {error&&<p role="alert" className="settings-error">{error}</p>}
 </div></Modal>;
}
