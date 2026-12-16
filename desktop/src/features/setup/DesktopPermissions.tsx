import React,{useEffect,useReducer,useState} from 'react';
import {Circle, CircleCheck, CircleHelp, LoaderCircle, Mic, Monitor} from 'lucide-react';
import {setupAction,type PermissionStatus} from '../../api/setup';
import {uiText} from '../../i18n';

type Request='microphone'|'grant';

export function useDesktopPermissions(active:boolean,installed:boolean){
 const [status,setStatus]=useState<PermissionStatus>();
 const [pending,setPending]=useState<Request>();
 const [failed,setFailed]=useState<Request>();
 const [checking,setChecking]=useState(false);
 const [revision,refresh]=useReducer(n=>n+1,0);

 useEffect(()=>{
  if(!active)return;
  let stopped=false,timer:ReturnType<typeof setTimeout>;
  async function read(){
   try{
    const next=await window.calaSetup!('permission-status');
    if(!stopped)setStatus(next);
   }catch{
    if(!stopped)setStatus(undefined);
   }finally{
    if(!stopped){
     setChecking(false);
     // The native guide can stay in front while each switch is enabled.
     if(pending==='grant')timer=setTimeout(read,2000);
    }
   }
  }
  setChecking(true);
  void read();
  window.addEventListener('focus',refresh);
  return ()=>{
   stopped=true;
   clearTimeout(timer);
   window.removeEventListener('focus',refresh);
  };
 },[active,pending,revision,installed]);

 // While System Settings is in front, check the microphone without launching the driver.
 useEffect(()=>{
  if(!active||pending||status?.microphone!=='denied')return;
  let stopped=false;
  const timer=setInterval(async()=>{
   if(document.hasFocus())return;
   const mic=await window.calaSetup!('microphone-status').catch(()=>undefined);
   if(!stopped&&mic&&mic!=='denied')refresh();
  },1500);
  return ()=>{stopped=true;clearInterval(timer)};
 },[active,pending,status?.microphone]);

 async function request(action:Request){
  setFailed(undefined);
  setPending(action);
  try{await setupAction(action)}
  catch{setFailed(action)}
  finally{setPending(undefined);refresh()}
 }
 return {status,checking,pending,failed,request,refresh};
}

function GrantMark({label,value}:{label:string;value?:boolean}){
 const Icon=value===undefined?CircleHelp:value?CircleCheck:Circle;
 const state=uiText(value===undefined?'unknown':value?'permissionGranted':'permissionMissing');
 return <span className="permission-mark" data-granted={value} title={state}>
  <Icon size={14} aria-hidden="true"/>{label}<span className="sr-only"> {state}</span>
 </span>;
}

export function DesktopPermissions({permissions,installed}:{
 permissions:ReturnType<typeof useDesktopPermissions>;installed:boolean;
}){
 const {status,checking,pending,failed,request}=permissions;
 const driver=status?.driver,mic=status?.microphone;
 function action(id:Request,granted:boolean,label:string){
  if(pending===id||(!status&&checking))return <span className="permission-result" role="status">
   <LoaderCircle size={15} className="setup-spin" aria-hidden="true"/>{uiText(pending===id?'working':'checking')}
  </span>;
  if(!status)return <button type="button" className="setup-button" onClick={permissions.refresh}>{uiText('retryCheck')}</button>;
  if(granted)return <span className="permission-result" data-granted role="status">
   <CircleCheck size={16} aria-hidden="true"/>{uiText('permissionGranted')}
  </span>;
  if(id==='microphone'&&mic==='restricted')return <span className="permission-result">{uiText('permissionRestricted')}</span>;
  return <button type="button" className="setup-button" disabled={!!pending} onClick={()=>void request(id)}>{label}</button>;
 }
 const showDriver=status?!!driver:installed;
 const desktopGranted=!!(driver?.accessibility&&driver.screen&&!driver.captureFailed);
 return <>
  {showDriver&&<div className="setup-row setup-permission">
   <span className="setup-tool-icon"><Monitor size={21}/></span>
   <div className="setup-name">
    <strong>{uiText('desktopControlDriver')}</strong>
    <small className="permission-marks">
     <GrantMark label={uiText('accessibility')} value={driver?.accessibility}/>
     <GrantMark label={uiText('screenRecording')} value={driver?.screen}/>
    </small>
    {failed==='grant'&&!desktopGranted&&<span role="alert" className="setup-row-error">{uiText('permissionFailed')}</span>}
   </div>
   {action('grant',desktopGranted,uiText('configurePermissions'))}
  </div>}
  <div className="setup-row setup-permission">
   <span className="setup-tool-icon"><Mic size={21}/></span>
   <div className="setup-name">
    <strong>{uiText('microphone')}</strong>
    <small>{uiText('voiceInput')}</small>
    {failed==='microphone'&&mic!=='granted'&&<span role="alert" className="setup-row-error">{uiText('permissionFailed')}</span>}
   </div>
   {action('microphone',mic==='granted',uiText(mic==='not-determined'?'requestPermission':'openSettings'))}
  </div>
 </>;
}
