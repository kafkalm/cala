import {Tabs} from '@base-ui/react/tabs';
import {ProviderUsage,useProviderUsage} from './ProviderUsage';
import React,{useEffect,useState} from 'react';
import {Plus,KeyRound} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentIcon,type WorkspaceApi} from '../topics/AgentPicker';
export type ModelProvider={id:string;name:string;kind:string;source?:string;agents:string[];actions:string[]};
export function ProvidersPage({api,hostId,zh}:{api:WorkspaceApi;hostId:string;zh:boolean}){

  const tr=(en:string,cn:string)=>zh?cn:en;
  const [filter,setFilter]=useState('all');
  const [items,setItems]=useState<ModelProvider[]>([]),[revision,setRevision]=useState(0),[loading,setLoading]=useState(true),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('');
  const usage=useProviderUsage(api,hostId,revision);
  const [editing,setEditing]=useState<ModelProvider|null|undefined>(),[source,setSource]=useState('subscription'),[name,setName]=useState(''),[key,setKey]=useState(''),[url,setUrl]=useState(''),[protocol,setProtocol]=useState('responses');
  useEffect(()=>{let active=true;setLoading(true);setError('');setEditing(undefined);void api<{providers:ModelProvider[]}>('providers',{hostId}).then(r=>{if(active)setItems(r.providers)}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setLoading(false)});return()=>{active=false}},[api,hostId,revision]);
  const [accounts,setAccounts]=useState<{id:string;ready:boolean;login:null|'pending'|'complete'|'failed'}[]>([]);
  useEffect(()=>{let active=true,timer:ReturnType<typeof setTimeout>;setAccounts([]);
    async function poll(){try{const rows=await api<typeof accounts>('codexAccounts',{hostId});if(!active)return;setAccounts(rows);timer=setTimeout(poll,2000)}catch(e){if(active)setError(String(e))}}
    void poll();return()=>{active=false;clearTimeout(timer)};
  },[api,hostId,revision]);
  const previousLogin=React.useRef('');
  useEffect(()=>{const state=accounts.map(a=>`${a.id}:${a.ready}:${a.login}`).join('|');if(state&&previousLogin.current&&state!==previousLogin.current)setRevision(v=>v+1);previousLogin.current=state},[accounts]);
  async function perform(action:()=>Promise<unknown>){setBusy(true);setError('');setNotice('');try{await action();setRevision(v=>v+1)}catch(e){setError(String(e))}finally{setBusy(false)}}
  function edit(item:ModelProvider|null){setEditing(item);setName(item?.name||'');setKey('');setUrl('');setSource(item?.source||'subscription')}
  async function save(e:React.FormEvent){e.preventDefault();await perform(async()=>{
    if(editing)await api('updateProvider',{hostId,id:editing.id,...(editing.actions.includes('rename')?{name:name.trim()}:{}),...(key?{api_key:key}:{})});
    else await api('createProvider',{hostId,...(source==='subscription'?{kind:'subscription',agent:'codex',name:name.trim()}:{kind:'api',source,api_key:key,...(name.trim()?{name:name.trim()}:{}),...(source==='custom'?{base_url:url,protocol}:{})})});
    setKey('');setEditing(undefined);
  })}
  const visibleItems=items.filter(item=>filter==='all'||(item.kind==='api'?item.source===filter:item.agents.includes(filter)));
  return <section className="settings-section providers-section"><header className="settings-section-heading"><h3>{'Providers'}</h3><button type="button" className="settings-button" onClick={()=>edit(null)}><Plus size={15}/>{tr('Add','添加')}</button></header>
    <Tabs.Root value={filter} onValueChange={v=>setFilter(String(v))}><Tabs.List className="provider-source-tabs" aria-label={tr('Provider source','接入来源')}>{[{id:'all',name:tr('All','全部')},...['codex','claude','opencode','agy'].map(id=>({id,name:({codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity'} as Record<string,string>)[id]})),{id:'openrouter',name:'OpenRouter'},{id:'custom',name:tr('Custom','自定义')}].map(({id,name})=><Tabs.Tab key={id} value={id}>{!['all','openrouter','custom'].includes(id)&&<AgentIcon agent={id} size={18}/>}<span>{name}</span></Tabs.Tab>)}</Tabs.List></Tabs.Root>
    {editing!==undefined&&<form className="settings-form" onSubmit={save}>
      {!editing&&<ChoicePicker label={tr('Connection','连接')} value={source} onChange={setSource} items={[{value:'subscription',label:'Codex · '+tr('Subscription','订阅')},{value:'openrouter',label:'OpenRouter'},{value:'custom',label:tr('Custom API','自定义 API')}]}/>}
      {(!editing||editing.actions.includes('rename'))&&<label className="settings-field">{tr('Name','名称')}<input autoFocus value={name} onChange={e=>setName(e.target.value)} required={source!=='openrouter'}/></label>}
      {!editing&&source==='custom'&&<><ChoicePicker label={tr('Protocol','协议')} value={protocol} onChange={setProtocol} items={[{value:'responses',label:'Responses · Codex'},{value:'messages',label:'Messages · Claude'}]}/><label className="settings-field">Base URL<input type="url" required value={url} onChange={e=>setUrl(e.target.value)}/></label></>}
      {((!editing&&source!=='subscription')||editing?.actions.includes('rotate_key'))&&<label className="settings-field">API Key<input type="password" autoComplete="new-password" required={!editing} value={key} onChange={e=>setKey(e.target.value)}/></label>}
      <div className="settings-row-actions"><button type="button" className="settings-button" onClick={()=>{setEditing(undefined);setKey('')}}>{tr('Cancel','取消')}</button><button className="settings-button settings-primary" disabled={busy}>{tr('Save','保存')}</button></div>
    </form>}
    {loading?<span role="status">{tr('Loading…','加载中…')}</span>:<div className="settings-list provider-account-list">{visibleItems.map(item=><div className="settings-row" key={item.id}>{item.kind==='api'?<KeyRound size={24}/>:<AgentIcon agent={item.agents[0]||'codex'} size={24}/>}<div className="settings-identity"><strong>{item.name.replace(/^(codex|claude|opencode|agy) · /,'')}</strong><small>{item.kind==='api'?'API':tr('Subscription','订阅')} · {item.agents.join(' / ')}</small><ProviderUsage row={usage.rows.find(r=>r.id===item.id)} zh={zh}/></div><div className="settings-row-actions">
      {item.actions.includes('login')&&<span role="status" className="settings-status">{(()=>{const a=accounts.find(a=>item.id==='account-'+a.id);return a?.login==='pending'?tr('Signing in…','登录中…'):a?.login==='failed'?tr('Sign-in failed','登录失败'):a?.ready?tr('Signed in','已登录'):tr('Not signed in','未登录')})()}</span>}
      {item.actions.includes('login')&&<button type="button" disabled={busy||accounts.some(a=>item.id==='account-'+a.id&&a.login==='pending')} className="settings-button" onClick={()=>void perform(async()=>{await api('loginProvider',{hostId,id:item.id});setNotice(tr('Complete sign-in on the execution device.','请在执行设备完成登录。'))})}>{tr('Sign in','登录')}</button>}
      {(item.actions.includes('rename')||item.actions.includes('rotate_key'))&&<button type="button" disabled={busy} className="settings-button" onClick={()=>edit(item)}>{tr('Edit','编辑')}</button>}
      {item.actions.includes('delete')&&<button type="button" disabled={busy} className="settings-button" onClick={()=>void perform(()=>api('deleteProvider',{hostId,id:item.id}))}>{tr('Remove','移除')}</button>}
    </div></div>)}</div>}
    {!loading&&!error&&visibleItems.length===0&&<p className="settings-empty">{tr('No providers','暂无 Provider')}</p>}
    {usage.error&&<p className="settings-error" role="alert">{tr("Usage unavailable","用量加载失败")}</p>}{notice&&<p role="status">{notice}</p>}{error&&<p className="settings-error" role="alert">{error}<button type="button" className="settings-button" onClick={()=>setRevision(v=>v+1)}>{tr('Retry','重试')}</button></p>}
  </section>;
}

export function ProvidersSettings({api,zh}:{api:WorkspaceApi;zh:boolean}){
 const [peers,setPeers]=useState<{host_id:string;name:string;state:string}[]>([]),[hostId,setHostId]=useState(''),[error,setError]=useState('');
 useEffect(()=>{let active=true;api<{peers:typeof peers}>('peers').then(r=>{if(active)setPeers(r.peers)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api]);
 return <div className="settings-page-content"><header className="settings-page-heading"><h1>Providers</h1><ChoicePicker label={zh?'设备':'Device'} hideLabel value={hostId} onChange={setHostId} items={[{value:'',label:zh?'本机':'This device'},...peers.map(p=>({value:p.host_id,label:p.name+(p.state==='online'?'':zh?' · 离线':' · Offline')}))]}/></header>{error&&<p role="alert" className="settings-error">{error}</p>}<ProvidersPage key={hostId} {...{api,hostId,zh}}/></div>;
}
