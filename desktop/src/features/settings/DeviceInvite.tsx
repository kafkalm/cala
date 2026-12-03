import React,{useEffect,useState} from 'react';
import QRCode from 'qrcode';
import {Copy,RefreshCw} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';
type Invite={qr_payload:{host_id:string;code:string;local_url:string;remote_url?:string|null};expires_at:number};
export function DeviceInvite({api,zh}:{api:WorkspaceApi;zh:boolean}){
 const [local,setLocal]=useState(''),[remote,setRemote]=useState(''),[invite,setInvite]=useState<Invite>(),[qr,setQr]=useState(''),[now,setNow]=useState(Date.now()),[busy,setBusy]=useState(false),[error,setError]=useState(''),[copied,setCopied]=useState(false);
 useEffect(()=>{let active=true;api<{local_url:string|null;remote_url:string|null}>('pairingEndpoints').then(v=>{if(active){setLocal(v.local_url||'');setRemote(v.remote_url||'')}}).catch(e=>{if(active)setError(String(e))});const timer=setInterval(()=>setNow(Date.now()),1000);return()=>{active=false;clearInterval(timer)}},[api]);
 const [mobile,setMobile]=useState(false),[useRemote,setUseRemote]=useState(false);
 const mobileLink=invite&&((useRemote&&invite.qr_payload.remote_url)||invite.qr_payload.local_url)+'/mobile#'+new URLSearchParams({code:invite.qr_payload.code,host_id:invite.qr_payload.host_id,local_url:invite.qr_payload.local_url,...(invite.qr_payload.remote_url?{remote_url:invite.qr_payload.remote_url}:{})});
 useEffect(()=>{if(!invite)return;let active=true;
   QRCode.toDataURL(mobile&&mobileLink?mobileLink:JSON.stringify(invite.qr_payload),{width:180,margin:2,errorCorrectionLevel:'M'})
     .then(image=>{if(active)setQr(image)}).catch(e=>{if(active)setError(String(e))});
   return ()=>{active=false};
 },[invite,mobile,mobileLink]);
 const remaining=invite?Math.max(0,Math.ceil(invite.expires_at-now/1000)):0;
 return <form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');setInvite(undefined);setQr('');setCopied(false);try{await api('savePairingEndpoints',{local_url:local.trim(),remote_url:remote.trim()||null});const result=await api<Invite>('pairingInvite');setInvite(result);setNow(Date.now())}catch(e){setError(String(e))}finally{setBusy(false)}}}>
 <label className="settings-field">{zh?'局域网地址':'Local URL'}<input required type="url" value={local} placeholder="http://192.168.1.10:4318" onChange={e=>setLocal(e.target.value)} disabled={busy}/></label><label className="settings-field">{zh?'远程地址':'Remote URL'}<input type="url" value={remote} placeholder="https://" onChange={e=>setRemote(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}><RefreshCw size={15}/>{zh?'生成邀请':'Generate invitation'}</button>
 {invite&&!window.calaSpaces&&<p role="status">{zh?'演示邀请 · 无法用于真实配对':'Demo invitation · cannot pair real devices'}</p>}{invite&&<div className="device-invite-result">{remaining>0&&qr&&<img width={180} height={180} src={qr} alt={mobile?(zh?'Cala 手机配对二维码':'Cala phone pairing QR code'):(zh?'设备配对二维码':'Device pairing QR code')}/>}<div>{remaining>0&&<button type="button" className="settings-button" onClick={()=>{setQr('');setCopied(false);setMobile(!mobile)}}>{mobile?(zh?'显示 Core 邀请':'Show Core invitation'):(zh?'显示手机二维码':'Show phone QR')}</button>}{remaining>0&&mobile&&invite.qr_payload.remote_url&&<button type="button" className="settings-button" onClick={()=>{setQr('');setCopied(false);setUseRemote(!useRemote)}}>{useRemote?(zh?'切换到局域网地址':'Use local URL'):(zh?'切换到远程地址':'Use remote URL')}</button>}<output>{remaining?`${Math.floor(remaining/60)}:${String(remaining%60).padStart(2,'0')}`:zh?'邀请已过期':'Invitation expired'}</output><button type="button" className="settings-button" disabled={!remaining} onClick={async()=>{try{await navigator.clipboard.writeText(mobile&&mobileLink?mobileLink:JSON.stringify(invite.qr_payload));setCopied(true)}catch(e){setError(String(e))}}}><Copy size={15}/>{copied?(zh?'已复制':'Copied'):mobile?(zh?'复制手机链接':'Copy phone link'):(zh?'复制邀请':'Copy invitation')}</button></div></div>}{error&&<p role="alert" className="settings-error">{error}</p>}
 </form>;
}
