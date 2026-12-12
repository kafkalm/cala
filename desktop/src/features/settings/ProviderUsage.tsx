import React,{useEffect,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
type Row={id:string;quota?:{status:string;email?:string|null;plan?:string|null;observed_at_ms?:number;windows:{window_minutes?:number|null;id:string;label:string;used_percent:number|null;remaining_percent:number|null;resets_at_ms:number|null;status?:string}[]};usage?:{total_tokens:number|null;complete:boolean;cost_usd:number|null;cost_complete:boolean;cost_source:string|null}};
export type UsageReport=ReturnType<typeof useProviderUsage>;
type Quota=NonNullable<Row['quota']>;
export function useProviderUsage(api:WorkspaceApi,hostId:string,enabled=true,includeNative=false){
 const [result,setResult]=useState<{hostId?:string;rows:Row[];error?:string;loading:boolean}>({rows:[],loading:true});
 const [revision,reload]=React.useReducer((v:number)=>v+1,0);
 useEffect(()=>{
  if(!enabled)return;
  let active=true;
  setResult(prev=>({rows:prev.hostId===hostId?prev.rows:[],hostId,loading:true}));
  api<{providers:Row[]}>('providerUsage',{hostId,includeNative,refresh:revision>0})
   .then(r=>{if(active)setResult({hostId,rows:r.providers,loading:false})})
   .catch(e=>{if(active)setResult({rows:[],loading:false,error:String(e)})});
  return()=>{active=false};
 },[api,hostId,revision,enabled,includeNative]);
 return {...result,reload};
}

function windowDuration(w:Quota['windows'][number],zh:boolean){
 const minutes=w.window_minutes;
 return minutes===10080?(zh?'每周':'Weekly'):minutes&&minutes%60===0?(zh?minutes/60+' 小时':minutes/60+'h'):minutes?minutes+' min':'';
}

function windowLabel(w:Quota['windows'][number],zh:boolean){
 const duration=windowDuration(w,zh);
 const group=w.id.split('/')[0];
 if(!duration)return w.label;
 if(['codex','five_hour','seven_day'].includes(group))return duration;
 const model=group.startsWith('seven_day_')?group.slice(10):w.label.split(' · ')[0];
 return model+' · '+duration;
}

function resetLocale(zh:boolean){
 return zh?'zh-CN':navigator.languages.find(lang=>/^en(-|$)/i.test(lang))??'en-US';
}

function resetLabel(reset:Date,zh:boolean){
 const today=reset.toDateString()===new Date().toDateString();
 const locale=resetLocale(zh);
 const time=reset.toLocaleTimeString(locale,{hour:zh?'2-digit':'numeric',minute:'2-digit'});
 const date=today?(zh?'今天':'today'):reset.toLocaleDateString(locale,{month:zh?'long':'short',day:'numeric'});
 return zh?date+' '+time+' 重置':'Resets '+date+' at '+time;
}

export function NativeQuota({quota,zh}:{quota:Quota;zh:boolean}){
 const groups=new Map<string,Quota['windows']>();
 for(const w of quota.windows){
  const name=w.window_minutes?w.label.split(' · ')[0]:w.label;
  if(!groups.has(name))groups.set(name,[]);
  groups.get(name)!.push(w);
 }
 return <>{Array.from(groups,([name,windows])=><div className="am-account" key={name}>
  <div className="am-identity"><strong>{name}</strong></div>
  <AccountQuota quota={{...quota,windows}} zh={zh} loading={false} failed={false} durationOnly/>
 </div>)}</>;
}

export function AccountQuota({quota,zh,loading,failed,durationOnly}:{durationOnly?:boolean;quota?:Quota;zh:boolean;loading:boolean;failed:boolean}){
 if(!quota?.windows.length)return <span className="am-quota-state" role="status">{loading?(zh?'读取额度中…':'Loading quota…'):failed?(zh?'额度读取失败':'Could not load quota'):(zh?'暂无额度数据':'Quota unavailable')}</span>;
 return <div className="am-quota" title={quota.observed_at_ms?new Date(quota.observed_at_ms).toLocaleString():undefined}>
  {quota.windows.map(w=>{
   const label=windowLabel(w,zh);
   const remaining=w.remaining_percent;
   const reset=w.resets_at_ms?new Date(w.resets_at_ms):null;
   const value=remaining==null?'—':(zh?'剩余 '+remaining+'%':remaining+'% left');
   return <div key={w.id} className="am-window" data-level={remaining===0?'empty':remaining!=null&&remaining<=20?'low':undefined}>
    <span>{durationOnly?windowDuration(w,zh):label}</span>
    <strong>{value}</strong>
    {remaining!=null&&<meter min={0} max={100} value={remaining} aria-label={label+(zh?'剩余额度':' remaining quota')} aria-valuetext={value}/>}
    {reset&&<time dateTime={reset.toISOString()} title={reset.toLocaleString(resetLocale(zh))}>{resetLabel(reset,zh)}</time>}
   </div>
  })}
 </div>
}
export function ProviderUsage({row,zh}:{row?:Row;zh:boolean}){
 if(!row)return null;
 if(row.quota){const q=row.quota;return <div className="provider-usage" title={q.observed_at_ms?new Date(q.observed_at_ms).toLocaleString():undefined}>{q.windows.length?q.windows.map(w=><div key={w.id}><span>{w.label}</span><strong>{w.used_percent==null?'—':`${w.used_percent}% ${zh?"已用":"used"}`}</strong>{w.used_percent!=null&&<progress aria-label={w.label} value={w.used_percent} max={100}/>}<small>{w.resets_at_ms?resetLabel(new Date(w.resets_at_ms),zh):w.status}</small></div>):<small>{q.status==='unsupported'?(zh?'不支持额度查询':'Quota unavailable'):(zh?'暂无额度数据':'No quota data')}</small>}</div>}
 const u=row.usage;if(!u)return null;return <div className="provider-usage"><span title={zh?'本设备 Cala 用量':'Cala usage on this device'}>{u.total_tokens==null?'—':u.total_tokens.toLocaleString()} tokens{!u.complete&&' · '+(zh?'部分':'Partial')}</span><strong>{u.cost_usd==null?'—':`$${u.cost_usd.toFixed(4)}`}</strong><small>{u.cost_source&&u.cost_source!=='reported'?(zh?'估算':'Estimated'):''}{!u.cost_complete?' · '+(zh?'费用不完整':'Partial cost'):''}</small></div>
}
