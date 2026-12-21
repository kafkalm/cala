import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {Menu} from '@base-ui/react/menu';
import {Popover} from '@base-ui/react/popover';
import React,{useEffect,useId,useLayoutEffect,useRef,useState} from 'react';
import {Shield,ShieldCheck,ShieldOff,Check,ChevronDown,ChevronRight,Search,LoaderCircle,RefreshCw,TerminalSquare,Pi} from 'lucide-react';
import {OpenAIIcon,ClaudeIcon} from '../../ui/AgentBrandIcons';

export type AgentSelection={agent:string;provider_id?:string;model?:string;permission_mode?:string;reasoning_effort?:string};
export const permissionLabel=(mode:string)=>({
  ask_for_approval:uiText('askForApproval'),
  approve_for_me:uiText('approveForMe'),
  full_access:uiText('fullAccess'),
}[mode]||mode);
export const agentNames:Record<string,string>={codex:'Codex',claude:'Claude',opencode:'OpenCode',agy:'Antigravity',pi:'Pi',dsh:'DeepSeek Harness'};
type AgentAccess={id:string;defaults:{permission_mode:string};capabilities:{permission_modes:string[];model_catalog:boolean;steer:boolean}};

type InstalledAgents={ids?:string[];error?:string;retry?:()=>void};
export function useInstalledAgents(api:WorkspaceApi,hostId:string,enabled=true){
  const [result,setResult]=useState<{host:string;ids?:string[];error?:string}>();
  const [revision,retry]=React.useReducer((n:number)=>n+1,0);
  useEffect(()=>{
    if(!enabled)return;
    let current=true;
    setResult(undefined);
    api<{agents:{id:string;installed:boolean}[]}>('agentInstallations',{hostId,executablesOnly:true})
      .then(({agents})=>{if(current)setResult({host:hostId,ids:agents.filter(a=>a.installed).map(a=>a.id)})})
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

export function AgentIcon({agent,size=20}:{agent:string;size?:number}){
  if(agent==='codex')return <OpenAIIcon size={size}/>;
  if(agent==='claude')return <ClaudeIcon size={size}/>;
  if(agent==='pi')return <Pi aria-hidden="true" size={size} style={{flexShrink:0}}/>;
  if(agent==='dsh')return <TerminalSquare aria-hidden="true" size={size} style={{flexShrink:0}}/>;
  // Official mark: https://antigravity.google/favicon.svg
  // Normalize the visible mark, not the favicon canvas; preserve the shared size and alignment.
  if(agent==='agy')return <img aria-hidden="true" alt="" width={size} height={size} style={{flexShrink:0}} src="data:image/svg+xml,%3Csvg%20width%3D%22120%22%20height%3D%22120%22%20viewBox%3D%2224%2023%2088%2088%22%20fill%3D%22none%22%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%3E%0A%20%20%3Cg%20transform%3D%22translate%2812%2010%29%22%3E%0A%20%20%20%20%3Cpath%20d%3D%22M89.6992%2093.695C94.3659%2097.195%20101.366%2094.8617%2094.9492%2088.445C75.6992%2069.7783%2079.7825%2018.445%2055.8659%2018.445C31.9492%2018.445%2036.0325%2069.7783%2016.7825%2088.445C9.78251%2095.445%2017.3658%2097.195%2022.0325%2093.695C40.1159%2081.445%2038.9492%2059.8617%2055.8659%2059.8617C72.7825%2059.8617%2071.6159%2081.445%2089.6992%2093.695Z%22%20fill%3D%22%233186FF%22%2F%3E%0A%20%20%20%20%3Cmask%20id%3D%22ag_fav_m%22%20style%3D%22mask-type%3Aalpha%22%20maskUnits%3D%22userSpaceOnUse%22%20x%3D%2213%22%20y%3D%2218%22%20width%3D%2285%22%20height%3D%2278%22%3E%0A%20%20%20%20%20%20%3Cpath%20d%3D%22M89.6992%2093.695C94.3659%2097.195%20101.366%2094.8617%2094.9492%2088.445C75.6992%2069.7783%2079.7825%2018.445%2055.8659%2018.445C31.9492%2018.445%2036.0325%2069.7783%2016.7825%2088.445C9.78251%2095.445%2017.3658%2097.195%2022.0325%2093.695C40.1159%2081.445%2038.9492%2059.8617%2055.8659%2059.8617C72.7825%2059.8617%2071.6159%2081.445%2089.6992%2093.695Z%22%20fill%3D%22black%22%2F%3E%0A%20%20%20%20%3C%2Fmask%3E%0A%20%20%20%20%3Cg%20mask%3D%22url%28%23ag_fav_m%29%22%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f0%29%22%3E%3Cellipse%20cx%3D%2222.7873%22%20cy%3D%2226.8098%22%20rx%3D%2222.7873%22%20ry%3D%2226.8098%22%20transform%3D%22matrix%28-0.112784%200.99362%20-0.99362%20-0.112781%2066.2473%20-15.5344%29%22%20fill%3D%22%23FFE432%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f1%29%22%3E%3Cellipse%20cx%3D%2296.491%22%20cy%3D%2235.1231%22%20rx%3D%2229.5007%22%20ry%3D%2230.1492%22%20transform%3D%22rotate%2876.9243%2096.491%2035.1231%29%22%20fill%3D%22%23FC413D%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f2%29%22%3E%3Cellipse%20cx%3D%229.02988%22%20cy%3D%2241.6647%22%20rx%3D%2230.832%22%20ry%3D%2239.9417%22%20transform%3D%22rotate%2874.1257%209.02988%2041.6647%29%22%20fill%3D%22%2300B95C%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f3%29%22%3E%3Cellipse%20cx%3D%2211.2212%22%20cy%3D%2242.8915%22%20rx%3D%2230.22%22%20ry%3D%2233.2695%22%20transform%3D%22rotate%2845.6065%2011.2212%2042.8915%29%22%20fill%3D%22%2300B95C%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f4%29%22%3E%3Cellipse%20cx%3D%2275.7546%22%20cy%3D%22104.822%22%20rx%3D%2229.0177%22%20ry%3D%2227.943%22%20transform%3D%22rotate%2876.9243%2075.7546%20104.822%29%22%20fill%3D%22%233186FF%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f5%29%22%3E%3Cellipse%20cx%3D%2233.5661%22%20cy%3D%2235.4043%22%20rx%3D%2233.5661%22%20ry%3D%2235.4043%22%20transform%3D%22matrix%28-0.409539%200.912293%20-0.912294%20-0.409537%20101.25%20-15.1674%29%22%20fill%3D%22%23FBBC04%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f6%29%22%3E%3Cpath%20d%3D%22M2.56802%20149.695C-15.8116%20142.48%2015.5987%2083.1163%2023.4093%2063.2203C31.22%2043.3244%2052.4514%2033.0447%2070.831%2040.26C89.2107%2047.4753%20110.996%2087.2162%20103.185%20107.112C95.3742%20127.008%2020.9477%20156.91%202.56802%20149.695Z%22%20fill%3D%22%233186FF%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f7%29%22%3E%3Cpath%20d%3D%22M113.934%2075.8079C109.013%2081.5509%2096.1724%2078.6224%2085.253%2069.2667C74.3335%2059.911%2069.4704%2047.6711%2074.391%2041.928C79.3116%2036.185%2092.1525%2039.1136%20103.072%2048.4692C113.991%2057.8249%20118.855%2070.0648%20113.934%2075.8079Z%22%20fill%3D%22%23749BFF%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f8%29%22%3E%3Cellipse%20cx%3D%2292.611%22%20cy%3D%2223.7962%22%20rx%3D%2244.2411%22%20ry%3D%2227.5016%22%20transform%3D%22rotate%2834.0763%2092.611%2023.7962%29%22%20fill%3D%22%23FC413D%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%20%20%3Cg%20filter%3D%22url%28%23ag_fav_f9%29%22%3E%3Cellipse%20cx%3D%2223.4949%22%20cy%3D%2229.5887%22%20rx%3D%2223.7071%22%20ry%3D%2213.7869%22%20transform%3D%22rotate%28112.516%2023.4949%2029.5887%29%22%20fill%3D%22%23FFEE48%22%2F%3E%3C%2Fg%3E%0A%20%20%20%20%3C%2Fg%3E%0A%20%20%3C%2Fg%3E%0A%20%20%3Cdefs%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f0%22%20x%3D%222.49348%22%20y%3D%22-26.5423%22%20width%3D%2269.0899%22%20height%3D%2261.2525%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%223.89034%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f1%22%20x%3D%2228.7524%22%20y%3D%22-32.0333%22%20width%3D%22135.477%22%20height%3D%22134.313%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2218.8078%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f2%22%20x%3D%22-62.2884%22%20y%3D%22-21.9253%22%20width%3D%22142.637%22%20height%3D%22127.18%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2215.9884%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f3%22%20x%3D%22-52.5697%22%20y%3D%22-20.8346%22%20width%3D%22127.582%22%20height%3D%22127.452%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2215.9884%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f4%22%20x%3D%2217.3619%22%20y%3D%2245.4646%22%20width%3D%22116.786%22%20height%3D%22118.715%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2215.1937%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f5%22%20x%3D%22-7.44765%22%20y%3D%22-60.4737%22%20width%3D%22125.303%22%20height%3D%22122.858%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2213.7698%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f6%22%20x%3D%22-27.7086%22%20y%3D%2213.3597%22%20width%3D%22157.119%22%20height%3D%22162.029%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2212.297%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f7%22%20x%3D%2250.4638%22%20y%3D%2216.981%22%20width%3D%2287.3973%22%20height%3D%2283.7738%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2211.0036%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f8%22%20x%3D%2234.2604%22%20y%3D%22-28.457%22%20width%3D%22116.701%22%20height%3D%22104.506%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%229.29385%22%2F%3E%3C%2Ffilter%3E%0A%20%20%20%20%3Cfilter%20id%3D%22ag_fav_f9%22%20x%3D%22-15.1522%22%20y%3D%22-15.9493%22%20width%3D%2277.2941%22%20height%3D%2291.076%22%20filterUnits%3D%22userSpaceOnUse%22%20color-interpolation-filters%3D%22sRGB%22%3E%3CfeGaussianBlur%20stdDeviation%3D%2211.5027%22%2F%3E%3C%2Ffilter%3E%0A%20%20%3C%2Fdefs%3E%0A%3C%2Fsvg%3E%0A"/>;
  // OpenCode mark adapted from Orca's MIT-licensed provider-icons.tsx.
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 240 300"><path d="M180 240H60V120H180V240Z" fill="#77717d"/><path d="M180 60H60V240H180V60ZM240 300H0V0H240V300Z" fill="currentColor"/></svg>;
}
export function PermissionIcon({mode}:{mode?:string}){return mode==='approve_for_me'?<ShieldCheck size={16}/>:mode==='full_access'?<ShieldOff size={16}/>:<Shield size={16}/>;}
type PickerModel={
  id:string;name:string;is_default?:boolean;reasoning_efforts?:string[];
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
export function AgentPicker({value,onChange,api,options,permissionModes,hostId=options?.hostId??'',label=uiText('agentLabel'),disabled=false,busy=false,unified=false,installed=options?.installed,chooseProvider=true,providerSource,modelCatalog=true,triggerContent,footer}:{triggerContent?:React.ReactNode;footer?:React.ReactNode;value:AgentSelection;onChange:(value:AgentSelection)=>void;api:WorkspaceApi;hostId?:string;label?:string;disabled?:boolean;busy?:boolean;options?:AgentOptions;permissionModes?:string[];unified?:boolean;installed?:InstalledAgents;chooseProvider?:boolean;providerSource?:string;modelCatalog?:boolean|Catalog}){
  const id=useId(),trigger=useRef<HTMLButtonElement>(null),search=useRef<HTMLInputElement>(null);
  const [cascade,setCascade]=useState<string>();
  const [open,setOpen]=useState(false),[query,setQuery]=useState(''),[retry,setRetry]=useState(0);
  const agents=installed?.ids??[];
  const agentIndex=agents.indexOf(value.agent);
  const available=agentIndex>=0;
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

  function chooseModel(model?:string,effort?:string,provider_id=value.provider_id){
    onChange({...value,provider_id,model,reasoning_effort:effort});
    setCascade(undefined);
    if(!showAccess)setOpen(false);
  }

  const term=query.trim().toLowerCase();
  const models:PickerModel[]=[{id:'',name:defaultLabel},...(catalog?.models??[])];
  const filtered:(PickerModel & {manualProvider?:string})[]=models.filter(m=>!term||[m.name,m.id,...(m.aliases??[])].some(v=>v.toLowerCase().includes(term)));
  const custom=(providerSource??providers.find(p=>p.id===providerId)?.source)==='custom';
  const manualSources=catalog?.customProviders??(custom?[{id:providerId,name:''}]:[]);
  const manualId=manualSources.length?query.trim():'';
  const exact=manualId?filtered.find(m=>m.id===manualId||m.name===manualId||m.aliases?.includes(manualId)):undefined;
  if(manualId&&!exact){
    for(const p of manualSources)filtered.push({id:manualId,name:uiText('useModelId',{id:manualId}),manualProvider:p.id,detail:p.name});
  }
  const defaultModel=catalog?.models.find(m=>m.is_default);
  const modelList=useRef<HTMLDivElement>(null);
  useLayoutEffect(()=>{
    const list=modelList.current;
    if(!list)return;
    const selected=!query&&list.querySelector<HTMLElement>('[aria-pressed=true]');
    list.scrollTop=selected?selected.offsetTop-(list.clientHeight-selected.offsetHeight)/2:0;
  },[open,loading,agent,providerId,query]);
  return <div className="combined-agent"><span id={id+'-label'} className="combined-agent-label">{label}</span>
    <Popover.Root open={open} onOpenChange={value=>{if(value&&busy)return;setOpen(value);setCascade(undefined);if(value)setQuery('')}}><Popover.Trigger ref={trigger} className="combined-agent-trigger" disabled={disabled&&!busy} aria-disabled={disabled||undefined} aria-busy={busy} aria-labelledby={id+'-label '+id+'-value'}>
      {triggerContent?<span id={id+'-value'}>{triggerContent}</span>:missing?<span id={id+'-value'}>{agents.length?uiText('chooseAgent'):uiText('noInstalledAgentsDetected')}</span>:<>
      {busy?<LoaderCircle className="spin" size={20}/>:<AgentIcon agent={value.agent}/>}<span id={id+'-value'}><span className="agent-trigger-model"><span className={unified&&value.model?'sr-only':'agent-trigger-name'}>{agentNames[value.agent]||value.agent}<i> · </i></span>{value.model||(!showAccess&&!chooseProvider?label:defaultLabel)}{value.reasoning_effort&&<span className="agent-trigger-effort">{unified?' ':<i> · </i>}{effortLabel(value.reasoning_effort)}</span>}</span>{showAccess&&!unified&&<span className="agent-trigger-access"><i> · </i><span data-permission={access}>{access ? permissionLabel(access) : defaultLabel}</span></span>}</span>{unified&&<span className="agent-permission-icon" data-permission={access} title={access?permissionLabel(access):undefined}><PermissionIcon mode={access}/></span>}</>}{!triggerContent&&<ChevronDown size={15}/>}
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app, .setup-page')}>
    <Popover.Positioner className="base-positioner" sticky sideOffset={7} side={unified?"top":"bottom"}
      anchor={unified?()=>trigger.current?.closest('.session-compose')||null:undefined}
      align={unified?"start":"center"} collisionPadding={12}>
    <Popover.Popup className={"combined-agent-panel base-popup"+(unified?" unified-agent-panel":"")} aria-label={label}
      initialFocus={type=>type==='touch'?false:search.current}>
      {!installed?.ids?(installed?.error?<button type="button" title={installed.error} onClick={installed.retry}><RefreshCw size={15}/>{uiText('retry')}</button>:
        <span className="agent-catalog-status" role="status"><LoaderCircle className="spin" size={15}/>{uiText('loading')}</span>):
        !agents.length?<span className="agent-catalog-status" role="status">{uiText('noInstalledAgentsDetected')}</span>:
        !chooseProvider&&agents.length===1?null:<div className="agent-provider-tabs" role="group" aria-label={uiText('chooseAgent')}
        style={{'--agent-count':agents.length,'--agent-index':agentIndex} as React.CSSProperties}>
        {agents.map(agent=>{
          const name=agentNames[agent]||agent;
          return <button key={agent} type="button" aria-label={name} title={name} aria-pressed={value.agent===agent} aria-disabled={disabled||undefined}
            onClick={()=>{if(disabled||agent===value.agent)return;setQuery('');setCascade(undefined);onChange({agent})}}>
            <AgentIcon agent={agent} size={23}/>{unified&&<span>{name}</span>}
          </button>
        })}
      </div>}
      {available&&<>
      {chooseProvider&&providers.length>0&&<div className="agent-provider-picker"><ChoicePicker label={uiText('modelAccount')} hideLabel value={providerId||'native-'+agent} onChange={id=>{setQuery('');setCascade(undefined);onChange({...value,provider_id:id,model:undefined,reasoning_effort:undefined})}} items={providers.map(p=>({value:p.id,label:`${p.builtin?(agentNames[p.id.slice(7)]||p.id.slice(7))+' · '+uiText('defaultLogin'):p.name} · ${p.kind==='api'?'API':uiText('subscription')}`}))}/></div>}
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
          const selected=(value.model||'')===model.id&&(!model.manualProvider||model.manualProvider===providerId);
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

      {showAccess&&<div className="agent-access" aria-label={uiText('access')} aria-busy={!permissionModes&&!options?.agents&&!options?.error}>
        {unified&&<span className="agent-access-label">{uiText('permissions')}</span>}
        {options?.error?<button type="button" title={options.error} onClick={options.retry}>
          <RefreshCw size={15}/><span>{uiText('reloadAccessOptions')}</span>
        </button>:!permissionModes&&!options?.agents?<LoaderCircle className="spin" role="status" size={16} aria-label={uiText('loading')}/>:
          (permissionModes??descriptor?.capabilities.permission_modes)?.map(mode=><button type="button" key={mode} data-permission={mode} aria-pressed={access===mode} disabled={disabled} onClick={()=>onChange({...value,permission_mode:mode})}>
            {unified&&<PermissionIcon mode={mode}/>}<span>{permissionLabel(mode)}</span>
            {unified&&<span className="agent-access-check">{access===mode&&<Check size={16}/>}</span>}
          </button>)}
      </div>}
      {footer}</>}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
