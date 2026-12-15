import {currentLocale,uiText} from '../../i18n';
import React,{useEffect,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
type Row={id:string;quota?:{status:string;email?:string|null;plan?:string|null;observed_at_ms?:number;windows:{window_minutes?:number|null;id:string;label:string;used_percent:number|null;remaining_percent:number|null;resets_at_ms:number|null;status?:string}[]};usage?:{total_tokens:number|null;complete:boolean;cost_usd:number|null;cost_complete:boolean;cost_source:string|null}};
export type UsageReport=ReturnType<typeof useProviderUsage>;
type Quota=NonNullable<Row['quota']>;
export function useProviderUsage(api:WorkspaceApi,hostId:string,source:string,enabled=true){
 const [result,setResult]=useState<{hostId?:string;rows:Row[];error?:string;loading:boolean}>({rows:[],loading:true});
 const [revision,reload]=React.useReducer((v:number)=>v+1,0);
 useEffect(()=>{
  if(!enabled)return;
  let active=true;
  setResult(prev=>({rows:prev.hostId===hostId?prev.rows:[],hostId,loading:true}));
  api<{providers:Row[]}>('providerUsage',{hostId,source,refresh:revision>0})
   .then(r=>{if(active)setResult({hostId,rows:r.providers,loading:false})})
   .catch(e=>{if(active)setResult({rows:[],loading:false,error:String(e)})});
  return()=>{active=false};
 },[api,hostId,revision,enabled,source]);
 return {...result,reload};
}

function windowDuration(w:Quota['windows'][number]){
 const minutes=w.window_minutes;
 return minutes===10080?uiText('weekly'):minutes&&minutes%60===0?(uiText('quotaHours',{value:minutes/60})):minutes?new Intl.NumberFormat(currentLocale(),{style:'unit',unit:'minute'}).format(minutes):'';
}

function windowLabel(w:Quota['windows'][number]){
 const duration=windowDuration(w);
 const group=w.id.split('/')[0];
 if(!duration)return w.label;
 if(['codex','five_hour','seven_day'].includes(group))return duration;
 const model=group.startsWith('seven_day_')?group.slice(10):w.label.split(' · ')[0];
 return model+' · '+duration;
}


function resetLabel(reset:Date){
 const today=reset.toDateString()===new Date().toDateString();
 const locale=currentLocale();
 const time=reset.toLocaleTimeString(locale,{hour:locale.startsWith('zh')?'2-digit':'numeric',minute:'2-digit'});
 const date=today?uiText('today'):reset.toLocaleDateString(locale,{month:locale.startsWith('zh')?'long':'short',day:'numeric'});
 return uiText('resetsAt',{value:date,value2:time});
}

export function NativeQuota({quota,loading}:{quota:Quota;loading:boolean}){
 const groups=new Map<string,Quota['windows']>();
 for(const w of quota.windows){
  const name=w.window_minutes?w.label.split(' · ')[0]:w.label;
  if(!groups.has(name))groups.set(name,[]);
  groups.get(name)!.push(w);
 }
 return <>{Array.from(groups,([name,windows])=><div className="am-account" key={name}>
  <div className="am-identity"><strong>{name}</strong></div>
  <AccountQuota quota={{...quota,windows}} loading={loading} failed={false} durationOnly/>
 </div>)}</>;
}

export function AccountQuota({quota,loading,failed,durationOnly}:{durationOnly?:boolean;quota?:Quota;loading:boolean;failed:boolean}){
 if(!quota?.windows.length)return <span className="am-quota-state" role="status">{loading?uiText('loadingQuota'):failed?uiText('couldNotLoadQuota'):uiText('quotaUnavailable')}</span>;
 return <div className="am-quota" aria-busy={loading} title={quota.observed_at_ms?new Date(quota.observed_at_ms).toLocaleString(currentLocale()):undefined}>
  {quota.windows.map(w=>{
   const label=windowLabel(w);
   const remaining=w.remaining_percent;
   const reset=w.resets_at_ms?new Date(w.resets_at_ms):null;
   const value=remaining==null?'—':(uiText('quotaRemaining',{value:remaining}));
   return <div key={w.id} className="am-window" data-level={remaining===0?'empty':remaining!=null&&remaining<=20?'low':undefined}>
    <span>{durationOnly?windowDuration(w):label}</span>
    <strong>{value}</strong>
    {remaining!=null&&<meter min={0} max={100} value={remaining} aria-label={label+uiText('remainingQuota')} aria-valuetext={value}/>}
    {reset&&<time dateTime={reset.toISOString()} title={reset.toLocaleString(currentLocale())}>{resetLabel(reset)}</time>}
   </div>
  })}
 </div>
}
export function ProviderUsage({row}:{row?:Row;}){
 if(!row)return null;
 if(row.quota){const q=row.quota;return <div className="provider-usage" title={q.observed_at_ms?new Date(q.observed_at_ms).toLocaleString(currentLocale()):undefined}>{q.windows.length?q.windows.map(w=><div key={w.id}><span>{w.label}</span><strong>{w.used_percent==null?'—':`${w.used_percent}% ${uiText('quotaUsed')}`}</strong>{w.used_percent!=null&&<progress aria-label={w.label} value={w.used_percent} max={100}/>}<small>{w.resets_at_ms?resetLabel(new Date(w.resets_at_ms)):w.status}</small></div>):<small>{q.status==='unsupported'?uiText('quotaUnsupported'):uiText('noQuotaData')}</small>}</div>}
 const u=row.usage;if(!u)return null;return <div className="provider-usage"><span title={uiText('calaUsageOnThisDevice')}>{u.total_tokens==null?'—':u.total_tokens.toLocaleString(currentLocale())} {uiText('metricTokens')}{!u.complete&&' · '+uiText('partialLabel')}</span><strong>{u.cost_usd==null?'—':`$${u.cost_usd.toFixed(4)}`}</strong><small>{u.cost_source&&u.cost_source!=='reported'?uiText('estimated'):''}{!u.cost_complete?' · '+uiText('partialCost'):''}</small></div>
}
