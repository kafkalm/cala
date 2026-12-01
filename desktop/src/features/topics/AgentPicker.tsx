import {Popover} from '@base-ui/react/popover';
import React,{useEffect,useId,useRef,useState} from 'react';
import {Check,ChevronDown,Search,LoaderCircle,RefreshCw} from 'lucide-react';
import {OpenAIIcon,ClaudeIcon} from '../../ui/AgentBrandIcons';
import type {Locale} from '../../i18n';

export type WorkspaceApi=<T>(action:string,args?:unknown)=>Promise<T>;
export type AgentSelection={provider:string;model?:string;autonomy:string};
export const providerNames:Record<string,string>={codex:'Codex',claude:'Claude',opencode:'OpenCode',gemini:'Gemini'};
export const defaultAccess=(provider:string)=>provider==='codex'?'read-only':'supervised';
export function ProviderIcon({provider,size=20}:{provider:string;size?:number}){
  const id=useId();
  if(provider==='codex')return <OpenAIIcon size={size}/>;
  if(provider==='claude')return <ClaudeIcon size={size}/>;
  if(provider==='gemini')return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24"><defs><linearGradient id={id} x1="0" y1="1" x2="1" y2="0"><stop stopColor="#4285f4"/><stop offset=".45" stopColor="#9b72cb"/><stop offset=".75" stopColor="#d96570"/><stop offset="1" stopColor="#f5bd66"/></linearGradient></defs><path fill={`url(#${id})`} d="M12 0C10.2 7.2 7.2 10.2 0 12c7.2 1.8 10.2 4.8 12 12 1.8-7.2 4.8-10.2 12-12C16.8 10.2 13.8 7.2 12 0Z"/></svg>;
  // OpenCode mark adapted from Orca's MIT-licensed provider-icons.tsx.
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 240 300"><path d="M180 240H60V120H180V240Z" fill="#77717d"/><path d="M180 60H60V240H180V60ZM240 300H0V0H240V300Z" fill="currentColor"/></svg>;
}
type Catalog={status:string;models:{id:string;name:string}[]};
export function AgentPicker({value,onChange,api,hostId='',locale,label='Agent',disabled=false,hideAccess=false,providers=Object.keys(providerNames),account,modelCatalog=true}:{value:AgentSelection;onChange:(value:AgentSelection)=>void;api:WorkspaceApi;hostId?:string;locale:Locale;label?:string;disabled?:boolean;hideAccess?:boolean;providers?:string[];account?:string|null;modelCatalog?:boolean}){
  const zh=locale==='zh-CN',id=useId(),panel=useRef<HTMLDivElement>(null),trigger=useRef<HTMLButtonElement>(null),search=useRef<HTMLInputElement>(null);
  const [open,setOpen]=useState(false),[query,setQuery]=useState(''),[catalog,setCatalog]=useState<Catalog>(),[error,setError]=useState(''),[retry,setRetry]=useState(0);
  useEffect(()=>{if(!open)return;if(!modelCatalog){setCatalog({status:'unsupported',models:[]});return}let current=true;setCatalog(undefined);setError('');
    api<Catalog>('models',{provider:value.provider,hostId,account}).then(data=>{if(current)setCatalog(data)}).catch(e=>{if(current)setError(String(e))});return()=>{current=false};
  },[open,value.provider,hostId,account,retry,modelCatalog]);
  const access=value.autonomy==='workspace-write'?(zh?'可修改':'Workspace'):value.autonomy==='read-only'?(zh?'只读':'Read only'):(zh?'需批准':'Supervised');
  const defaultLabel=zh?'默认':'Default';
  const models=[{id:'',name:defaultLabel},...(catalog?.models||[])].filter(m=>m.name.toLowerCase().includes(query.toLowerCase())||m.id.toLowerCase().includes(query.toLowerCase()));
  return <div className="combined-agent"><span id={id+'-label'} className="combined-agent-label">{label}</span>
    <Popover.Root open={open} onOpenChange={value=>{setOpen(value);if(value)setQuery('')}}><Popover.Trigger ref={trigger} className="combined-agent-trigger" disabled={disabled} aria-labelledby={id+'-label '+id+'-value'}>
      <ProviderIcon provider={value.provider}/><span id={id+'-value'}>{providerNames[value.provider]}<i> · </i>{value.model||defaultLabel}{!hideAccess&&<><i> · </i>{access}</>}</span><ChevronDown size={15}/>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" sideOffset={7} align="start" collisionPadding={12}>
    <Popover.Popup ref={panel} className="combined-agent-panel base-popup" aria-label={label} initialFocus={search}>
      <div className="agent-provider-tabs" aria-label={zh?'选择 Agent':'Choose Agent'}>{providers.map(provider=>[provider,providerNames[provider]||provider]).map(([provider,name])=><button key={provider} type="button" aria-label={name} title={name} aria-pressed={value.provider===provider} onClick={()=>{setQuery('');onChange({provider,autonomy:defaultAccess(provider)})}}><ProviderIcon provider={provider} size={23}/>{provider==='opencode'&&<span>OpenCode</span>}</button>)}</div>
      <div className="agent-model-search"><Search size={17}/><input ref={search} aria-label={zh?'搜索模型':'Search models'} placeholder={zh?'搜索模型…':'Search models…'} value={query} onChange={e=>setQuery(e.target.value)} onKeyDown={e=>{if(e.key==='ArrowDown'){e.preventDefault();panel.current?.querySelector<HTMLButtonElement>('.agent-model-option')?.focus()}}}/></div>
      <div className="agent-model-list" aria-label={zh?'模型':'Models'} onKeyDown={e=>{if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;e.preventDefault();const list=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('.agent-model-option')],index=list.indexOf(document.activeElement as HTMLButtonElement);list[e.key==='Home'?0:e.key==='End'?list.length-1:(index+(e.key==='ArrowDown'?1:-1)+list.length)%list.length]?.focus()}}>
        {models.map(model=><button type="button" className="agent-model-option" key={model.id} aria-pressed={(value.model||'')===model.id} onClick={()=>{onChange({...value,model:model.id||undefined});setOpen(false)}}><span>{model.name}</span>{(value.model||'')===model.id&&<Check size={16}/>}</button>)}
        {!catalog&&!error&&<span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{zh?'加载模型…':'Loading models…'}</span>}
        {catalog?.status==='unsupported'&&<span className="agent-catalog-status">{zh?'此 Agent 不提供模型列表':'Model list unavailable'}</span>}
        {catalog&&models.length===0&&<span className="agent-catalog-status">{zh?'无匹配模型':'No matching models'}</span>}
        {error&&<div className="agent-catalog-error" role="alert"><span>{zh?'无法加载模型':'Could not load models'}</span><button type="button" onClick={()=>setRetry(x=>x+1)} aria-label={zh?'重试':'Retry'} title={error}><RefreshCw size={15}/></button></div>}
      </div>
      {!hideAccess&&<div className="agent-access" aria-label={zh?'权限':'Access'}>{(value.provider==='codex'?['read-only','workspace-write']:['supervised']).map(mode=><button type="button" key={mode} aria-pressed={value.autonomy===mode} onClick={()=>onChange({...value,autonomy:mode})}>{mode==='read-only'?(zh?'只读':'Read only'):mode==='workspace-write'?(zh?'可修改':'Workspace'):(zh?'需批准':'Supervised')}</button>)}</div>}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
