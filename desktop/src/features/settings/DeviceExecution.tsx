import {uiText} from '../../i18n';
import React,{useEffect,useState,useSyncExternalStore} from 'react';
import {Check,ChevronRight,LoaderCircle,SlidersHorizontal} from 'lucide-react';
import {workspaceError} from '../../api/workspace';
import {AutoSave} from '../../ui/autoSave';
import type {WorkspaceApi} from '../topics/AgentPicker';

const channelNames:Record<string,string>={gmail:'Gmail',imap:'IMAP',x:'X',reddit:'Reddit',github:'GitHub'};
type Scanner={channel:string;concurrency:number};
type Props={api:WorkspaceApi;hostId:string};

function ScannerRow({api,hostId,channel,concurrency}:Props&Scanner){
  const [save]=useState(()=>new AutoSave(concurrency,async value=>{
    await api('updateRadarScanner',{hostId,channel,concurrency:value});
  },450));
  const {status,error}=useSyncExternalStore(save.subscribe,save.snapshot);
  const [invalid,setInvalid]=useState(false);
  useEffect(()=>()=>{void save.flush()},[save]);
  return <form className="settings-row" onSubmit={e=>{e.preventDefault();void save.flush(true)}}>
    <label className="settings-identity" htmlFor={'scanner-'+channel}>
      {channel==='feishu'?uiText('feishu'):channelNames[channel]??channel}
    </label>
    {status==='error'&&<span role="alert">{workspaceError(error)} <button type="submit">{uiText('retry')}</button></span>}
    {!invalid&&status==='saving'&&<LoaderCircle size={15} className="status-spin" aria-label={uiText('saving')}/>}
    {!invalid&&status==='saved'&&<Check size={15} className="scanner-saved" aria-label={uiText('saved')}/>}
    <input id={'scanner-'+channel} className="scanner-concurrency" type="number" name="concurrency"
      required min={1} max={65535} defaultValue={concurrency} aria-invalid={invalid}
      onChange={e=>{
        const input=e.currentTarget;
        setInvalid(!input.validity.valid);
        if(input.validity.valid)save.change(input.valueAsNumber);
      }}
      onBlur={e=>{if(e.currentTarget.reportValidity())void save.flush()}}/>
  </form>;
}

export function DeviceExecution({api,hostId}:Props){
  const [scanners,setScanners]=useState<Scanner[]>([]);
  const [error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    setScanners([]);setError('');
    api<{scanners:Scanner[]}>('radarScanners',{hostId})
      .then(result=>{if(active)setScanners(result.scanners)})
      .catch(e=>{if(active)setError(workspaceError(e))});
    return()=>{active=false};
  },[api,hostId]);

  return <details className="settings-section settings-list device-advanced" onToggle={event=>{
    const panel=event.currentTarget;
    if(panel.open)panel.querySelector('.settings-row')?.scrollIntoView({
      block:'nearest',behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth'
    });
  }}>
    <summary>
      <SlidersHorizontal size={17} aria-hidden="true"/>
      <strong>{uiText('advanced')}</strong>
      <ChevronRight size={16} aria-hidden="true"/>
    </summary>
    <div className="device-options">
      <h3>{uiText('radarScannerConcurrency')}</h3>
      {scanners.map(s=><ScannerRow key={hostId+':'+s.channel} {...s} api={api} hostId={hostId}/>)}
      {error&&<p className="settings-error" role="alert">{error}</p>}
    </div>
  </details>;
}
