import {uiText} from '../i18n';
import {type ReactNode,useRef,useState} from 'react';

export function ConfirmAction({label,name,busy,confirm,icon}:{
  label:string;name:string;busy:boolean;icon?:ReactNode;confirm:()=>Promise<void>;
}){
  const [asking,setAsking]=useState(false);
  const [error,setError]=useState('');
  const trigger=useRef<HTMLButtonElement>(null);
  function cancel(){
    setError('');setAsking(false);
    requestAnimationFrame(()=>trigger.current?.focus());
  }
  if(!asking)return <button ref={trigger} type="button" className={icon?'am-icon am-remove':'settings-button settings-destructive'}
    aria-label={icon?label+' · '+name:undefined} title={icon?label:undefined} disabled={busy} onClick={()=>setAsking(true)}>{icon??label}</button>;
  return <span className="settings-row-actions" onKeyDown={e=>{if(e.key==='Escape'&&!busy){e.stopPropagation();cancel()}}}>
    <button autoFocus type="button" className="settings-button" disabled={busy} onClick={cancel}>{uiText('cancelEdit')}</button>
    <button type="button" className="settings-button settings-destructive" aria-label={icon?label+' · '+name:undefined} disabled={busy} onClick={async()=>{setError('');try{await confirm();setAsking(false)}catch(e){setError(String(e))}}}>{icon?label:label+' · '+name}</button>
    {error&&<span role="alert" className="settings-error">{error}</span>}
  </span>;
}
