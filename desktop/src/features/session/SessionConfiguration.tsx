import React,{useEffect,useRef,useState} from 'react';
import {Clock3} from 'lucide-react';
import {AgentPicker,permissionLabels,type WorkspaceApi} from '../topics/AgentPicker';
import type {Locale} from '../../i18n';
export type Selection={agent:string;provider_id?:string|null;model:string|null;permission_mode:string;reasoning_effort?:string|null};
export type Configuration={selected:Selection;effective:Selection|null;pending:boolean;can_update:boolean};
type Agent={id:string;defaults:{permission_mode:string};capabilities:{permission_modes:string[];model_catalog:boolean}};
export function SessionConfiguration({id,api,locale}:{id:string;api:WorkspaceApi;locale:Locale}){
  const zh=locale==='zh-CN',ref=useRef(api);ref.current=api;
  const [config,setConfig]=useState<Configuration>(),[agents,setAgents]=useState<Agent[]>([]),[busy,setBusy]=useState(false),[error,setError]=useState('');
  const [fallback,setFallback]=useState<boolean>();
  const writing=useRef(false);
  useEffect(()=>{let alive=true;let timer:ReturnType<typeof setTimeout>;
    ref.current<{agents:Agent[]}>('agents').then(r=>{if(alive)setAgents(r.agents)}).catch(e=>{if(alive)setError(String(e))});
    async function poll(){try{const [c,task]=await Promise.all([ref.current<Configuration>('sessionConfig',{id}),ref.current<{session:{auto_switch:boolean}}>('getTask',{id})]);if(alive&&!writing.current){setConfig(c);setFallback(task.session.auto_switch)}}catch(e){if(alive)setError(String(e))}finally{if(alive)timer=setTimeout(poll,1500)}}
    void poll();return()=>{alive=false;clearTimeout(timer)};
  },[id]);
  const agent=agents.find(p=>p.id===config?.selected.agent);
  async function update(selected:Selection){if(writing.current)return;writing.current=true;setBusy(true);setError('');try{setConfig(await ref.current<Configuration>('updateSessionConfig',{id,...selected}))}catch(e){setError(String(e));try{setConfig(await ref.current<Configuration>('sessionConfig',{id}))}catch{}}finally{writing.current=false;setBusy(false)}}
  if(!config)return <span className="chat-provider" role="status">{error||'…'}</span>;
  const value=config.selected,disabled=busy||!config.can_update;
  return <div className="session-configuration">
    <div className="session-model-control"><AgentPicker footer={value.agent==='codex'&&(!value.provider_id||value.provider_id==='native-codex'||value.provider_id.startsWith('account-'))?<label className="agent-fallback"><span>{zh?'账号自动切换':'Account fallback'}</span><input type="checkbox" role="switch" checked={fallback||false} disabled={disabled||fallback===undefined} onChange={async e=>{const auto_switch=e.target.checked;writing.current=true;setBusy(true);setError('');try{await ref.current('setTaskAccount',{id,account:null,auto_switch});setFallback(auto_switch)}catch(e){setError(String(e))}finally{writing.current=false;setBusy(false)}}}/></label>:undefined} label="Agent" unified value={{agent:value.agent,model:value.model||undefined,provider_id:value.provider_id||undefined,permission_mode:value.permission_mode,reasoning_effort:value.reasoning_effort||undefined}} agents={agents.map(p=>p.id)} modelCatalog={agent?.capabilities.model_catalog??false} disabled={disabled} locale={locale} api={api} onChange={choice=>{
      const changed=choice.agent!==value.agent,p=agents.find(p=>p.id===choice.agent)!;
      void update({...value,agent:choice.agent,provider_id:choice.provider_id,model:choice.model||null,reasoning_effort:choice.reasoning_effort||null,permission_mode:choice.permission_mode||value.permission_mode,...(changed?{permission_mode:p.defaults.permission_mode}:{})});
    }}/>
    {config.pending&&<span className="session-config-pending" role="status" title={(zh?'下一轮生效；当前：':'Next turn; current: ')+(config.effective?`${config.effective.agent} · ${config.effective.model||'Default'} · ${permissionLabels[config.effective.permission_mode]}`:'—')}><Clock3 size={12}/></span>}
    </div>

    {error&&<span role="alert" className="session-error">{error}</span>}
  </div>;
}
