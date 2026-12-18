import type {WorkspaceApi} from '../../api/workspace';
import english from '../../i18n/locales/en.json';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import React,{useEffect,useId,useRef,useState} from 'react';
import {ArrowLeft,ChevronRight,LoaderCircle,Terminal,X} from 'lucide-react';
import {Switch} from '@base-ui/react/switch';
import {Modal} from '../../ui/Modal';

export type RemoteProject={id:string;name:string;workdir?:string;space_id:string};
type Peer={host_id:string;name:string;reverse_connected?:boolean};
export function pairingError(error:unknown){
 const detail=workspaceError(error);
 const message=detail.replace(/^HTTP \d+[: ·]*/,'')||detail;
 const errors = ['pairingExpired','pairingDigits','pairingSelf','pairingInviteInvalid','pairingComputerUnavailable','pairingUnavailable','pairingThrottled','connectionFailed'] as const;
 const key=errors.find(key=>english[key]===message);
 return key?uiText(key):message;
}
export function RemoteConnect({api,close,connected,onPaired}:{api:WorkspaceApi;close:()=>void;connected:()=>void;onPaired:(peer:Peer)=>void}){
 const id=useId();
 const [mode,setMode]=useState<'code'|'ssh'>('code'),[code,setCode]=useState(''),[target,setTarget]=useState(''),[aliases,setAliases]=useState<string[]>([]);
 const [busy,setBusy]=useState(false),[error,setError]=useState('');
 const [allowControl,setAllowControl]=useState(false),[partial,setPartial]=useState<Peer>();
 const input=useRef<HTMLInputElement>(null),pending=useRef(false);
 const ssh=mode==='ssh';
 useEffect(()=>{if(ssh)void api<string[]>('sshAliases').then(setAliases).catch(()=>{})},[ssh,api]);

 const previousMode=useRef(mode);
 useEffect(()=>{
  if(previousMode.current===mode)return;
  previousMode.current=mode;
  input.current?.focus();
 },[mode]);
 function switchMode(){
  setMode(ssh?'code':'ssh');
  setError('');
 }
 async function connect(value=code){
  if(pending.current)return;
  pending.current=true;
  setBusy(true);
  setError('');
  try{
   const peer=ssh?await api<Peer>('pairSshPeer',{target:target.trim()}):await api<Peer>('pairCode',{code:value,allow_control:allowControl});
   connected();
   if(!ssh&&allowControl&&!peer.reverse_connected)setPartial(peer);
   else onPaired(peer);
  }catch(e){setError(pairingError(e))}
  finally{pending.current=false;setBusy(false)}
 }
 function changeCode(value:string){
  const next=value.replace(/[^0-9]/g,'').slice(0,8);
  setCode(next);
  setError('');
  if(next.length===8)void connect(next);
 }
 const status=busy?<span className="remote-progress" role="status"><LoaderCircle className="progress-spin" size={16}/>{uiText('connecting')}</span>:null;
 return <Modal className="remote-connect" aria-labelledby={id+'-title'} onClose={()=>{if(!busy)close()}}>
  <header className="remote-heading remote-simple-heading">
   {ssh&&<button type="button" className="remote-close" aria-label={uiText('useAPairingCode')} disabled={busy} onClick={switchMode}><ArrowLeft size={20}/></button>}
   <h2 id={id+'-title'}>{ssh?uiText('connectViaSSH'):uiText('addDevice')}</h2>
   <button type="button" className="remote-close" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={20}/></button>
  </header>
  {partial?<><p role="status">{uiText('reverseConnectionFailed')}</p>
   <button type="button" className="settings-button remote-submit" onClick={()=>onPaired(partial)}>{uiText('continue')}</button></>:
  <form className="settings-form remote-form" onSubmit={e=>{e.preventDefault();if(ssh?target.trim():code.length===8)void connect()}} aria-busy={busy}>
   <label className="settings-field" htmlFor={id+'-input'}>{ssh?uiText('sSHHost'):uiText('pairingCode')}{!ssh&&status}</label>
   {ssh?<>
    <input ref={input} id={id+'-input'} required placeholder="user@host" value={target} onChange={e=>{setTarget(e.target.value);setError('')}} list={aliases.length?id+'-aliases':undefined} autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={busy} aria-invalid={!!error} aria-describedby={error?id+'-error':undefined}/>
    {aliases.length>0&&<datalist id={id+'-aliases'}>{aliases.map(a=><option key={a} value={a}/>)}</datalist>}
   </>:<PairingCodeInput inputRef={input} id={id+'-input'} value={code} onChange={changeCode} disabled={busy} invalid={!!error} describedBy={error?id+'-error':undefined}/>}
   {error&&<div className="remote-failure"><p id={id+'-error'} className="settings-error" role="alert">{error}</p>
    {!ssh&&<button className="settings-button" type="submit">{uiText('retry')}</button>}</div>}
   {ssh?<button className="settings-button settings-primary remote-submit" disabled={busy||!target.trim()}>{status||(error?uiText('retry'):uiText('connect'))}</button>:<>
    <label className="remote-control-option">
     {uiText('allowRemoteControl')}
     <Switch.Root className="topic-switch" checked={allowControl} disabled={busy} onCheckedChange={setAllowControl}><Switch.Thumb/></Switch.Root>
    </label>
    <button type="button" className="remote-alternative" disabled={busy} onClick={switchMode}><Terminal size={17}/>{uiText('connectViaSSH')}<ChevronRight size={16}/></button>
   </>}
  </form>}
 </Modal>;
}

function PairingCodeInput({inputRef,id,value,onChange,disabled,invalid,describedBy}:{inputRef:React.RefObject<HTMLInputElement|null>;id:string;value:string;onChange:(value:string)=>void;disabled:boolean;invalid:boolean;describedBy?:string}){
 const [focused,setFocused]=useState(false),[selection,setSelection]=useState({start:0,end:0});
 function syncSelection(){const field=inputRef.current;if(field)setSelection({start:field.selectionStart??0,end:field.selectionEnd??0})}
 return <div className="pairing-code-field" data-disabled={disabled} data-invalid={invalid}>
  <input ref={inputRef} id={id} className="remote-code-input" required inputMode="numeric" autoComplete="one-time-code" spellCheck={false} value={value} onChange={e=>onChange(e.target.value)} onSelect={syncSelection} onFocus={()=>{setFocused(true);syncSelection()}} onBlur={()=>setFocused(false)} disabled={disabled} aria-invalid={invalid} aria-describedby={describedBy}/>
  <PairingCodeCells value={value} selection={focused&&!disabled?selection:undefined} onPick={index=>{
   const field=inputRef.current;
   if(disabled||!field)return;
   field.focus();
   const start=Math.min(index,value.length);
   field.setSelectionRange(start,Math.min(start+1,value.length));
   syncSelection();
  }}/>
 </div>;
}

export function PairingCodeCells({value,selection,onPick}:{value:string;selection?:{start:number;end:number};onPick?:(index:number)=>void}){
 return <div className="pairing-code-cells" dir="ltr" aria-hidden={onPick?true:undefined}>
  {Array.from({length:8},(_,index)=><React.Fragment key={index}>
   {index===4&&<span className="pairing-code-separator" aria-hidden="true">–</span>}
   <span className="pairing-code-cell"
    data-active={selection&&(selection.start===selection.end?index===Math.min(selection.start,7):index>=selection.start&&index<selection.end)}
    onPointerDown={onPick?e=>{e.preventDefault();onPick(index)}:undefined}
   >{value[index]||''}</span>
  </React.Fragment>)}
 </div>;
}
