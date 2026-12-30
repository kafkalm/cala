import { readStatus } from '../../api/readStatus';
import type {WorkspaceApi} from '../../api/workspace';
import React,{useEffect,useState} from 'react';
import {Check,LoaderCircle,RefreshCw} from 'lucide-react';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';

import {providerName} from './ConnectorInstall';
type ScanState={phase:string;message?:string;qr?:string;size?:number;expires?:number};
type Props={
  api:WorkspaceApi;
  account?:string;
  service:'feishu'|'lark';
  close:()=>void;
  draftId?:string;
};
export function FeishuQrCode({size=0,qr='',brand,targetWidth=202}:ScanState&{brand:string;targetWidth?:number}){
  if(size<21||size>177||qr.length!==size*size)return null;
  let path='';
  for(let i=0;i<qr.length;i++)if(qr[i]==='1')path+='M'+i%size+' '+Math.floor(i/size)+'h1v1h-1z';
  // Keep each module on whole pixels, including the four-module quiet zone.
  const edge=size+8;
  const width=edge*Math.max(2,Math.round(targetWidth/edge));
  return <svg role="img" width={width} aria-label={uiText('feishuQr',{brand})} viewBox={'-4 -4 '+edge+' '+edge} shapeRendering="crispEdges">
    <path d={path} fill="black"/>
  </svg>;
}

export function FeishuScan({api,account,service,close,draftId}:Props){
  const brand=providerName(service);
  const slot=service==='lark'?'lark':'default';
  const id=account||draftId||slot;
  const [revision,retry]=React.useReducer(n=>n+1,0);
  const [state,setState]=useState<ScanState>({phase:'starting'});
  const done=React.useRef(close);
  done.current=close;
  useEffect(()=>{
    let stopped=false,timer:ReturnType<typeof setTimeout>;
    const args={id,draft:!account};
    setState({phase:'starting'});
    const statusRead=()=>readStatus(()=>api<ScanState>('feishuStatus',args),()=>!stopped);
    async function begin(){
      if(draftId&&!revision){
        const status=await statusRead();
        if(!['idle','error'].includes(status.phase))return status;
      }
      if(account===slot){
        const catalog=await readStatus(()=>api<{feishu:{id:string}[]}>('connectionCatalog'),()=>!stopped);
        args.draft=!catalog.feishu.some(row=>row.id===account);
      }
      if(stopped)return;
      return api<ScanState>('startFeishu',args);
    }
    const start=begin();
    async function read(request:Promise<ScanState|undefined>){
      try{
        const row=await request;
        if(stopped||!row)return;
        setState(row);
        if(row.phase==='connected')timer=setTimeout(()=>done.current(),650);
        else if(!['error','external','idle'].includes(row.phase))
          timer=setTimeout(()=>void read(statusRead()),900);
      }catch(e){if(!stopped)setState({phase:'error',message:workspaceError(e)})}
    }
    void read(start);
    return ()=>{
      stopped=true;
      clearTimeout(timer);
      // A late POST must finish before cancellation. Core keeps granted accounts running.
      void start.then(row=>{if(row&&args.draft)return api('stopFeishu',args)}).catch(()=>{});
    };
  },[api,account,slot,id,draftId,revision]);
  const {phase}=state;
  const failed=phase==='error'||phase==='idle';
  const labels={starting:'feishuStarting',scan:'feishuScan',configure:'feishuConfigure',connecting:'feishuConnecting',connected:'connected',external:'feishuExternal'} as const;
  return <div className="connector-scan">
    {phase==='scan'?<FeishuQrCode {...state} brand={brand}/>:phase==='connected'?<Check size={28}/>:!failed&&phase!=='external'&&<LoaderCircle className="status-spin" size={24}/>}
    <span role={failed?'alert':'status'}>{failed?state.message||uiText('connectionFailed'):uiText(labels[phase as keyof typeof labels]||'connectingLabel',{brand})}</span>
    {failed&&<button type="button" className="settings-button" onClick={retry}><RefreshCw size={14}/>{uiText('retry')}</button>}
  </div>;
}

export function SlackFields(){
  return <>{([['app_token',uiText('appToken')],['bot_token',uiText('botToken')],['owner_id',uiText('memberID')]] as const).map(([key,label])=>
    <label className="settings-field" key={key}>{label}<input name={key} type={key==='owner_id'?'text':'password'} required spellCheck={false} autoComplete="off"/></label>)}</>;
}
