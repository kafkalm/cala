import type {WorkspaceApi} from '../../api/workspace';
import React,{useEffect,useId,useState} from 'react';
import {Bot,Check,LoaderCircle,RefreshCw,X} from 'lucide-react';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {Modal} from '../../ui/Modal';
import {newId} from '../../ui/newId';

import {ConnectionIcon} from './ConnectionIcon';

import {ConnectorInstall,type Service,useConnectorInstallations} from './ConnectorInstall';
type ScanState={phase:string;message?:string;qr?:string;size?:number;expires?:number};
type Props={
  connectors:ReturnType<typeof useConnectorInstallations>;
  api:WorkspaceApi;initial:Service;account?:string;first:boolean;close:()=>void;draftId?:string;connected?:()=>void;
  delegateConnection?:(service:string)=>Promise<void>;
  connectSlack?:(id:string)=>Promise<void>;
};
function Code({size=0,qr=''}:ScanState){
  if(size<21||size>177||qr.length!==size*size)return null;
  let path='';
  for(let i=0;i<qr.length;i++)if(qr[i]==='1')path+='M'+i%size+' '+Math.floor(i/size)+'h1v1h-1z';
  return <svg role="img" aria-label={uiText('feishuQr')} viewBox={'-4 -4 '+(size+8)+' '+(size+8)} shapeRendering="crispEdges">
    <path d={path} fill="black"/>
  </svg>;
}

function FeishuScan({api,account,first,close,draftId,connected}:Pick<Props,'api'|'account'|'first'|'close'|'draftId'|'connected'>){
  const [revision,retry]=React.useReducer(n=>n+1,0);
  const [state,setState]=useState<ScanState>({phase:'starting'});
  const done=React.useRef(close);
  done.current=connected??close;
  useEffect(()=>{
    let stopped=false,timer:ReturnType<typeof setTimeout>;
    const args={id:account||draftId||(first?'default':newId()),draft:!account};
    setState({phase:'starting'});
    async function begin(){
      // The desktop menu can target the seeded account before its first grant.
      if(account==='default'&&first){
        const catalog=await api<{feishu:{id:string}[]}>('connectionCatalog');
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
          timer=setTimeout(()=>void read(api('feishuStatus',args)),900);
      }catch(e){if(!stopped)setState({phase:'error',message:workspaceError(e)})}
    }
    void read(start);
    return ()=>{
      stopped=true;
      clearTimeout(timer);
      // A late POST must finish before cancellation. Core keeps granted accounts running.
      void start.then(row=>{if(row&&args.draft)return api('stopFeishu',args)}).catch(()=>{});
    };
  },[api,account,first,draftId,revision]);
  const {phase}=state;
  const failed=phase==='error'||phase==='idle';
  const labels={starting:'feishuStarting',scan:'feishuScan',configure:'feishuConfigure',connecting:'feishuConnecting',connected:'connected',external:'feishuExternal'} as const;
  return <div className="connector-scan">
    {phase==='scan'?<Code {...state}/>:phase==='connected'?<Check size={28}/>:!failed&&phase!=='external'&&<LoaderCircle className="status-spin" size={24}/>}
    <span role={failed?'alert':'status'}>{failed?state.message||uiText('connectionFailed'):uiText(labels[phase as keyof typeof labels]||'connectingLabel')}</span>
    {failed&&<button type="button" className="settings-button" onClick={retry}><RefreshCw size={14}/>{uiText('retry')}</button>}
  </div>;
}

export function ConnectDialog({api,connectors,initial,account,first,close,draftId,connected,delegateConnection,connectSlack}:Props){
  const [service,setService]=useState(initial);
  const ready=connectors.extensions?.[service].ready;
  const [busy,setBusy]=useState<'agent'|'slack'>();
  const [error,setError]=useState('');
  const [id]=useState(newId);
  const title=useId(),slack=service==='slack';
  async function run(action:'agent'|'slack',work:()=>Promise<void>){
    if(busy)return;
    setBusy(action);setError('');
    try{await work()}catch(e){setError(workspaceError(e))}finally{setBusy(undefined)}
  }
  function submit(event:React.FormEvent<HTMLFormElement>){
    event.preventDefault();
    if(!slack||!ready||!connectSlack)return;
    const fields=new FormData(event.currentTarget);
    void run('slack',async()=>{
      await api('configureSlack',{id,...Object.fromEntries(fields)});
      await connectSlack(id);
    });
  }
  return <Modal className="connector-dialog" aria-labelledby={title} onClose={()=>{if(!busy)close()}}>
    <header><h2 id={title}>{uiText(account?'nativeFeishu':'connectAccount')}</h2>
      <button type="button" className="remote-close" disabled={!!busy} aria-label={uiText('close')} onClick={close}><X size={18}/></button>
    </header>
    <form className="settings-form" onSubmit={submit}>
      {!account&&connectSlack&&<ChoicePicker label={uiText('service')} value={service} disabled={!!busy}
        onChange={v=>{setService(v);setError('')}} items={[
          {value:'feishu',label:uiText('feishu'),icon:<ConnectionIcon kind="feishu"/>},
          {value:'slack',label:'Slack',icon:<ConnectionIcon kind="slack"/>}
        ]}/>}
      {!ready&&<ConnectorInstall key={service} service={service} state={connectors}/>}
      {ready&&!slack&&<FeishuScan {...{api,account,first,close,draftId,connected}}/>}
      {!account&&<fieldset disabled={!ready||!slack||!!busy} hidden={!ready||!slack}>
        {([['app_token',uiText('appToken')],['bot_token',uiText('botToken')],['owner_id',uiText('memberID')]] as const).map(([key,label])=>
          <label className="settings-field" key={key}>{label}<input name={key} type={key==='owner_id'?'text':'password'} required spellCheck={false} autoComplete="off"/></label>)}
      </fieldset>}
      {error&&<span role="alert" className="settings-error">{error}</span>}
      <footer>
        {!account&&delegateConnection&&<button className="settings-button delegate-connection" type="button" disabled={!!busy}
          onClick={()=>void run('agent',()=>delegateConnection(slack?'Slack':uiText('feishu')))}>
          {busy==='agent'?<LoaderCircle size={16} className="status-spin"/>:<Bot size={16}/>}{uiText('delegateConnection')}
        </button>}
        <button className="settings-button settings-cancel" type="button" disabled={!!busy} onClick={close}>{uiText(slack?'cancelEdit':'close')}</button>
        {ready&&slack&&<button className="settings-button settings-primary" type="submit" disabled={!!busy}>
          {busy==='slack'&&<LoaderCircle size={14} className="status-spin"/>}{uiText('connect')}
        </button>}
      </footer>
    </form>
  </Modal>;
}

export function FeishuMenuDialog({api,account,close}:Pick<Props,'api'|'account'|'close'>){
  const connectors=useConnectorInstallations(api);
  return <ConnectDialog {...{api,connectors,account}} first initial="feishu" close={()=>{
    close();
    window.dispatchEvent(new Event('cala-feishu-menu-closed'));
  }}/>;
}
