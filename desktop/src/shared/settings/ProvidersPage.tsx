import {agentNames} from '../topics/AgentPicker';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {ConfirmAction} from '../../ui/ConfirmAction';
import {ProviderUsage,type UsageReport} from './ProviderUsage';
import React,{useEffect,useId,useState} from 'react';
import {Modal} from '../../ui/Modal';
import {Plus,Server,Pencil,Trash2,LoaderCircle,X} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';

export type ModelProvider={id:string;name:string;kind:string;builtin?:boolean;source?:string;protocol?:string;base_url?:string;native_agent?:string;terminal_login?:boolean;agents:string[];actions:string[]};
const protocols=[
  {value:'openai-responses',source:'openai',labelKey:'responsesProtocol'},
  {value:'messages',source:'anthropic',labelKey:'messagesProtocol'},
  {value:'openai-completions',source:'deepseek',labelKey:'completionsProtocol'},
] as const;
export function ProviderDialog({title,children,busy,disabled,error,close,submit}:{
  title:React.ReactNode;children:React.ReactNode;busy:boolean;disabled:boolean;error:string;close:()=>void;submit:()=>void;
}){
  const id=useId();
  return <Modal className="connector-dialog provider-dialog" aria-labelledby={id} onClose={()=>{if(!busy)close()}}>
    <header><h2 id={id}>{title}</h2>
      <button type="button" className="remote-close" disabled={busy} aria-label={uiText('close')} onClick={close}><X size={18}/></button>
    </header>
    <form className="settings-form" onSubmit={e=>{e.preventDefault();if(!busy&&!disabled)submit()}}>
      {children}
      {error&&<p className="settings-error" role="alert">{error}</p>}
      <footer>
        <button type="button" className="settings-button settings-cancel" disabled={busy} onClick={close}>{uiText('cancelEdit')}</button>
        <button type="submit" className="settings-button settings-primary" disabled={disabled||busy}>
          {busy&&<LoaderCircle size={14} className="spin"/>}{uiText('save')}
        </button>
      </footer>
    </form>
  </Modal>
}
export function ProvidersPage({api,hostId,onChanged,onDirty,usage,sources,providers}:{providers?:ModelProvider[];sources?:string[];usage:UsageReport;api:WorkspaceApi;hostId:string;onChanged?:()=>void;onDirty?:(dirty:boolean)=>void}){


  const [presets,setPresets]=useState<{id:string;name:string}[]>([]);
  useEffect(()=>{let active=true;api<{id:string;name:string}[]>('providerPresets',{hostId}).then(rows=>{if(active)setPresets(rows)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,hostId]);
  const [items,setItems]=useState<ModelProvider[]>([]),[revision,setRevision]=useState(0),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState('');
  const [actionError,setActionError]=useState('');
  const [editing,setEditing]=useState<ModelProvider|null|undefined>(),[source,setSource]=useState('openai'),[name,setName]=useState(''),[key,setKey]=useState('');
  const [baseUrl,setBaseUrl]=useState(''),[protocol,setProtocol]=useState('');
  const available=protocols.filter(p=>!sources||sources.includes(p.source)).map(p=>({value:p.value,label:uiText(p.labelKey)}));
  const custom=source==='custom';
  const addressChanged=custom&&!!editing&&baseUrl.trim()!==editing.base_url;
  useEffect(()=>{onDirty?.(editing!==undefined);return()=>onDirty?.(false)},[editing,onDirty]);
  useEffect(()=>{if(providers){setLoading(false);return}let active=true;setLoading(true);setError('');void api<{providers:ModelProvider[]}>('providers',{hostId}).then(r=>{if(active)setItems(r.providers)}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,revision,providers]);
  useEffect(()=>{setEditing(undefined);setKey('')},[hostId]);
  async function perform(action:()=>Promise<unknown>){setBusy(true);setActionError('');try{await action();usage.reload();setRevision(v=>v+1);onChanged?.()}catch(e){setActionError(String(e))}finally{setBusy(false)}}
  function edit(item:ModelProvider|null){
    setActionError('');setEditing(item);setName(item?.name||'');setKey('');setSource(item?.source||sources?.[0]||'openai');
    setProtocol(item?.protocol||available[0]?.value);setBaseUrl(item?.source==='custom'?item.base_url||'':'');
  }
  async function save(){await perform(async()=>{
    if(editing)await api('updateProvider',{hostId,id:editing.id,...(editing.actions.includes('rename')?{name:name.trim()}:{}),...(key?{api_key:key}:{}),...(addressChanged?{base_url:baseUrl.trim()}:{})});
    else await api('createProvider',{hostId,kind:'api',source,api_key:key,...(name.trim()?{name:name.trim()}:{}),...(custom?{protocol,base_url:baseUrl.trim()}:{})});
    setKey('');setEditing(undefined);
  })}
  const visibleItems=(providers??items).filter(item=>item.kind==='api'&&(!sources||(
    item.source==='custom'?available.some(p=>p.value===item.protocol):sources.includes(item.source||''))));
  const choices=presets.filter(p=>p.id==='custom'?available.length>0:!sources||sources.includes(p.id))
    .map(p=>({value:p.id,label:p.id==='custom'?uiText('customExtensions'):p.name}));
  function cancel(){setEditing(undefined);setKey('');setActionError('')}
  return <section className="settings-section providers-section">
    <header className="am-section-title">
      <h2>API</h2>
      <button type="button" className="am-detect" onClick={()=>edit(null)}><Plus size={15}/>{uiText('addAPI')}</button>
    </header>
    {editing!==undefined&&<ProviderDialog title={<><Server size={20}/>{editing?uiText('edit')+' · '+editing.name:uiText('addAPI')}</>}
      busy={busy} error={actionError} close={cancel} submit={save}
      disabled={(!editing||addressChanged)&&!key.trim()||custom&&!baseUrl.trim()||!!editing&&(!name.trim()||name.trim()===editing.name&&!key&&!addressChanged)}>
      {(!editing||editing.actions.includes('rename'))&&<label className="settings-field"><span>{uiText('spaceName')}{!editing&&<small>{uiText('optional')}</small>}</span><input name="name" autoComplete="off" placeholder={editing?undefined:custom?'api.example.com':choices.find(c=>c.value===source)?.label} value={name} onChange={e=>setName(e.target.value)} required={!!editing}/></label>}
      {!editing&&<ChoicePicker label={uiText('aPIConnection')} value={source} disabled={busy} onChange={id=>{setSource(id);setKey('');setActionError('')}} items={choices}/>}
      {custom&&<>
        <ChoicePicker label={uiText('apiProtocol')} value={protocol} disabled={!!editing||busy||available.length===1} onChange={setProtocol} items={available}/>
        <label className="settings-field">{uiText('apiBaseUrl')}<input name="base_url" type="url" autoComplete="off" spellCheck={false} required value={baseUrl}
          placeholder={protocol==='messages'?'https://api.example.com':'https://api.example.com/v1'}
          onChange={e=>setBaseUrl(e.target.value)}/></label>
      </>}
      {(!editing||editing?.actions.includes('rotate_key'))&&<label className="settings-field provider-key">{uiText('aPIKey')}<input name="api_key" type="password" placeholder={editing&&!addressChanged?"••••••••••••":undefined} autoComplete="new-password" required={!editing||addressChanged} value={key} onChange={e=>setKey(e.target.value)}/></label>}
    </ProviderDialog>}
    {loading?<span role="status">{uiText('loading')}</span>:visibleItems.length>0&&
      <div className="am-panel am-api-list">{visibleItems.map(item=>{
        const title=item.name.replace(/^(codex|claude|opencode|agy) · /,'');
        const agents=item.agents.map(agent=>agentNames[agent]||agent).join(' · ');
        const row=usage.rows.find(r=>r.id===item.id);
        return <div className="settings-row" key={item.id}>
          <Server size={20} aria-hidden/>
          <div className="settings-identity">
            <strong title={title}>{title}</strong>
            {item.base_url&&<small title={item.base_url}>{item.base_url.replace(/^https?:\/\//,'')}</small>}
          </div>
          <span className="am-api-agents" title={agents}>{agents}</span>
          <div className="provider-usage" aria-busy={usage.loading} title={uiText('calaUsageOnThisDevice')}>
            {usage.loading&&!row?<LoaderCircle className="spin" size={14} aria-label={uiText('loading')}/>:<ProviderUsage row={row}/>}
          </div>
          <div className="settings-row-actions">
            {(item.actions.includes('rename')||item.actions.includes('rotate_key'))&&
              <button type="button" disabled={busy} className="am-icon" title={uiText('edit')}
                aria-label={uiText('edit')+' · '+title} onClick={()=>edit(item)}><Pencil size={16}/></button>}
            {item.actions.includes('delete')&&<ConfirmAction icon={<Trash2 size={17}/>} name={title} label={uiText('remove')} busy={busy} confirm={async()=>{
              setBusy(true);
              try{
                await api('deleteProvider',{hostId,id:item.id});
                setItems(rows=>rows.filter(row=>row.id!==item.id));
                usage.reload();setRevision(v=>v+1);onChanged?.();
              }catch(e){
                if(/Provider is in use|Provider selected for next turn/.test(String(e)))throw uiText('switchAccountFirst');
                throw e;
              }finally{setBusy(false)}
            }}/>}
          </div>
        </div>
      })}</div>}
    {!loading&&!error&&editing===undefined&&visibleItems.length===0&&<p className="settings-empty">{uiText('noAPIConnections')}</p>}
    {visibleItems.length>0&&usage.error&&<p className="settings-error" role="alert">{uiText('usageUnavailable')}</p>}{error&&<p className="settings-error" role="alert">{error}<button type="button" className="settings-button" onClick={()=>setRevision(v=>v+1)}>{uiText('retry')}</button></p>}
  </section>;
}
