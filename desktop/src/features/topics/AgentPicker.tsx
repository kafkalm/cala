import {ChoicePicker} from '../../ui/ChoicePicker';
import {Popover} from '@base-ui/react/popover';
import React,{useEffect,useId,useRef,useState} from 'react';
import {Shield,ShieldCheck,ShieldOff,Check,ChevronDown,Search,LoaderCircle,RefreshCw} from 'lucide-react';
import {OpenAIIcon,ClaudeIcon} from '../../ui/AgentBrandIcons';
import type {Locale} from '../../i18n';

export type WorkspaceApi=<T>(action:string,args?:unknown)=>Promise<T>;
export type AgentSelection={agent:string;provider_id?:string;model?:string;permission_mode?:string};
export const permissionLabels:Record<string,string>={ask_for_approval:"Ask for approval",approve_for_me:"Approve for me",full_access:"Full access"};
export const agentNames:Record<string,string>={codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity'};
type AgentAccess={id:string;defaults:{permission_mode:string};capabilities:{permission_modes:string[]}};
export function AgentIcon({agent,size=20}:{agent:string;size?:number}){
  if(agent==='codex')return <OpenAIIcon size={size}/>;
  if(agent==='claude')return <ClaudeIcon size={size}/>;
  if(agent==='agy')return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24"><path d="M3 20 12 3l9 17-9-5Z" fill="#8b78ec"/><path d="m12 3 0 12 9 5Z" fill="#6699f5"/></svg>;
  // OpenCode mark adapted from Orca's MIT-licensed provider-icons.tsx.
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 240 300"><path d="M180 240H60V120H180V240Z" fill="#77717d"/><path d="M180 60H60V240H180V60ZM240 300H0V0H240V300Z" fill="currentColor"/></svg>;
}
export function PermissionIcon({mode}:{mode?:string}){return mode==='approve_for_me'?<ShieldCheck size={16}/>:mode==='full_access'?<ShieldOff size={16}/>:<Shield size={16}/>;}
type Catalog={status:string;models:{id:string;name:string}[]};
export function AgentPicker({value,onChange,api,hostId='',locale,label='Agent',disabled=false,hideAccess=false,unified=false,agents=Object.keys(agentNames),chooseProvider=true,modelCatalog=true,footer}:{footer?:React.ReactNode;value:AgentSelection;onChange:(value:AgentSelection)=>void;api:WorkspaceApi;hostId?:string;locale:Locale;label?:string;disabled?:boolean;hideAccess?:boolean;unified?:boolean;agents?:string[];chooseProvider?:boolean;modelCatalog?:boolean}){
  const zh=locale==='zh-CN',id=useId(),panel=useRef<HTMLDivElement>(null),trigger=useRef<HTMLButtonElement>(null),search=useRef<HTMLInputElement>(null);
  const [open,setOpen]=useState(false),[query,setQuery]=useState(''),[catalog,setCatalog]=useState<Catalog>(),[error,setError]=useState(''),[retry,setRetry]=useState(0);
  type ProviderOption={id:string;name:string;builtin?:boolean;kind?:string};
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
      <AgentIcon agent={value.agent}/><span id={id+'-value'}><span className="agent-trigger-name">{agentNames[value.agent]||value.agent}<i> · </i></span>{value.model||defaultLabel}{!hideAccess&&!unified&&<><i> · </i>{access ? permissionLabels[access]||access : defaultLabel}</>}</span>{unified&&<span className="agent-permission-icon" title={permissionLabels[access||'']}><PermissionIcon mode={access}/></span>}<ChevronDown size={15}/>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" sideOffset={7} side={unified?"top":"bottom"} anchor={unified?()=>trigger.current?.closest('.session-compose')||null:undefined} align="start" collisionPadding={12}>
    <Popover.Popup ref={panel} className={"combined-agent-panel base-popup"+(unified?" unified-agent-panel":"")} aria-label={label} initialFocus={search}>
      <div className="agent-provider-tabs" aria-label={zh?'选择 Agent':'Choose Agent'}>{agents.map(agent=>[agent,agentNames[agent]||agent]).map(([agent,name])=><button key={agent} type="button" aria-label={name} title={name} aria-pressed={value.agent===agent} onClick={()=>{setQuery('');if(!disabled&&agent!==value.agent)onChange({agent})}}><AgentIcon agent={agent} size={23}/>{(unified||agent==='opencode')&&<span>{name}</span>}</button>)}</div>
      {chooseProvider&&providers.length>0&&<div className="agent-provider-picker"><ChoicePicker label={zh?'模型账号':'Model account'} hideLabel value={providerId||providers.find(p=>p.builtin)?.id||''} onChange={id=>onChange({...value,provider_id:id,model:undefined})} items={providers.map(p=>({value:p.id,label:`${zh&&p.builtin?'默认登录':p.name} · ${p.kind==='api'?'API':zh?'订阅':'Subscription'}`}))}/></div>}
      {providerError&&<button type="button" onClick={()=>setRetry(n=>n+1)} title={providerError}>{zh?'重新加载 Provider':'Reload providers'}</button>}
      <div className="agent-model-search"><Search size={17}/><input ref={search} aria-label={zh?'搜索模型':'Search models'} placeholder={zh?'搜索模型…':'Search models…'} value={query} onChange={e=>setQuery(e.target.value)} onKeyDown={e=>{if(e.key==='ArrowDown'){e.preventDefault();panel.current?.querySelector<HTMLButtonElement>('.agent-model-option')?.focus()}}}/></div>
      <div className="agent-model-list" aria-label={zh?'模型':'Models'} onKeyDown={e=>{if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;e.preventDefault();const list=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('.agent-model-option')],index=list.indexOf(document.activeElement as HTMLButtonElement);list[e.key==='Home'?0:e.key==='End'?list.length-1:(index+(e.key==='ArrowDown'?1:-1)+list.length)%list.length]?.focus()}}>
        {models.map(model=><button type="button" className="agent-model-option" key={model.id} aria-pressed={(value.model||'')===model.id} onClick={()=>{if(disabled)return;onChange({...value,model:model.id||undefined});if(!unified)setOpen(false)}}><span>{model.name}</span>{(value.model||'')===model.id&&<Check size={16}/>}</button>)}
        {!catalog&&!error&&<span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{zh?'加载模型…':'Loading models…'}</span>}
        {catalog?.status==='unsupported'&&<span className="agent-catalog-status">{zh?'此 Agent 不提供模型列表':'Model list unavailable'}</span>}
        {catalog&&models.length===0&&<span className="agent-catalog-status">{zh?'无匹配模型':'No matching models'}</span>}
        {error&&<div className="agent-catalog-error" role="alert"><span>{zh?'无法加载模型':'Could not load models'}</span><button type="button" onClick={()=>setRetry(x=>x+1)} aria-label={zh?'重试':'Retry'} title={error}><RefreshCw size={15}/></button></div>}
      </div>
      {accessError&&<button type="button" title={accessError} onClick={()=>setRetry(n=>n+1)}>{zh?'重新加载权限':'Reload access options'}</button>}
      {!hideAccess&&<div className="agent-access" aria-label={zh?'权限':'Access'}>{unified&&<span className="agent-access-label">{zh?'权限':'Permissions'}</span>}{(descriptor?.capabilities.permission_modes||[]).map(mode=><button type="button" key={mode} aria-pressed={access===mode} disabled={disabled} onClick={()=>onChange({...value,permission_mode:mode})}>{unified&&<PermissionIcon mode={mode}/>}<span>{permissionLabels[mode]||mode}</span>{unified&&<span className="agent-access-check">{access===mode&&<Check size={16}/>}</span>}</button>)}</div>}
      {footer}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
