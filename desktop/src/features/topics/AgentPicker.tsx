import {Popover} from '@base-ui/react/popover';
import React,{useEffect,useId,useRef,useState} from 'react';
import {Check,ChevronDown,Search,LoaderCircle,RefreshCw} from 'lucide-react';
import {OpenAIIcon,ClaudeIcon} from '../../ui/AgentBrandIcons';
import type {Locale} from '../../i18n';

export type WorkspaceApi=<T>(action:string,args?:unknown)=>Promise<T>;
export type AgentSelection={agent:string;provider_id?:string;model?:string;permission_mode?:string};
export const permissionLabels:Record<string,string>={ask_for_approval:"Ask for approval",approve_for_me:"Approve for me",full_access:"Full access"};
export const agentNames:Record<string,string>={codex:'Codex',claude:'Claude',opencode:'OpenCode',gemini:'Gemini'};
type AgentAccess={id:string;defaults:{permission_mode:string};capabilities:{permission_modes:string[]}};
export function AgentIcon({agent,size=20}:{agent:string;size?:number}){
  const id=useId();
  if(agent==='codex')return <OpenAIIcon size={size}/>;
  if(agent==='claude')return <ClaudeIcon size={size}/>;
  if(agent==='gemini')return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24"><defs><linearGradient id={id} x1="0" y1="1" x2="1" y2="0"><stop stopColor="#4285f4"/><stop offset=".45" stopColor="#9b72cb"/><stop offset=".75" stopColor="#d96570"/><stop offset="1" stopColor="#f5bd66"/></linearGradient></defs><path fill={`url(#${id})`} d="M12 0C10.2 7.2 7.2 10.2 0 12c7.2 1.8 10.2 4.8 12 12 1.8-7.2 4.8-10.2 12-12C16.8 10.2 13.8 7.2 12 0Z"/></svg>;
  // OpenCode mark adapted from Orca's MIT-licensed provider-icons.tsx.
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 240 300"><path d="M180 240H60V120H180V240Z" fill="#77717d"/><path d="M180 60H60V240H180V60ZM240 300H0V0H240V300Z" fill="currentColor"/></svg>;
}
type Catalog={status:string;models:{id:string;name:string}[]};
export function AgentPicker({value,onChange,api,hostId='',locale,label='Agent',disabled=false,hideAccess=false,agents=Object.keys(agentNames),chooseProvider=true,modelCatalog=true}:{value:AgentSelection;onChange:(value:AgentSelection)=>void;api:WorkspaceApi;hostId?:string;locale:Locale;label?:string;disabled?:boolean;hideAccess?:boolean;agents?:string[];chooseProvider?:boolean;modelCatalog?:boolean}){
  const zh=locale==='zh-CN',id=useId(),panel=useRef<HTMLDivElement>(null),trigger=useRef<HTMLButtonElement>(null),search=useRef<HTMLInputElement>(null);
  const [open,setOpen]=useState(false),[query,setQuery]=useState(''),[catalog,setCatalog]=useState<Catalog>(),[error,setError]=useState(''),[retry,setRetry]=useState(0);
  type ProviderOption={id:string;name:string;builtin?:boolean};
  const [providers,setProviders]=useState<ProviderOption[]>([]),[providerError,setProviderError]=useState('');
  const apiRef=useRef(api);apiRef.current=api;
  useEffect(()=>{
    if(!open||!chooseProvider)return;
    let active=true;
    setProviders([]);setProviderError('');
    apiRef.current<{providers:ProviderOption[]}>('providers',{agent:value.agent,hostId})
      .then(result=>{if(active)setProviders(result.providers)})
      .catch(error=>{if(active)setProviderError(String(error))});
    return ()=>{active=false};
  },[open,chooseProvider,value.agent,hostId,retry]);
  const providerId=value.provider_id;
  useEffect(()=>{if(!open)return;if(!modelCatalog){setCatalog({status:'unsupported',models:[]});return}let current=true;setCatalog(undefined);setError('');
    api<Catalog>('models',{agent:value.agent,hostId,provider_id:providerId}).then(data=>{if(current)setCatalog(data)}).catch(e=>{if(current)setError(String(e))});return()=>{current=false};
  },[open,value.agent,hostId,providerId,retry,modelCatalog]);
  const [agentAccess,setAgentAccess]=useState<AgentAccess[]>([]),[accessError,setAccessError]=useState('');
  useEffect(()=>{
    if(hideAccess)return;
    let active=true;
    setAgentAccess([]);setAccessError('');
    apiRef.current<{agents:AgentAccess[]}>('agents',{hostId})
      .then(({agents})=>{if(active)setAgentAccess(agents)})
      .catch(error=>{if(active)setAccessError(String(error))});
    return ()=>{active=false};
  },[hideAccess,hostId,retry]);
  const descriptor=agentAccess.find(a=>a.id===value.agent);
  const access=value.permission_mode??descriptor?.defaults.permission_mode;
  const defaultLabel=zh?'默认':'Default';

  const models=[{id:'',name:defaultLabel},...(catalog?.models||[])].filter(m=>m.name.toLowerCase().includes(query.toLowerCase())||m.id.toLowerCase().includes(query.toLowerCase()));
  return <div className="combined-agent"><span id={id+'-label'} className="combined-agent-label">{label}</span>
    <Popover.Root open={open} onOpenChange={value=>{setOpen(value);if(value)setQuery('')}}><Popover.Trigger ref={trigger} className="combined-agent-trigger" disabled={disabled} aria-labelledby={id+'-label '+id+'-value'}>
      <AgentIcon agent={value.agent}/><span id={id+'-value'}>{agentNames[value.agent]}<i> · </i>{value.model||defaultLabel}{!hideAccess&&<><i> · </i>{access ? permissionLabels[access]||access : defaultLabel}</>}</span><ChevronDown size={15}/>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" sideOffset={7} align="start" collisionPadding={12}>
    <Popover.Popup ref={panel} className="combined-agent-panel base-popup" aria-label={label} initialFocus={search}>
      <div className="agent-provider-tabs" aria-label={zh?'选择 Agent':'Choose Agent'}>{agents.map(agent=>[agent,agentNames[agent]||agent]).map(([agent,name])=><button key={agent} type="button" aria-label={name} title={name} aria-pressed={value.agent===agent} onClick={()=>{setQuery('');if(agent!==value.agent)onChange({agent})}}><AgentIcon agent={agent} size={23}/>{agent==='opencode'&&<span>OpenCode</span>}</button>)}</div>
      {chooseProvider&&providers.length>0&&<label className="agent-model-search">Provider
        <select aria-label="Provider" value={providerId||providers.find(p=>p.builtin)?.id||''} onChange={e=>onChange({...value,provider_id:e.target.value,model:undefined})}>
          {providers.map(p=><option key={p.id} value={p.id}>{zh&&p.builtin?'默认登录':p.name}</option>)}
        </select>
      </label>}
      {providerError&&<button type="button" onClick={()=>setRetry(n=>n+1)} title={providerError}>{zh?'重新加载 Provider':'Reload providers'}</button>}
      <div className="agent-model-search"><Search size={17}/><input ref={search} aria-label={zh?'搜索模型':'Search models'} placeholder={zh?'搜索模型…':'Search models…'} value={query} onChange={e=>setQuery(e.target.value)} onKeyDown={e=>{if(e.key==='ArrowDown'){e.preventDefault();panel.current?.querySelector<HTMLButtonElement>('.agent-model-option')?.focus()}}}/></div>
      <div className="agent-model-list" aria-label={zh?'模型':'Models'} onKeyDown={e=>{if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;e.preventDefault();const list=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('.agent-model-option')],index=list.indexOf(document.activeElement as HTMLButtonElement);list[e.key==='Home'?0:e.key==='End'?list.length-1:(index+(e.key==='ArrowDown'?1:-1)+list.length)%list.length]?.focus()}}>
        {models.map(model=><button type="button" className="agent-model-option" key={model.id} aria-pressed={(value.model||'')===model.id} onClick={()=>{onChange({...value,model:model.id||undefined});setOpen(false)}}><span>{model.name}</span>{(value.model||'')===model.id&&<Check size={16}/>}</button>)}
        {!catalog&&!error&&<span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{zh?'加载模型…':'Loading models…'}</span>}
        {catalog?.status==='unsupported'&&<span className="agent-catalog-status">{zh?'此 Agent 不提供模型列表':'Model list unavailable'}</span>}
        {catalog&&models.length===0&&<span className="agent-catalog-status">{zh?'无匹配模型':'No matching models'}</span>}
        {error&&<div className="agent-catalog-error" role="alert"><span>{zh?'无法加载模型':'Could not load models'}</span><button type="button" onClick={()=>setRetry(x=>x+1)} aria-label={zh?'重试':'Retry'} title={error}><RefreshCw size={15}/></button></div>}
      </div>
      {accessError&&<button type="button" title={accessError} onClick={()=>setRetry(n=>n+1)}>{zh?'重新加载权限':'Reload access options'}</button>}
      {!hideAccess&&<div className="agent-access" aria-label={zh?'权限':'Access'}>{(descriptor?.capabilities.permission_modes||[]).map(mode=><button type="button" key={mode} aria-pressed={access===mode} onClick={()=>onChange({...value,permission_mode:mode})}>{permissionLabels[mode]||mode}</button>)}</div>}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
