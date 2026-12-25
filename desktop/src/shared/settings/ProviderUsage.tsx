import {agentNames} from '../topics/AgentPicker';
import type {WorkspaceApi} from '../../api/workspace';
import {currentLocale,uiText} from '../../i18n';
import React,{useEffect,useState} from 'react';

type Row={id:string;name:string;agents:string[];builtin?:boolean;quota?:{status:string;email?:string|null;plan?:string|null;observed_at_ms?:number;windows:{window_minutes?:number|null;id:string;label:string;used_percent:number|null;remaining_percent:number|null;resets_at_ms:number|null;status?:string}[]};usage?:{total_tokens:number|null;cost_usd:number|null;cost_source:string|null}};
export type UsageReport=ReturnType<typeof useProviderUsage>;
type Quota=NonNullable<Row['quota']>;
export function useProviderUsage(api:WorkspaceApi,hostId:string,source:string,enabled=true,includeNative=false){
 const [result,setResult]=useState<{hostId?:string;rows:Row[];error?:string;loading:boolean}>({rows:[],loading:true});
 const [revision,reload]=React.useReducer((v:number)=>v+1,0);
 useEffect(()=>{
  if(!enabled)return;
  let active=true;
  setResult(prev=>({rows:prev.hostId===hostId?prev.rows:[],hostId,loading:true}));
  const read=(refresh:boolean)=>api<{providers:Row[]}>('providerUsage',{hostId,source,includeNative,refresh})
   .then(r=>{if(active)setResult({hostId,rows:r.providers,loading:false})})
   .catch(e=>{if(active)setResult({hostId,rows:[],loading:false,error:String(e)})});
  void read(revision>0);
  const timer=includeNative?setInterval(()=>{if(!document.hidden)void read(false)},3 * 60 * 1000):undefined;
  return()=>{active=false;clearInterval(timer)};
 },[api,hostId,revision,enabled,source,includeNative]);
 return {...result,reload};
}

export function quotaAccounts(rows:Row[]){
  return rows.flatMap(row=>{
    const q=row.quota;
    if(!q||q.status==='unsupported'||(row.builtin&&!q.windows.length&&!q.email))return [];
    const agent=row.agents[0];
    const name=row.builtin?agentNames[agent]:row.name;
    const known=q.windows.filter(w=>w.remaining_percent!==null)
      .sort((a,b)=>a.remaining_percent!-b.remaining_percent!);
    const fiveHour=known.find(w=>w.window_minutes===300);
    const weekly=known.find(w=>w.window_minutes===10080);
    const periods=fiveHour&&weekly?[fiveHour,weekly]:known.slice(0,1);
    return [{id:row.id,agent,name,q,periods,left:known[0]?.remaining_percent}];
  }).sort((a,b)=>(a.left??Infinity)-(b.left??Infinity));
}

function windowDuration(w:Quota['windows'][number]){
 const minutes=w.window_minutes;
 return minutes===10080?uiText('weekly'):minutes&&minutes%60===0?(uiText('quotaHours',{value:minutes/60})):minutes?new Intl.NumberFormat(currentLocale(),{style:'unit',unit:'minute'}).format(minutes):'';
}

export function windowLabel(w:Quota['windows'][number]){
 const duration=windowDuration(w);
 const group=w.id.split('/')[0];
 if(!duration)return w.label;
 if(['codex','five_hour','seven_day'].includes(group))return duration;
 const model=group.startsWith('seven_day_')?group.slice(10):w.label.split(' · ')[0];
 return model+' · '+duration;
}


export function resetLabel(reset:Date){
 const today=reset.toDateString()===new Date().toDateString();
 const locale=currentLocale();
 const time=reset.toLocaleTimeString(locale,{hour:locale.startsWith('zh')?'2-digit':'numeric',minute:'2-digit'});
 const date=today?uiText('today').toLocaleLowerCase(locale):reset.toLocaleDateString(locale,{month:locale.startsWith('zh')?'long':'short',day:'numeric'});
 return uiText('resetsAt',{value:date,value2:time});
}

export function PlanBadge({plan}:{plan?:string|null}){
 const label=plan?.replace(/^(ChatGPT|Claude) /i,'').replace(/[_-]/g,' ').replace(/\b[a-z]/g,c=>c.toUpperCase());
 if(!label)return null;
 return <span className="am-plan" data-tier={label.split(' ')[0].toLowerCase()}>{label}</span>;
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
    {remaining!=null&&<meter min={0} max={100} value={remaining} aria-label={label+' · '+uiText('remainingQuota')} aria-valuetext={value}/>}
    {reset&&<time dateTime={reset.toISOString()} title={reset.toLocaleString(currentLocale())}>{resetLabel(reset)}</time>}
   </div>
  })}
 </div>
}
export function ProviderUsage({row}:{row?:Row}){
  const usage=row?.usage;
  if(!usage||(!usage.total_tokens&&!usage.cost_usd))return <>—</>;
  const locale=currentLocale();
  const cost=usage.cost_usd;
  const amount=cost==null?null:cost>0&&cost<0.0001?'<$0.0001':cost.toLocaleString(locale,{
    style:'currency',currency:'USD',currencyDisplay:'narrowSymbol',maximumFractionDigits:4,
  });
  return <>
    {usage.total_tokens!=null&&<span>{usage.total_tokens.toLocaleString(locale)} {uiText('tokenUnit')}</span>}
    {amount&&<span>{amount}{usage.cost_source&&usage.cost_source!=='reported'&&<small> {uiText('estimated')}</small>}</span>}
  </>;
}
