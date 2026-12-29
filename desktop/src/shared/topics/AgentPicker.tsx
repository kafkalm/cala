import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {WindowPicker} from './WindowPicker';
import {ModelSpeed,SpeedMark} from './ModelSpeed';
import {availableSpeeds,supportsTier,type ModelEntry} from '../settings/modelChoices';
import {Menu} from '@base-ui/react/menu';
import {Popover} from '@base-ui/react/popover';
import React,{useEffect,useId,useLayoutEffect,useRef,useState} from 'react';
import {Shield,ShieldCheck,ShieldOff,Check,ChevronDown,ChevronRight,Search,LoaderCircle,RefreshCw,TerminalSquare} from 'lucide-react';
import OpenAIIcon from '@assets/shared/agents/openai.inline.svg';
import ClaudeIcon from '@assets/shared/agents/claude.inline.svg';
import OpenCodeIcon from '@assets/shared/agents/opencode.inline.svg';
import antigravity from '@assets/shared/agents/antigravity.svg';
import PiIcon from '@assets/shared/agents/pi.inline.svg';
import CopilotIcon from '@assets/shared/agents/copilot.inline.svg';
import kimi from '@assets/shared/agents/kimi.png';
import qwen from '@assets/shared/agents/qwen.png';
import cline from '@assets/shared/agents/cline.png';
import kilo from '@assets/shared/agents/kilo.png';
import kiro from '@assets/shared/agents/kiro.png';
import trae from '@assets/shared/agents/trae.png';
import codebuddy from '@assets/shared/agents/codebuddy.png';
import qoder from '@assets/shared/agents/qoder.png';
import grok from '@assets/shared/agents/grok.png';
import muse from '@assets/shared/agents/muse.png';
import mimo from '@assets/shared/agents/mimo.png';
import minimax from '@assets/shared/agents/minimax.png';
import zcode from '@assets/shared/agents/zcode.png';
import hermes from '@assets/shared/agents/hermes.png';
import dsh from '@assets/shared/agents/dsh.png';

export type AgentSelection={agent:string;provider_id?:string;model?:string;permission_mode?:string;reasoning_effort?:string;service_tier?:string;context_window?:number|null};
export const permissionLabel=(mode:string)=>({
  ask_for_approval:uiText('askForApproval'),
  approve_for_me:uiText('approveForMe'),
  full_access:uiText('fullAccess'),
}[mode]||mode);
export const agentNames:Record<string,string>={codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity',pi:'Pi',dsh:'DeepSeek Harness',
  copilot:'GitHub Copilot',kimi:'Kimi Code',qwen:'Qwen Code',cline:'Cline',kilo:'Kilo Code',kiro:'Kiro',traecli:'TRAE CLI',codebuddy:'WorkBuddy Code',qoder:'Qoder',grok:'Grok Build',
  muse:'Muse Code',mimo:'MiMo Code',minimax:'MiniMax Code',zcode:'ZCode',hermes:'Hermes Agent',};
type AgentAccess={id:string;defaults:{permission_mode:string};capabilities:{race_acceptance?:boolean;permission_modes:string[];model_catalog:boolean;steer:boolean}};

type InstalledAgents={ids?:string[];names?:Record<string,string>;error?:string;retry?:()=>void};
export function useInstalledAgents(api:WorkspaceApi,hostId:string,enabled=true){
  const [result,setResult]=useState<{host:string;ids?:string[];names?:Record<string,string>;error?:string}>();
  const [revision,retry]=React.useReducer((n:number)=>n+1,0);
  useEffect(()=>{
    if(!enabled)return;
    let current=true;
    setResult(undefined);
    api<{agents:{id:string;name?:string;installed:boolean}[]}>('agentInstallations',{hostId,executablesOnly:true})
      .then(({agents})=>{if(current)setResult({host:hostId,ids:agents.filter(a=>a.installed).map(a=>a.id),names:Object.fromEntries(agents.flatMap(a=>a.name?[[a.id,a.name]]:[]))})})
      .catch(error=>{if(current)setResult({host:hostId,error:workspaceError(error)})});
    return()=>{current=false};
  },[api,hostId,enabled,revision]);
  return {...(result?.host===hostId?result:undefined),retry};
}

