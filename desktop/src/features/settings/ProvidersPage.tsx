import {ConfirmAction} from '../../ui/ConfirmAction';
import {ProviderUsage,type UsageReport} from './ProviderUsage';
import React,{useEffect,useState} from 'react';
import {Plus,KeyRound} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {WorkspaceApi} from '../topics/AgentPicker';
export type ModelProvider={id:string;name:string;kind:string;builtin?:boolean;source?:string;native_agent?:string;agents:string[];actions:string[]};
export function ProvidersPage({api,hostId,zh,onChanged,onDirty,usage,sources}:{sources?:string[];usage:UsageReport;api:WorkspaceApi;hostId:string;zh:boolean;onChanged?:()=>void;onDirty?:(dirty:boolean)=>void}){

  const tr=(en:string,cn:string)=>zh?cn:en;
  const [presets,setPresets]=useState<{id:string;name:string}[]>([]);
  useEffect(()=>{let active=true;api<{id:string;name:string}[]>('providerPresets',{hostId}).then(rows=>{if(active)setPresets(rows)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,hostId]);
  const [items,setItems]=useState<ModelProvider[]>([]),[revision,setRevision]=useState(0),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState('');
  const [actionError,setActionError]=useState('');
  const [editing,setEditing]=useState<ModelProvider|null|undefined>(),[source,setSource]=useState('openai'),[name,setName]=useState(''),[key,setKey]=useState('');
  useEffect(()=>{onDirty?.(editing!==undefined);return()=>onDirty?.(false)},[editing,onDirty]);
  useEffect(()=>{let active=true;setLoading(true);setError('');void api<{providers:ModelProvider[]}>('providers',{hostId}).then(r=>{if(active)setItems(r.providers)}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,revision]);
  useEffect(()=>{setEditing(undefined);setKey('')},[hostId]);
  async function perform(action:()=>Promise<unknown>){setBusy(true);setActionError('');try{await action();usage.reload();setRevision(v=>v+1);onChanged?.()}catch(e){setActionError(String(e))}finally{setBusy(false)}}
  function edit(item:ModelProvider|null){setActionError('');setEditing(item);setName(item?.name||'');setKey('');setSource(item?.source||sources?.[0]||'openai')}
  async function save(e:React.FormEvent){e.preventDefault();await perform(async()=>{
    if(editing)await api('updateProvider',{hostId,id:editing.id,...(editing.actions.includes('rename')?{name:name.trim()}:{}),...(key?{api_key:key}:{})});
    else await api('createProvider',{hostId,kind:'api',source,api_key:key,...(name.trim()?{name:name.trim()}:{})});
    setKey('');setEditing(undefined);
  })}
  const visibleItems=items.filter(item=>item.kind==='api'&&(!sources||sources.includes(item.source||'')));
  return <section className="settings-section providers-section"><header className="settings-section-heading"><h3>API</h3><button type="button" className="settings-button" onClick={()=>edit(null)}><Plus size={15}/>{tr('Add API','添加 API')}</button></header>
    {editing!==undefined&&<form className="settings-form" aria-label={tr('API connection','API 连接')} onSubmit={save}>
      {!editing&&<ChoicePicker label={tr('Connection','连接')} value={source} onChange={setSource} items={presets.filter(p=>!sources||sources.includes(p.id)).map(p=>({value:p.id,label:p.name}))}/>}
      {(!editing||editing.actions.includes('rename'))&&<label className="settings-field">{tr('Name','名称')}<input name="name" autoFocus value={name} onChange={e=>setName(e.target.value)} required={!!editing}/></label>}
      {(!editing||editing?.actions.includes('rotate_key'))&&<label className="settings-field">{tr('API key','API 密钥')}<input name="api_key" type="password" autoComplete="new-password" required={!editing} value={key} onChange={e=>setKey(e.target.value)}/></label>}
      <div className="settings-row-actions"><button type="button" className="settings-button settings-cancel" onClick={()=>{setEditing(undefined);setKey('')}}>{tr('Cancel','取消')}</button><button type="submit" className="settings-button settings-primary" disabled={busy}>{busy?tr('Saving…','保存中…'):tr('Save','保存')}</button></div>
    </form>}
    {loading?<span role="status">{tr('Loading…','加载中…')}</span>:<div className="settings-list provider-account-list">{visibleItems.map(item=><div className="settings-row" key={item.id}><KeyRound size={24}/><div className="settings-identity"><strong>{item.name.replace(/^(codex|claude|opencode|agy) · /,'')}</strong><small>API · {item.agents.join(' / ')}</small><ProviderUsage row={usage.rows.find(r=>r.id===item.id)} zh={zh}/></div><div className="settings-row-actions">
      {(item.actions.includes('rename')||item.actions.includes('rotate_key'))&&<button type="button" disabled={busy} className="settings-button" onClick={()=>edit(item)}>{tr('Edit','编辑')}</button>}
      {item.actions.includes('delete')&&<ConfirmAction key={hostId+item.id} zh={zh} name={item.name} label={tr('Remove','移除')} busy={busy} confirm={async()=>{setBusy(true);try{await api('deleteProvider',{hostId,id:item.id});setItems(rows=>rows.filter(row=>row.id!==item.id));usage.reload();setRevision(v=>v+1);onChanged?.()}finally{setBusy(false)}}}/>}
    </div></div>)}</div>}
    {!loading&&!error&&visibleItems.length===0&&<p className="settings-empty">{tr('No API connections','暂无 API 连接')}</p>}
    {actionError&&<p className="settings-error" role="alert">{actionError}</p>}{visibleItems.length>0&&usage.error&&<p className="settings-error" role="alert">{tr("Usage unavailable","用量加载失败")}</p>}{error&&<p className="settings-error" role="alert">{error}<button type="button" className="settings-button" onClick={()=>setRevision(v=>v+1)}>{tr('Retry','重试')}</button></p>}
  </section>;
}
