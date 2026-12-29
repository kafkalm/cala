import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {useEffect,useState} from 'react';
import {Switch} from '@base-ui/react/switch';
import {LoaderCircle} from 'lucide-react';
import {AgentPicker,type AgentOptions} from '../topics/AgentPicker';

export type Selection={agent:string;provider_id?:string|null;model:string|null;permission_mode:string;reasoning_effort?:string|null;service_tier?:string|null;context_window?:number|null};
export type Configuration={selected:Selection;effective:Selection|null;pending:boolean;can_update:boolean;account_fallback:boolean};
export type ConfigChange='agent'|'account';

type Props={
  id:string;api:WorkspaceApi;options:AgentOptions;autoSwitch?:boolean;
  visible:boolean;sending:boolean;saving?:ConfigChange;setSaving:(value?:ConfigChange)=>void;
};

export function SessionConfiguration({id,api,options,autoSwitch,visible,sending,saving,setSaving}:Props){
  const agents=options.agents??[];
  const [config,setConfig]=useState<Configuration>();
  const [readError,setReadError]=useState('');
  const [error,setError]=useState<{field:ConfigChange;message:string}>();
  const [fallback,setFallback]=useState(autoSwitch);
  useEffect(()=>setFallback(autoSwitch),[autoSwitch]);

  // A read started before a save must never replace the confirmed selection.
  useEffect(()=>{
    if(!visible||saving)return;
    let alive=true,timer:ReturnType<typeof setTimeout>;
    async function poll(){
      try{
        const data=await api<Configuration>('sessionConfig',{id});
        if(alive){setConfig(data);setReadError('')}
      }catch(e){if(alive)setReadError(workspaceError(e))}
      finally{if(alive)timer=setTimeout(poll,1500)}
    }
    void poll();
    return()=>{alive=false;clearTimeout(timer)};
  },[api,id,visible,saving]);

  const agent=agents.find(p=>p.id===config?.selected.agent);
  async function save(field:ConfigChange,write:()=>Promise<void>){
    if(saving||sending)return;
    setSaving(field);setError(undefined);
    try{await write()}
    catch(e){setError({field,message:workspaceError(e)})}
    finally{setSaving()}
  }
  if(!config)return <span className="chat-provider" role="status">
    {readError||<LoaderCircle className="spin" size={15} aria-label={uiText('loading')}/>}
  </span>;

  const value=config.selected,disabled=!!saving||sending||!config.can_update;
  const current=config.pending?null:config.effective;
  const model=current?.model==='default'?undefined:current?.model;
  const inline=error?.field==='account'&&config.account_fallback;
  const account=config.account_fallback&&<label className="agent-fallback">
    <span>{uiText('accountFallback')}</span>
    {inline&&<span role="alert">{error.message}</span>}
    <Switch.Root className="topic-switch" checked={fallback??false} aria-label={uiText('accountFallback')}
      disabled={fallback===undefined||(disabled&&saving!=='account')} readOnly={saving==='account'} aria-busy={saving==='account'}
      onCheckedChange={auto_switch=>save('account',async()=>{
        await api('setTaskAccount',{id,account:null,auto_switch});
        setFallback(auto_switch);
      })}><Switch.Thumb/></Switch.Root>
  </label>;

  return <div className="session-configuration">
    <div className="session-model-control">
      <AgentPicker options={options} busy={saving==='agent'} footer={account} label={uiText('agentLabel')} unified
        currentModel={current?{agent:current.agent,model:model||undefined,reasoning_effort:current.reasoning_effort||undefined,service_tier:current.service_tier||undefined}:undefined}
        value={{agent:value.agent,model:value.model==='default'?undefined:value.model||undefined,provider_id:value.provider_id||undefined,
          permission_mode:value.permission_mode,context_window:value.context_window,reasoning_effort:value.reasoning_effort||undefined,service_tier:value.service_tier||undefined}}
        modelCatalog={agent?.capabilities.model_catalog}
        disabled={disabled} api={api} onChange={choice=>save('agent',async()=>{
          const next=agents.find(a=>a.id===choice.agent);
          const permission_mode=choice.agent===value.agent?choice.permission_mode||value.permission_mode:next!.defaults.permission_mode;
          const selected=await api<Configuration>('updateSessionConfig',{id,agent:choice.agent,provider_id:choice.provider_id,
            model:choice.model||null,reasoning_effort:choice.reasoning_effort||null,service_tier:choice.service_tier||null,context_window:choice.context_window??null,permission_mode});
          setConfig(selected);
        })}/>
    </div>
    {(error||readError)&&<span role="alert" className="session-error" data-inline={inline}>{error?.message||readError}</span>}
  </div>;
}