// The whole form uses the same agent defaults, including every runner in a race.
export function useAgentAccess(api:WorkspaceApi,hostId:string,enabled=true){
  const [agents,setAgents]=useState<AgentAccess[]>(),[error,setError]=useState(''),[revision,setRevision]=useState(0);
  useEffect(()=>{
    if(!enabled)return;
    let current=true;
    setAgents(undefined);setError('');
    api<{agents:AgentAccess[]}>('agents',{hostId})
      .then(data=>{if(current)setAgents(data.agents)})
      .catch(e=>{if(current)setError(workspaceError(e))});
    return ()=>{current=false};
  },[api,hostId,enabled,revision]);
  const installed=useInstalledAgents(api,hostId,enabled);
  return {hostId,agents,installed,error,retry:()=>setRevision(n=>n+1)};
}
export type AgentOptions=ReturnType<typeof useAgentAccess>;

const vectorLogos:Record<string,typeof OpenAIIcon>={codex:OpenAIIcon,claude:ClaudeIcon,opencode:OpenCodeIcon,pi:PiIcon,copilot:CopilotIcon};
const imageLogos:Record<string,string>={
  agy:antigravity,kimi,qwen,cline,kilo,kiro,traecli:trae,codebuddy,qoder,grok,muse,mimo,minimax,zcode,hermes,dsh,
};
export function AgentIcon({agent,size=20}:{agent:string;size?:number}){
  const props={'aria-hidden':true,width:size,height:size,style:{flexShrink:0}};
  const Icon=vectorLogos[agent];
  if(Icon)return <Icon {...props}/>;
  if(imageLogos[agent])return <img {...props} className="agent-logo" data-agent={agent} alt="" src={imageLogos[agent]}/>;
  if(agent.startsWith('acp-')&&!agent.startsWith('acp-local-')){
    return <RegistryIcon key={agent} id={agent.slice(4)} size={size}/>;
  }
  return <TerminalSquare {...props}/>;
}

function RegistryIcon({id,size}:{id:string;size:number}){
  const [failed,setFailed]=useState(false);
  if(failed)return <TerminalSquare aria-hidden size={size} style={{flexShrink:0}}/>;
  return <img className="agent-logo registry-logo" alt="" width={size} height={size} loading="lazy" referrerPolicy="no-referrer"
    src={'https://cdn.agentclientprotocol.com/registry/v1/latest/'+encodeURIComponent(id)+'.svg'} onError={()=>setFailed(true)}/>;
}
export function PermissionIcon({mode}:{mode?:string}){return mode==='approve_for_me'?<ShieldCheck size={16}/>:mode==='full_access'?<ShieldOff size={16}/>:<Shield size={16}/>;}
type PickerModel=ModelEntry & {
  aliases?:string[];detail?:string;effortDetails?:Record<string,string>;
};
type Catalog={status:string;models:PickerModel[];customProviders?:{id:string;name:string}[]};
type ProviderOption={id:string;native_agent?:string;source?:string;name:string;builtin?:boolean;kind?:string};

