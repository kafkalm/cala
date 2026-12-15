import {uiText} from '../../i18n';
import React,{useEffect,useState} from 'react';
import {ArrowUp,ArrowDown,ChevronRight,SlidersHorizontal} from 'lucide-react';
import type {WorkspaceApi} from '../topics/AgentPicker';

const channelNames:Record<string,string>={gmail:'Gmail',imap:'IMAP',x:'X',reddit:'Reddit',github:'GitHub'};

export function DeviceExecution({api,hostId}:{api:WorkspaceApi;hostId:string;}){
  const [saved,setSaved]=useState('');
  const [scanners,setScanners]=useState<{channel:string;concurrency:number}[]>([]);
  const [accounts,setAccounts]=useState<{id:string;name:string}[]>([]);
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    setScanners([]);setAccounts([]);setError('');
    Promise.all([api<{scanners:typeof scanners}>('radarScanners',{hostId}),api<typeof accounts>('codexAccounts',{hostId})])
      .then(([s,a])=>{
        if(active){
          setScanners(s.scanners);
          setAccounts(a.map(row=>row.id==='default'?{...row,name:uiText('defaultAccount')}:row));
        }
      }).catch(e=>{if(active)setError(String(e))});
    return()=>{active=false};
  },[api,hostId]);

  async function move(index:number,direction:number){
    setBusy(true);setError('');
    const next=[...accounts];
    [next[index],next[index+direction]]=[next[index+direction],next[index]];
    try{
      await api('reorderSubscriptionAccounts',{hostId,source:'chatgpt',ids:next.map(a=>a.id)});
      setAccounts(next);
    }catch(e){setError(String(e))}finally{setBusy(false)}
  }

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
      <h3>{uiText('codexAccountPriority')}</h3>
      {accounts.map((a,i)=><div className="settings-row" key={a.id}>
        <span className="settings-identity">{a.name}</span>
        {accounts.length>1&&[-1,1].map(d=><button type="button" key={d} className="settings-button"
          disabled={busy||i+d<0||i+d>=accounts.length} aria-label={(d<0?uiText('moveUpPrefix'):uiText('moveDownPrefix'))+a.name}
          onClick={()=>move(i,d)}>{d<0?<ArrowUp size={15}/>:<ArrowDown size={15}/>}</button>)}
      </div>)}
      <h3>{uiText('radarScannerConcurrency')}</h3>
      {scanners.map(s=><form className="settings-row" key={s.channel} onSubmit={async e=>{
        e.preventDefault();
        const concurrency=Number(new FormData(e.currentTarget).get('concurrency'));
        setBusy(true);setError('');setSaved('');
        try{
          const result=await api<typeof s>('updateRadarScanner',{hostId,channel:s.channel,concurrency});
          setScanners(rows=>rows.map(v=>v.channel===s.channel?result:v));
          setSaved(s.channel);
        }catch(e){setError(String(e))}finally{setBusy(false)}
      }}>
        <label className="settings-identity" htmlFor={'scanner-'+s.channel}>
          {s.channel==='feishu'?uiText('feishu'):channelNames[s.channel]??s.channel}
        </label>
        <input id={'scanner-'+s.channel} className="scanner-concurrency" type="number" name="concurrency"
          onChange={()=>setSaved('')} required min={1} max={65535} defaultValue={s.concurrency} disabled={busy}/>
        <button className="settings-button" data-saved={saved===s.channel} disabled={busy}>{saved===s.channel?uiText('saved'):uiText('save')}</button>
      </form>)}
      {error&&<p className="settings-error" role="alert">{error}</p>}
    </div>
  </details>;
}
