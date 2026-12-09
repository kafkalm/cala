import React,{useEffect,useId,useState} from 'react';
import {Check,Copy,LoaderCircle,Monitor,RefreshCw,X} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {pairingError} from './RemoteConnect';
type Code={code?:string;expires_at?:number;state:string};
export function DeviceInvite({api,zh,close}:{api:WorkspaceApi;zh:boolean;close:()=>void}){
 const tr=(en:string,cn:string)=>zh?cn:en,id=useId();
 const [code,setCode]=useState<Code>(),[now,setNow]=useState(Date.now()),[busy,setBusy]=useState(false),[error,setError]=useState(''),[copied,setCopied]=useState(false),[configure,setConfigure]=useState(false),[local,setLocal]=useState(''),[remote,setRemote]=useState('');
 async function generate(){setBusy(true);setError('');setCopied(false);try{const row=await api<Code>('createPairingCode');setCode(row);setConfigure(false);setNow(Date.now())}catch(e){const message=pairingError(e,zh);if(message.includes('Configure pairing endpoints first')){setConfigure(true);setError('')}else setError(message)}finally{setBusy(false)}}
 useEffect(()=>{let active=true;void api<Code>('pairingCode').then(row=>{if(!active)return;if(row.state==='active')setCode(row);else void generate()}).catch(e=>{if(active)setError(pairingError(e,zh))});const timer=setInterval(()=>setNow(Date.now()),1000);return()=>{active=false;clearInterval(timer)}},[api]);
 useEffect(()=>{if(code?.state!=='active')return;let active=true;const timer=setInterval(()=>void api<Code>('pairingCode').then(row=>{if(active&&row.state!=='active')setCode(row)}).catch(()=>{}),2000);return()=>{active=false;clearInterval(timer)}},[api,code?.state]);
 const remaining=Math.max(0,Math.ceil((code?.expires_at||0)-now/1000));
 const active=code?.state==='active'&&remaining>0;
 return <div className="remote-allow">
  <header className="remote-heading"><div className="remote-symbol"><Monitor size={24}/></div><button className="remote-close" aria-label={tr('Close','关闭')} disabled={busy} onClick={close}><X size={20}/></button></header>
  <h2>{tr('Allow other devices to connect','允许其他设备连接')}</h2>
  {configure?<form className="settings-form" onSubmit={async e=>{e.preventDefault();setBusy(true);setError('');try{await api('savePairingEndpoints',{local_url:local.trim(),remote_url:remote.trim()||null});await generate()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}>
   <label className="settings-field" htmlFor={id+'-local'}>{tr('Local network address','局域网地址')}<input id={id+'-local'} type="url" required placeholder="http://192.168.1.10:4318" value={local} onChange={e=>setLocal(e.target.value)} disabled={busy}/></label>
   <label className="settings-field" htmlFor={id+'-remote'}>{tr('Remote address (optional)','远程地址（可选）')}<input id={id+'-remote'} type="url" placeholder="https://" value={remote} onChange={e=>setRemote(e.target.value)} disabled={busy}/></label><button className="settings-button settings-primary" disabled={busy}>{tr('Generate code','生成配对码')}</button>
  </form>:<>
   <div className="remote-code-display" aria-label={tr('Pairing code','配对码')}>{busy?<LoaderCircle className="setup-spin"/>:active?<>{code.code?.slice(0,4)}<span>—</span>{code.code?.slice(4)}</>:<span className="remote-code-state">{code?.state==='paired'?tr('Connected','已连接'):code?.expires_at?tr('Code expired','配对码已过期'):tr('No active code','暂无配对码')}</span>}</div>
   {active&&<output className="remote-expiry">{Math.floor(remaining/60)}:{String(remaining%60).padStart(2,'0')}</output>}
   <div className="remote-actions"><button className="settings-button settings-primary" disabled={busy} onClick={()=>active?void navigator.clipboard.writeText(code.code!).then(()=>setCopied(true)).catch(e=>setError(String(e))):void generate()}>{active?copied?<Check size={16}/>:<Copy size={16}/>:<RefreshCw size={16}/>} {active?(copied?tr('Copied','已复制'):tr('Copy code','复制配对码')):tr('Generate code','生成配对码')}</button>
   {active&&<button className="settings-button" disabled={busy} onClick={async()=>{setBusy(true);try{await api('cancelPairingCode');close()}catch(e){setError(pairingError(e,zh))}finally{setBusy(false)}}}>{tr('Cancel pairing','取消配对')}</button>}</div>
  </>}
  {error&&<p role="alert" className="settings-error">{error}</p>}
 </div>;
}
