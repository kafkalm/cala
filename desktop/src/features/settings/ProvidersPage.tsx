import {ConfirmAction} from '../../ui/ConfirmAction';
import {Tabs} from '@base-ui/react/tabs';
import {ProviderUsage,useProviderUsage} from './ProviderUsage';
import React,{useEffect,useState} from 'react';
import {Plus,KeyRound} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentIcon,type WorkspaceApi} from '../topics/AgentPicker';
export type ModelProvider={id:string;name:string;kind:string;source?:string;native_agent?:string;gateway_authorization?:boolean;agents:string[];actions:string[]};
export function ProvidersPage({api,hostId,zh,apiOnly=false,onChanged,onDirty}:{api:WorkspaceApi;hostId:string;zh:boolean;apiOnly?:boolean;onChanged?:()=>void;onDirty?:(dirty:boolean)=>void}){

  const tr=(en:string,cn:string)=>zh?cn:en;
  const [presets,setPresets]=useState<{id:string;name:string}[]>([]);
  useEffect(()=>{let active=true;api<{id:string;name:string}[]>('providerPresets',{hostId}).then(rows=>{if(active)setPresets(rows)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,hostId]);
  const [filter,setFilter]=useState('all');
  const [items,setItems]=useState<ModelProvider[]>([]),[revision,setRevision]=useState(0),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('');
  const usage=useProviderUsage(api,hostId,revision);
  const [actionError,setActionError]=useState('');
  const [editing,setEditing]=useState<ModelProvider|null|undefined>(),[source,setSource]=useState(apiOnly?'openai':'subscription'),[name,setName]=useState(''),[key,setKey]=useState(''),[url,setUrl]=useState(''),[protocol,setProtocol]=useState('responses');
  useEffect(()=>{onDirty?.(editing!==undefined);return()=>onDirty?.(false)},[editing,onDirty]);
  useEffect(()=>{let active=true;setLoading(true);setError('');void api<{providers:ModelProvider[]}>('providers',{hostId}).then(r=>{if(active)setItems(r.providers)}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,revision]);
  useEffect(()=>{setEditing(undefined);setKey('')},[hostId]);
  const [accounts,setAccounts]=useState<{id:string;ready:boolean;login:null|'pending'|'complete'|'failed'}[]>([]);
  useEffect(()=>{let active=true,timer:ReturnType<typeof setTimeout>;setAccounts([]);
    async function poll(){if(apiOnly)return;try{const rows=await api<typeof accounts>('codexAccounts',{hostId});if(!active)return;setAccounts(rows);timer=setTimeout(poll,2000)}catch(e){if(active)setError(String(e))}}
    void poll();return()=>{active=false;clearTimeout(timer)};
  },[api,hostId,revision]);
  const previousLogin=React.useRef('');
  useEffect(()=>{const state=accounts.map(a=>`${a.id}:${a.ready}:${a.login}`).join('|');if(state&&previousLogin.current&&state!==previousLogin.current)setRevision(v=>v+1);previousLogin.current=state},[accounts]);
  async function perform(action:()=>Promise<unknown>){setBusy(true);setActionError('');setNotice('');try{await action();setRevision(v=>v+1);onChanged?.()}catch(e){setActionError(String(e))}finally{setBusy(false)}}
  function edit(item:ModelProvider|null){setActionError('');setEditing(item);setName(item?.name||'');setKey('');setUrl('');setSource(item?.source||(apiOnly?'openai':'subscription'))}
  async function save(e:React.FormEvent){e.preventDefault();await perform(async()=>{
    if(editing)await api('updateProvider',{hostId,id:editing.id,...(editing.actions.includes('rename')?{name:name.trim()}:{}),...(key?{api_key:key}:{})});
    else await api('createProvider',{hostId,...(source==='subscription'?{kind:'subscription',agent:'codex',name:name.trim()}:{kind:'api',source,api_key:key,...(name.trim()?{name:name.trim()}:{}),...(source==='custom'?{base_url:url,protocol}:{})})});
    setKey('');setEditing(undefined);
  })}
  const visibleItems=items.filter(item=>!apiOnly||item.kind==='api').filter(item=>filter==='all'||(item.kind==='api'?item.source===filter:item.agents.includes(filter)));
  return <section className="settings-section providers-section"><header className="settings-section-heading"><h3>{apiOnly?'API':tr('Model sources','模型来源')}</h3><button type="button" className="settings-button" onClick={()=>edit(null)}><Plus size={15}/>{apiOnly?tr('Add API','添加 API'):tr('Add','添加')}</button></header>
    {!apiOnly&&<Tabs.Root value={filter} onValueChange={v=>setFilter(String(v))}><Tabs.List className="provider-source-tabs" aria-label={tr('Provider source','接入来源')}>{[{id:'all',name:tr('All','全部')},...['codex','claude','opencode','agy','pi','dsh'].map(id=>({id,name:({codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity',pi:'Pi',dsh:'DeepSeek Harness'} as Record<string,string>)[id]})),{id:'openrouter',name:'OpenRouter'},{id:'custom',name:tr('Custom','自定义')}].map(({id,name})=><Tabs.Tab key={id} value={id}>{!['all','openrouter','custom'].includes(id)&&<AgentIcon agent={id} size={18}/>}<span>{name}</span></Tabs.Tab>)}</Tabs.List></Tabs.Root>}
    {editing!==undefined&&<form className="settings-form" aria-label={tr('API connection','API 连接')} onSubmit={save}>
      {!editing&&<ChoicePicker label={tr('Connection','连接')} value={source} onChange={setSource} items={[...(!apiOnly?[{value:'subscription',label:'Codex · '+tr('Subscription','订阅')}]:[]),...presets.map(p=>({value:p.id,label:p.name})),{value:'custom',label:tr('Custom API','自定义 API')}]}/>}
      {(!editing||editing.actions.includes('rename'))&&<label className="settings-field">{tr('Name','名称')}<input name="name" autoFocus value={name} onChange={e=>setName(e.target.value)} required={source==='custom'||source==='subscription'}/></label>}
      {!editing&&source==='custom'&&<><ChoicePicker label={tr('Protocol','协议')} value={protocol} onChange={setProtocol} items={[{value:'responses',label:'Responses · Codex'},{value:'messages',label:'Messages · Claude'}]}/><label className="settings-field">{tr('Base URL','接口地址')}<input name="base_url" autoCapitalize="none" spellCheck={false} type="url" required value={url} onChange={e=>setUrl(e.target.value)}/></label></>}
      {((!editing&&source!=='subscription')||editing?.actions.includes('rotate_key'))&&<label className="settings-field">{tr('API key','API 密钥')}<input name="api_key" type="password" autoComplete="new-password" required={!editing} value={key} onChange={e=>setKey(e.target.value)}/></label>}
      <div className="settings-row-actions"><button type="button" className="settings-button" onClick={()=>{setEditing(undefined);setKey('')}}>{tr('Cancel','取消')}</button><button className="settings-button settings-primary" disabled={busy}>{busy?tr('Saving…','保存中…'):tr('Save','保存')}</button></div>
    </form>}
    {loading?<span role="status">{tr('Loading…','加载中…')}</span>:<div className="settings-list provider-account-list">{visibleItems.map(item=><div className="settings-row" key={item.id}>{item.kind==='api'?<KeyRound size={24}/>:<AgentIcon agent={item.agents[0]||'codex'} size={24}/>}<div className="settings-identity"><strong>{item.name.replace(/^(codex|claude|opencode|agy) · /,'')}</strong><small>{item.kind==='api'?'API':tr('Subscription','订阅')} · {item.agents.join(' / ')}</small><ProviderUsage row={usage.rows.find(r=>r.id===item.id)} zh={zh}/></div><div className="settings-row-actions">
      {item.actions.includes('login')&&<span role="status" className="settings-status">{(()=>{const a=accounts.find(a=>item.id==='account-'+a.id);return a?.login==='pending'?tr('Signing in…','登录中…'):a?.login==='failed'?tr('Sign-in failed','登录失败'):a?.ready?tr('Signed in','已登录'):tr('Not signed in','未登录')})()}</span>}
      {item.actions.includes('login')&&<button type="button" disabled={busy||accounts.some(a=>item.id==='account-'+a.id&&a.login==='pending')} className="settings-button" onClick={()=>void perform(async()=>{await api('loginProvider',{hostId,id:item.id});setNotice(tr('Complete sign-in on the execution device.','请在执行设备完成登录。'))})}>{tr('Sign in','登录')}</button>}
      {(item.actions.includes('rename')||item.actions.includes('rotate_key'))&&<button type="button" disabled={busy} className="settings-button" onClick={()=>edit(item)}>{tr('Edit','编辑')}</button>}
      {item.actions.includes('delete')&&<ConfirmAction key={hostId+item.id} zh={zh} name={item.name} label={tr('Remove','移除')} busy={busy} confirm={async()=>{setBusy(true);try{await api('deleteProvider',{hostId,id:item.id});setItems(rows=>rows.filter(row=>row.id!==item.id));setRevision(v=>v+1);onChanged?.()}finally{setBusy(false)}}}/>}
    </div></div>)}</div>}
    {!loading&&!error&&visibleItems.length===0&&<p className="settings-empty">{tr('No API connections','暂无 API 连接')}</p>}
    {actionError&&<p className="settings-error" role="alert">{actionError}</p>}{usage.error&&<p className="settings-error" role="alert">{tr("Usage unavailable","用量加载失败")}</p>}{notice&&<p role="status">{notice}</p>}{error&&<p className="settings-error" role="alert">{error}<button type="button" className="settings-button" onClick={()=>setRevision(v=>v+1)}>{tr('Retry','重试')}</button></p>}
  </section>;
}
