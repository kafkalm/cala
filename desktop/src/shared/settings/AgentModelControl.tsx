import React,{useEffect,useMemo,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {Switch} from '@base-ui/react/switch';
import {Check,ChevronDown,ChevronRight,LoaderCircle,RefreshCw} from 'lucide-react';
import {type WorkspaceApi,workspaceError} from '../../api/workspace';
import {uiText} from '../../i18n';
import {SpeedMark} from '../topics/ModelSpeed';
import {AgentPicker,effortLabel,permissionLabel,type AgentSelection} from '../topics/AgentPicker';
import type {ModelProvider} from './ProvidersPage';
import {modelChoices,matchingOffers,switchModelSource,type ModelEntry,type Offer,type SourceCatalog} from './modelChoices';

type Policy={auto_switch:boolean;api_fallbacks?:string[]};
type Props={
  api:WorkspaceApi;hostId:string;providers:ModelProvider[];native:string;accounts:Record<string,string>;
  permissionModes?:string[];value:AgentSelection;onChange:(v:AgentSelection)=>void;disabled:boolean;revision:number;
};
function count(offers:Offer[]){
  if(offers.length===1)return offers[0].name+(offers[0].api?' API':'');
  const accounts=offers.filter(o=>!o.api).length;
  const apis=offers.length-accounts;
  return [
    accounts && uiText(accounts===1?'modelOneAccount':'modelAccountCount',{count:accounts}),
    apis && uiText(apis===1?'modelOneApi':'modelApiCount',{count:apis}),
  ].filter(Boolean).join(' · ');
}
export function AgentModelControl({api,hostId,providers,native,accounts,permissionModes,value,onChange,disabled,revision}:Props){
  const {agent,model,reasoning_effort:effort,provider_id:provider}=value;
  const pool=providers.find(p=>p.id===native);
  const source=pool?.native_agent?pool.source:undefined;
  const [retry,setRetry]=useState(0);
  const [results,setResults]=useState<Record<string,{data?:SourceCatalog;error?:string}>>({});
  const [policy,setPolicy]=useState<Policy>(),[saving,setSaving]=useState(false),[error,setError]=useState('');
  const sources=useMemo(()=>[
    {id:native,name:pool?.name??uiText('default'),api:false},
    ...providers.filter(p=>p.kind==='api'&&p.agents.includes(agent)).map(p=>({id:p.id,name:p.name,api:true}))
  ],[providers,native,agent,pool]);

  useEffect(()=>{
    if(!source)return;
    let active=true;
    setResults({});
    for(const s of sources){
      const finish=(data:{data?:SourceCatalog;error?:string})=>{if(active)setResults(old=>({...old,[s.id]:data}))};
      api<{models:ModelEntry[]}>('models',{hostId,agent,provider_id:s.id})
        .then(r=>finish({data:{...s,models:r.models}}),e=>finish({error:workspaceError(e)}));
    }
    return()=>{active=false};
  },[api,agent,hostId,sources,source,retry,revision]);
  useEffect(()=>{
    if(!source)return;
    let active=true;
    api<Policy>('subscriptionPolicy',{hostId,source}).then(r=>{if(active)setPolicy(r)},e=>{if(active)setError(workspaceError(e))});
    return()=>{active=false};
  },[source,api,hostId,retry,revision]);
  async function update(patch:Partial<Policy>){
    setSaving(true);setError('');
    try{setPolicy(await api<Policy>('saveSubscriptionPolicy',{hostId,source,...policy,...patch}))}
    catch(e){setError(workspaceError(e))}finally{setSaving(false)}
  }
  const choices=useMemo(()=>modelChoices(sources.flatMap(s=>results[s.id]?.data??[]),accounts),[sources,results,accounts]);
  const current=choices.find(c=>model?c.offers.some(o=>o.provider===provider&&o.model===model):c.isDefault&&provider===native);
  const matches=matchingOffers(current,effort,value.service_tier);
  const enabled=policy?.api_fallbacks??[];
  const automatic=provider===native&&policy?.auto_switch;
  const active=automatic?matches.filter(o=>!o.api||enabled.includes(o.provider)):matches.filter(o=>o.provider===provider).slice(0,1);
  const label=model?(current?.name??model):uiText('defaultModel');
  const primary=sources.find(s=>s.id===provider);
  const visible=primary?.api?[primary]:sources;
  const loading=visible.some(s=>!results[s.id]);
  const failed=visible.filter(s=>results[s.id]?.error);
  const showSources=sources.length>1||Object.keys(accounts).length>1;
  const catalog=useMemo(()=>({
    status:loading?'loading':'available',
    customProviders:providers.filter(p=>p.source==='custom'&&(primary?.api?p.id===primary.id:p.agents.includes(agent))),
    models:primary?.api?results[primary.id]?.data?.models??[]:choices.map(c=>({
      id:c.id,name:c.name,is_default:c.isDefault,reasoning_efforts:c.levels,
      accounts:c.offers.map(o=>({id:o.account??o.provider,reasoning_efforts:o.levels,service_tiers:o.service_tiers,default_service_tier:o.default_service_tier})),
      aliases:c.offers.map(o=>o.model),
      detail:showSources?count(matchingOffers(c,c.levels.includes(effort??'')?effort:undefined)):undefined,
      effortDetails:showSources?Object.fromEntries(c.levels.map(level=>[level,matchingOffers(c,level)] as const)
        .filter(([,offers])=>offers.length!==c.offers.length).map(([level,offers])=>[level,count(offers)])):undefined,
    })),
  }),[agent,choices,providers,loading,effort,showSources,primary,results]);
  function select(offer?:Offer,level?:string,tier?:string){
    onChange({...value,model:offer?.model,provider_id:offer?.provider??native,reasoning_effort:level,service_tier:tier});
  }
  function change(next:AgentSelection){
    if(!source||primary?.api)return onChange(next);
    if(next.permission_mode!==value.permission_mode)return onChange({...value,permission_mode:next.permission_mode});
    if(!next.model)return select(undefined,next.reasoning_effort,next.service_tier);
    const choice=choices.find(c=>c.id===next.model);
    if(!choice)return onChange(next); // A manually entered custom API model ID.
    const offers=matchingOffers(choice,next.reasoning_effort,next.service_tier);
    select(offers.find(o=>o.provider===provider)??offers[0],next.reasoning_effort,next.service_tier);
  }
  function changeSource(id:string){
    if(id!==provider)onChange({...value,...switchModelSource(id,model?current:undefined,effort,value.service_tier)});
  }
  const backups=sources.filter(s=>s.api&&matches.some(o=>o.provider===s.id));
  const routeLabel=automatic?uiText('autoSwitch'):primary?.api?primary.name+' API':(pool?.name??'')+(pool?.terminal_login?'':uiText('plan'));
  const routeInfo=primary?.api?model||uiText('defaultModel'):count(active)||(loading?uiText('loadingModels'):model?uiText('unavailable'):uiText('default'));
  return <>
    <AgentPicker api={api} hostId={hostId} installed={{ids:[agent]}} label={uiText('defaultModel')}
      value={source&&!primary?.api&&model&&current?{...value,model:current.id}:value} onChange={change}
      modelCatalog={source?catalog:true} chooseProvider={false} permissionModes={permissionModes} disabled={disabled}
      triggerContent={<>
        <strong><span>{label}</span><SpeedMark tier={value.service_tier}/><ChevronDown size={14}/></strong>
        <small data-permission={value.permission_mode}>{[effort&&effortLabel(effort),value.permission_mode&&permissionLabel(value.permission_mode)].filter(Boolean).join(' · ')}</small>
      </>}
      footer={source&&failed.length>0&&<button type="button" className="am-retry" title={failed.map(s=>results[s.id].error).join('\n')} onClick={()=>setRetry(v=>v+1)}><RefreshCw size={13}/>{failed.map(s=>s.name).join(', ')} · {uiText('retry')}</button>}/>
    {source&&<Popover.Root><Popover.Trigger className="am-route-trigger" data-auto={!!automatic} disabled={disabled}>
      <strong>{automatic&&<RefreshCw size={14}/>}<span>{routeLabel}</span><ChevronRight size={14}/></strong>
      <small title={routeInfo}>{routeInfo}</small>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" sideOffset={6} align="end" collisionPadding={12}>
      <Popover.Popup className="am-routing base-popup" aria-label={uiText('modelSource')}>
        {provider===native&&<label className="am-switch">{uiText('autoSwitch')}<Switch.Root className="topic-switch" checked={policy?.auto_switch??false} disabled={!policy||saving} onCheckedChange={v=>void update({auto_switch:v})}><Switch.Thumb/></Switch.Root></label>}
        <button type="button" disabled={disabled} aria-pressed={provider===native} onClick={()=>changeSource(native)}><Check size={15}/>{pool?.name}{!pool?.terminal_login&&uiText('plan')}<small>{matches.filter(o=>!o.api).map(o=>o.name).join(' · ')}</small></button>
        {sources.filter(s=>s.api).map(s=><button key={s.id} type="button" disabled={disabled} aria-pressed={provider===s.id} onClick={()=>changeSource(s.id)}><Check size={15}/><span title={s.name}>{s.name}</span> · API</button>)}
        {automatic&&backups.length>0&&<><strong>{uiText('apiFallbacks')}</strong>{backups.map(s=><label className="am-switch" key={s.id}>{s.name}
          <Switch.Root className="topic-switch" disabled={saving||!policy?.api_fallbacks} checked={enabled.includes(s.id)} onCheckedChange={v=>void update({api_fallbacks:v?[...enabled,s.id]:enabled.filter(id=>id!==s.id)})}><Switch.Thumb/></Switch.Root></label>)}</>}
        {saving&&<LoaderCircle size={15} className="spin"/>}
        {error&&<button type="button" className="settings-error" onClick={()=>{setError('');setRetry(v=>v+1)}}>{error} · {uiText('retry')}</button>}
      </Popover.Popup>
    </Popover.Positioner></Popover.Portal></Popover.Root>}
  </>;
}
