import React,{useEffect,useRef,useState} from 'react';
import {Clock3} from 'lucide-react';
import {AgentPicker,type WorkspaceApi} from '../topics/AgentPicker';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Locale} from '../../i18n';
export type Selection={provider:string;account:string|null;model:string|null;reviewer:string;access:string};
export type Configuration={selected:Selection;effective:Selection|null;pending:boolean;can_update:boolean};
type Provider={id:string;defaults:{reviewer:string;access:string};capabilities:{reviewers:string[];access:string[];account_selection:boolean;model_catalog:boolean}};
export function SessionConfiguration({id,api,locale}:{id:string;api:WorkspaceApi;locale:Locale}){
  const zh=locale==='zh-CN',ref=useRef(api);ref.current=api;
  const [config,setConfig]=useState<Configuration>(),[providers,setProviders]=useState<Provider[]>([]),[accounts,setAccounts]=useState<{id:string;name:string}[]>([]),[busy,setBusy]=useState(false),[error,setError]=useState('');
  const writing=useRef(false);
  useEffect(()=>{let alive=true;let timer:ReturnType<typeof setTimeout>;
    ref.current<{providers:Provider[]}>('providers').then(r=>{if(alive)setProviders(r.providers)}).catch(e=>{if(alive)setError(String(e))});
    async function poll(){try{const c=await ref.current<Configuration>('sessionConfig',{id});if(alive&&!writing.current)setConfig(c)}catch(e){if(alive)setError(String(e))}finally{if(alive)timer=setTimeout(poll,1500)}}
    void poll();return()=>{alive=false;clearTimeout(timer)};
  },[id]);
  const provider=providers.find(p=>p.id===config?.selected.provider);
  useEffect(()=>{if(!provider?.capabilities.account_selection){setAccounts([]);return}let alive=true;ref.current<{id:string;name:string}[]>('codexAccounts').then(a=>{if(alive)setAccounts(a)}).catch(e=>{if(alive)setError(String(e))});return()=>{alive=false}},[provider?.id]);
  async function update(selected:Selection){if(writing.current)return;writing.current=true;setBusy(true);setError('');try{setConfig(await ref.current<Configuration>('updateSessionConfig',{id,...selected}))}catch(e){setError(String(e));try{setConfig(await ref.current<Configuration>('sessionConfig',{id}))}catch{}}finally{writing.current=false;setBusy(false)}}
  if(!config)return <span className="chat-provider" role="status">{error||'…'}</span>;
  const value=config.selected,disabled=busy||!config.can_update;
  const labels:Record<string,string>={user:zh?'手动审批':'Ask me',auto_review:'Approve For Me','read-only':zh?'只读':'Read Only','workspace-write':zh?'工作区写入':'Workspace','full-access':'Full Access',supervised:zh?'需批准':'Supervised'};
  return <div className="session-configuration">
    <AgentPicker label="Agent" hideAccess value={{provider:value.provider,model:value.model||undefined,autonomy:value.access}} providers={providers.map(p=>p.id)} account={value.account} modelCatalog={provider?.capabilities.model_catalog??false} disabled={disabled} locale={locale} api={api} onChange={choice=>{
      const changed=choice.provider!==value.provider,p=providers.find(p=>p.id===choice.provider)!;
      void update({...value,provider:choice.provider,model:choice.model||null,...(changed?{account:null,reviewer:p.defaults.reviewer,access:p.defaults.access}:{})});
    }}/>
    {provider?.capabilities.account_selection&&accounts.length>0&&<ChoicePicker hideLabel label={zh?'账号':'Account'} value={value.account||''} disabled={disabled} items={accounts.map(a=>({value:a.id,label:a.name}))} onChange={account=>void update({...value,account})}/>}
    {(['reviewer','access'] as const).map(key=>{const options=provider?.capabilities[key==='reviewer'?'reviewers':'access']||[];return options.length>1?<ChoicePicker key={key} hideLabel label={key==='reviewer'?(zh?'审批':'Review'):(zh?'权限':'Access')} value={value[key]} disabled={disabled} items={options.map(v=>({value:v,label:labels[v]||v}))} onChange={v=>void update({...value,[key]:v})}/>:null})}
    {config.pending&&<span className="session-config-pending" role="status" title={(zh?'下一轮生效；当前：':'Next turn; current: ')+(config.effective?`${config.effective.provider} · ${config.effective.model||'Default'} · ${labels[config.effective.reviewer]} · ${labels[config.effective.access]}`:'—')}><Clock3 size={12}/>{zh?'下轮':'Next turn'}</span>}
    {error&&<span role="alert" className="session-error">{error}</span>}
  </div>;
}