function usePickerData<T>(enabled:boolean,key:string,retry:number,load:()=>Promise<T>):{data?:T;error?:string}{
  const [result,setResult]=useState<{key:string;data?:T;error?:string}>();
  const request=React.useEffectEvent(load);
  useEffect(()=>{
    if(!enabled)return;
    let active=true;
    setResult(last=>last?.error?undefined:last);
    request().then(data=>{if(active)setResult({key,data})},error=>{if(active)setResult({key,error:workspaceError(error)})});
    return()=>{active=false};
  },[enabled,key,retry]);
  return result?.key===key?result:{};
}
export const effortLabel=(value:string)=>({none:uiText('none'),minimal:uiText('minimal'),low:uiText('low'),medium:uiText('medium'),high:uiText('high'),xhigh:uiText('extraHigh'),max:uiText('max'),ultra:uiText('ultra')}[value]||value);
export function AgentPicker({value,currentModel,onChange,api,options,permissionModes,hostId=options?.hostId??'',label=uiText('agentLabel'),disabled=false,busy=false,unified=false,openAbove=false,installed=options?.installed,chooseProvider=true,providerSource,modelCatalog=true,triggerContent,footer,off}:{off?:()=>void;currentModel?:AgentSelection;triggerContent?:React.ReactNode;footer?:React.ReactNode;value:AgentSelection;onChange:(value:AgentSelection)=>void;api:WorkspaceApi;hostId?:string;label?:string;disabled?:boolean;busy?:boolean;options?:AgentOptions;permissionModes?:string[];unified?:boolean;openAbove?:boolean;installed?:InstalledAgents;chooseProvider?:boolean;providerSource?:string;modelCatalog?:boolean|Catalog}){
  const id=useId(),trigger=useRef<HTMLButtonElement>(null),search=useRef<HTMLInputElement>(null);
  const [cascade,setCascade]=useState<string>();
  const [open,setOpen]=useState(false),[query,setQuery]=useState(''),[retry,setRetry]=useState(0);
  const agents=installed?.ids??[];
  const agentIndex=agents.indexOf(value.agent);
  const available=agentIndex>=0;
  const agentStrip=useRef<HTMLDivElement>(null);
  useLayoutEffect(()=>{
    if(open&&available)agentStrip.current?.children[agentIndex]?.scrollIntoView({block:'nearest',inline:'nearest'});
  },[open,available,agentIndex,agents.length]);
  const missing=installed?.ids&&!available&&!unified;
  const agent=value.agent;
  const {data:accounts,error:providerError}=usePickerData(open&&available&&chooseProvider,
    JSON.stringify([hostId,agent]),retry,
    async()=> (await api<{providers:ProviderOption[]}>('providers',{agent,hostId})).providers);
  const pool=accounts?.find(p=>p.native_agent===agent);
  const providerId=value.provider_id??pool?.id;
  const providers=accounts?.filter(p=>!pool||!p.builtin||p.id===value.provider_id)??[];
  const {data,error}=usePickerData(open&&available&&modelCatalog===true&&(!chooseProvider||!!accounts||!!providerError),
    JSON.stringify([hostId,agent,providerId]),retry,
    ()=>api<Catalog>('models',{agent,hostId,provider_id:providerId}));
  const catalog=typeof modelCatalog==='object'?modelCatalog:modelCatalog?data:{status:'unsupported',models:[]};
  const loading=!error&&(!catalog||catalog.status==='loading');
  const descriptor=options?.agents?.find(a=>a.id===value.agent);
  const showAccess=!!(options||permissionModes);
  const access=value.permission_mode??descriptor?.defaults.permission_mode;
  const defaultLabel=uiText('default');
  const shown=currentModel??value;

  function chooseModel(model?:string,effort?:string,provider_id=value.provider_id){
    const speeds=availableSpeeds(model?catalog?.models.find(m=>m.id===model):defaultModel,effort);
    const service_tier=value.service_tier&&supportsTier(speeds,value.service_tier)?value.service_tier:undefined;
    onChange({...value,provider_id,model,reasoning_effort:effort,service_tier,
      context_window:value.context_window&&!model&&!defaultModel?null:value.context_window});
    setCascade(undefined);
    if(!showAccess&&!speeds.service_tiers?.length)setOpen(false);
  }

  const term=query.trim().toLowerCase();
  const models:PickerModel[]=[{id:'',name:defaultLabel},...(catalog?.models??[]).filter(m=>m.id!=='default')];
  const filtered:(PickerModel & {manualProvider?:string})[]=models.filter(m=>!term||[m.name,m.id,...(m.aliases??[])].some(v=>v.toLowerCase().includes(term)));
  const custom=(providerSource??providers.find(p=>p.id===providerId)?.source)==='custom';
  const manualSources=catalog?.customProviders??(custom?[{id:providerId,name:''}]:[]);
  const manualId=manualSources.length?query.trim():'';
  const exact=manualId?filtered.find(m=>m.id===manualId||m.name===manualId||m.aliases?.includes(manualId)):undefined;
  if(manualId&&!exact){
    for(const p of manualSources)filtered.push({id:manualId,name:uiText('useModelId',{id:manualId}),manualProvider:p.id,detail:p.name});
  }
  const defaultModel=catalog?.models.find(m=>m.is_default);
  const selectedModel=value.model||'';
  const selectedEntry=selectedModel?catalog?.models.find(m=>m.id===selectedModel||m.resolved_model===selectedModel)
    :catalog?.models.find(m=>m.id===currentModel?.model)??defaultModel;
  const speeds=availableSpeeds(selectedEntry,value.reasoning_effort);
  const modelList=useRef<HTMLDivElement>(null);
  useLayoutEffect(()=>{
    const list=modelList.current;
    if(!list)return;
    const selected=!query&&list.querySelector<HTMLElement>('[aria-pressed=true]');
    list.scrollTop=selected?selected.offsetTop-Math.floor(list.clientHeight/selected.offsetHeight/2)*selected.offsetHeight:0;
  },[open,loading,agent,providerId,query]);
  return <div className="combined-agent"><span id={id+'-label'} className="combined-agent-label">{label}</span>
    <Popover.Root open={open} onOpenChange={value=>{if(value&&busy)return;setOpen(value);setCascade(undefined);if(value)setQuery('')}}><Popover.Trigger ref={trigger} className="combined-agent-trigger" disabled={disabled&&!busy} aria-disabled={disabled||undefined} aria-busy={busy} aria-labelledby={id+'-label '+id+'-value'}>
      {triggerContent?<span id={id+'-value'}>{triggerContent}</span>:missing?<span id={id+'-value'}>{agents.length?uiText('chooseAgent'):uiText('noInstalledAgentsDetected')}</span>:<>
      {busy?<LoaderCircle className="spin" size={20}/>:<AgentIcon agent={shown.agent}/>}<span id={id+'-value'}><span className="agent-trigger-model"><span className={unified&&shown.model?'sr-only':'agent-trigger-name'}>{installed?.names?.[shown.agent]||agentNames[shown.agent]||shown.agent}{(!unified||shown.model)&&<i> · </i>}</span>{shown.model||(!unified&&(!showAccess&&!chooseProvider?label:defaultLabel))}{shown.reasoning_effort&&<span className="agent-trigger-effort">{unified?' ':<i> · </i>}{effortLabel(shown.reasoning_effort)}</span>}<SpeedMark tier={shown.service_tier}/></span>{showAccess&&!unified&&<span className="agent-trigger-access"><i> · </i><span data-permission={access}>{access ? permissionLabel(access) : defaultLabel}</span></span>}</span>{unified&&<span className="agent-permission-icon" data-permission={access} title={access?permissionLabel(access):undefined}><PermissionIcon mode={access}/></span>}</>}{!triggerContent&&<ChevronDown size={15}/>}
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app, .setup-page')}>
    <Popover.Positioner className="base-positioner" sticky={!openAbove} sideOffset={7} side={unified||openAbove?"top":"bottom"}
      collisionAvoidance={openAbove?{side:"none"}:undefined}
      anchor={unified?()=>trigger.current?.closest('.session-compose')||null:undefined}
      align={unified?"start":"center"} collisionPadding={12}>
    <Popover.Popup className={"combined-agent-panel base-popup"+(unified?" unified-agent-panel":"")} aria-label={label}
      initialFocus={type=>type==='touch'?false:search.current}>
      {off&&<button type="button" className="criteria-off" onClick={()=>{off();setOpen(false)}}>{uiText('criteriaRemove')}</button>}
      {!installed?.ids?(installed?.error?<button type="button" title={installed.error} onClick={installed.retry}><RefreshCw size={15}/>{uiText('retry')}</button>:
        <span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{uiText('loading')}</span>):
        !agents.length?<span className="agent-catalog-status" role="status">{uiText('noInstalledAgentsDetected')}</span>:
        !chooseProvider&&agents.length===1?null:<div className="agent-provider-scroll"><div ref={agentStrip} className="agent-provider-tabs" role="group" aria-label={uiText('chooseAgent')}
        style={{'--agent-count':agents.length,'--agent-index':agentIndex} as React.CSSProperties}>
        {agents.map(agent=>{
          const name=installed?.names?.[agent]||agentNames[agent]||agent;
          return <button key={agent} type="button" aria-label={name} title={name} aria-pressed={value.agent===agent} aria-disabled={disabled||undefined}
            onClick={()=>{if(disabled||agent===value.agent)return;setQuery('');setCascade(undefined);onChange({agent})}}>
            <AgentIcon agent={agent} size={23}/>
          </button>
        })}
      </div></div>}
      {available&&<>
      {chooseProvider&&providers.length>0&&<div className="agent-provider-picker"><ChoicePicker label={uiText('modelAccount')} hideLabel value={providerId||'native-'+agent} onChange={id=>{setQuery('');setCascade(undefined);onChange({...value,provider_id:id,model:undefined,reasoning_effort:undefined,service_tier:undefined,context_window:undefined})}} items={providers.map(p=>({value:p.id,label:`${p.builtin?(installed?.names?.[p.id.slice(7)]||agentNames[p.id.slice(7)]||p.id.slice(7))+ ' · '+uiText('defaultLogin'):p.name} · ${p.kind==='api'?'API':uiText('subscription')}`}))}/></div>}
      {providerError&&<button type="button" onClick={()=>setRetry(n=>n+1)} title={providerError}>{uiText('reloadProviders')}</button>}
      <div className="agent-model-search"><Search size={17}/><input ref={search} aria-label={uiText('searchModels')} placeholder={uiText(manualSources.length?'customModelSearch':'searchModelsPlaceholder')} value={query} onChange={e=>{setQuery(e.target.value);setCascade(undefined)}} onKeyDown={e=>{
        if(e.nativeEvent.isComposing)return;
        if(e.key==='Enter'&&manualId&&!disabled){
          e.preventDefault();
          if(exact)chooseModel(exact.id||undefined);
          else if(manualSources.length===1)chooseModel(manualId,undefined,manualSources[0].id);
          return;
        }
        if(e.key!=='ArrowDown')return;
        e.preventDefault();
        modelList.current?.querySelector<HTMLButtonElement>('.agent-model-option')?.focus();
      }}/></div>
      <div ref={modelList} className="agent-model-list" role="group" aria-label={uiText('models')} aria-busy={loading}
        style={{'--model-rows':Math.min(6,Math.max(3,1+(catalog?.models.length||0)))} as React.CSSProperties}
        onKeyDown={e=>{
          if((e.target as HTMLElement).closest('.agent-effort-menu')||!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;
          const list=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('.agent-model-option')];
          const index=list.indexOf(document.activeElement as HTMLButtonElement);
          if(index<0)return;
          e.preventDefault();
          if(e.key==='ArrowUp'&&!index){search.current?.focus();return}
          list[e.key==='Home'?0:e.key==='End'?list.length-1:e.key==='ArrowDown'?(index+1)%list.length:index-1].focus();
        }}>
        {filtered.map(model=>{
          const info=model.id?model:defaultModel;
          const detail=model.detail&&<small className="agent-model-detail" title={model.detail}>{model.detail}</small>;
          const levels=info?.reasoning_efforts||[];
          const selected=selectedModel===model.id&&(!model.manualProvider||model.manualProvider===providerId);
          if(!levels.length)return <button type="button" className="agent-model-option" key={model.manualProvider??model.id} disabled={disabled} aria-pressed={selected} onMouseEnter={()=>setCascade(undefined)} onClick={()=>chooseModel(model.id||undefined,undefined,model.manualProvider)}><span>{model.name}</span>{detail}{selected&&<Check size={16}/>}</button>;
          return <Menu.Root key={model.id} modal={false} open={cascade===model.id} onOpenChange={next=>setCascade(current=>next?model.id:current===model.id?undefined:current)}>
            <Menu.Trigger openOnHover delay={120} closeDelay={180} className="agent-model-option" disabled={disabled} aria-pressed={selected} onKeyDown={event=>{if(event.key==='ArrowRight'){event.preventDefault();setCascade(model.id)}}}>
              <span>{model.name}</span>{detail}{selected&&<small>{value.reasoning_effort?effortLabel(value.reasoning_effort):defaultLabel}</small>}<ChevronRight size={14}/>
            </Menu.Trigger>
            <Menu.Portal container={document.querySelector('.workspace-app, .setup-page')}><Menu.Positioner className="base-positioner" side="right" align="start" sideOffset={5} collisionPadding={10}
              collisionAvoidance={{fallbackAxisSide:'start'}}
              alignOffset={({side,align,anchor,positioner})=>(side==='top'||side==='bottom')&&align==='start'?anchor.width-positioner.width:0}>
              <Menu.Popup className="agent-effort-menu choice-menu base-popup" aria-label={model.name+' · '+uiText('reasoningEffort')} onKeyDown={event=>{if(event.key==='ArrowLeft'){event.preventDefault();setCascade(undefined)}}}>
                <div className="agent-effort-heading">{uiText('reasoningEffort')}</div>
                <Menu.RadioGroup value={selected?(value.reasoning_effort||''):'__unselected'} onValueChange={effort=>chooseModel(model.id||(effort?info?.id:undefined),effort||undefined)}>
                  {['',...levels].map(effort=><Menu.RadioItem key={effort} nativeButton render={<button type="button"/>} value={effort} closeOnClick><span className="choice-menu-label">{effort?effortLabel(effort):defaultLabel}{info?.effortDetails?.[effort]&&' · '+info.effortDetails[effort]}</span><span className="choice-menu-check"><Menu.RadioItemIndicator><Check size={15}/></Menu.RadioItemIndicator></span></Menu.RadioItem>)}
                </Menu.RadioGroup>
              </Menu.Popup>
            </Menu.Positioner></Menu.Portal>
          </Menu.Root>;
        })}
        {loading&&<span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{uiText('loadingModels')}</span>}
        {catalog?.status==='unsupported'&&<span className="agent-catalog-status">{uiText('modelListUnavailable')}</span>}
        {catalog&&!loading&&filtered.length===0&&<span className="agent-catalog-status">{uiText('noMatchingModels')}</span>}
        {error&&<div className="agent-catalog-error" role="alert"><span>{uiText('couldNotLoadModels')}</span><button type="button" onClick={()=>setRetry(x=>x+1)} aria-label={uiText('retry')} title={error}><RefreshCw size={15}/></button></div>}
      </div>

      {!!speeds.service_tiers?.length&&<ModelSpeed tiers={speeds.service_tiers}
        value={value.service_tier??speeds.default_service_tier??'default'} disabled={disabled}
        onChange={service_tier=>onChange({...value,model:value.model||selectedEntry?.id,service_tier})}/>}
      {options&&agent==='codex'&&<WindowPicker model={selectedEntry} effort={value.reasoning_effort}
        tier={value.service_tier} value={value.context_window} disabled={disabled}
        onChange={context_window=>onChange({...value,context_window,
          model:value.model||(context_window&&!defaultModel?selectedEntry?.id:undefined)})}/>}
      {showAccess&&<div className="agent-access" aria-label={uiText('access')} aria-busy={!permissionModes&&!options?.agents&&!options?.error}>
        <span className="agent-access-label">{uiText('permissions')}</span>
        {options?.error?<button type="button" title={options.error} onClick={options.retry}>
          <RefreshCw size={15}/><span>{uiText('reloadAccessOptions')}</span>
        </button>:!permissionModes&&!options?.agents?<LoaderCircle className="spin" role="status" size={16} aria-label={uiText('loading')}/>:
          (permissionModes??descriptor?.capabilities.permission_modes)?.map(mode=><button type="button" key={mode} data-permission={mode} aria-pressed={access===mode} disabled={disabled} onClick={()=>onChange({...value,permission_mode:mode})}>
            <PermissionIcon mode={mode}/><span>{permissionLabel(mode)}</span>
            <span className="agent-access-check">{access===mode&&<Check size={16}/>}</span>
          </button>)}
      </div>}
      {footer}</>}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
