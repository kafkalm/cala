import React,{useEffect,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
type Row={id:string;quota?:{status:string;observed_at_ms?:number;windows:{id:string;label:string;used_percent:number|null;resets_at_ms:number|null;status?:string}[]};usage?:{total_tokens:number|null;complete:boolean;cost_usd:number|null;cost_complete:boolean;cost_source:string|null}};
export function useProviderUsage(api:WorkspaceApi,hostId:string,revision=0){
 const [result,setResult]=useState<{rows:Row[];error?:string}>({rows:[]});
 useEffect(()=>{let active=true;setResult({rows:[]});api<{providers:Row[]}>('providerUsage',{hostId}).then(r=>{if(active)setResult({rows:r.providers})}).catch(e=>{if(active)setResult({rows:[],error:String(e)})});return()=>{active=false}},[api,hostId,revision]);return result;
}
export function ProviderUsage({row,zh}:{row?:Row;zh:boolean}){
 if(!row)return null;
 if(row.quota){const q=row.quota;return <div className="provider-usage" title={q.observed_at_ms?new Date(q.observed_at_ms).toLocaleString():undefined}>{q.windows.length?q.windows.map(w=><div key={w.id}><span>{w.label}</span><strong>{w.used_percent==null?'—':`${w.used_percent}% ${zh?"已用":"used"}`}</strong>{w.used_percent!=null&&<progress aria-label={w.label} value={w.used_percent} max={100}/>}<small>{w.resets_at_ms?(zh?'重置 ':'Resets ')+new Date(w.resets_at_ms).toLocaleString():w.status}</small></div>):<small>{q.status==='unsupported'?(zh?'不支持额度查询':'Quota unavailable'):(zh?'暂无额度数据':'No quota data')}</small>}</div>}
 const u=row.usage;if(!u)return null;return <div className="provider-usage"><span title={zh?'本设备 Cala 用量':'Cala usage on this device'}>{u.total_tokens==null?'—':u.total_tokens.toLocaleString()} tokens{!u.complete&&' · '+(zh?'部分':'Partial')}</span><strong>{u.cost_usd==null?'—':`$${u.cost_usd.toFixed(4)}`}</strong><small>{u.cost_source&&u.cost_source!=='reported'?(zh?'估算':'Estimated'):''}{!u.cost_complete?' · '+(zh?'费用不完整':'Partial cost'):''}</small></div>
}
