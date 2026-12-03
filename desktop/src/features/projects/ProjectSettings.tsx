import React,{useEffect,useId,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {Check,Laptop,LoaderCircle,RefreshCw} from 'lucide-react';
import {accountApi,connections,type Account} from '../../api/accounts';
import {ConnectionIcon} from '../settings/ConnectionIcon';
import type {Appearance} from '../../useAppearance';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentPicker,type AgentSelection,type WorkspaceApi} from '../topics/AgentPicker';

export type SettingsProject={id:string;name:string;workdir?:string|null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Commander={agent:string;model?:string|null};
type Platform='feishu'|'slack';
type Binding={project_id:string;account:string;kind:string;target:string;platform?:Platform};
type Destination={account:string;target:string};
const platforms:Platform[]=['feishu','slack'];
const choice=(agent='codex',model?:string|null,provider?:string|null):AgentSelection=>({agent,provider_id:provider||undefined,model:model||undefined});

export function ProjectSettings({project,api,appearance,hostId='',deviceName,onSaved,allowedFeishuIds,allowedSlackIds,spaceId='',radar,initialTab='general'}:{
  project:SettingsProject;api:WorkspaceApi;appearance:Appearance;hostId?:string;deviceName?:string;
  onSaved?:()=>void|Promise<void>;allowedFeishuIds?:string[]|null;allowedSlackIds?:string[]|null;spaceId?:string;radar?:React.ReactNode;initialTab?:string;
}){
  const zh=appearance.locale==='zh-CN',id=useId();
  const [tab,setTab]=useState(initialTab);
  useEffect(()=>setTab(initialTab),[initialTab]);
  const [agent,setAgent]=useState(()=>choice(project.default_agent,project.default_model,project.default_provider_id));
  const [fallback,setFallback]=useState<{account:string|null;auto_switch:boolean}>();
  useEffect(()=>{let active=true;setFallback(undefined);api<{account:string|null;auto_switch:boolean}>('projectAccount',{hostId,id:project.id}).then(v=>{if(active)setFallback(v)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[api,hostId,project.id]);
  const [worktree,setWorktree]=useState(!!project.default_worktree);
  const [commander,setCommander]=useState<Commander|null>();
  const [commanderChoice,setCommanderChoice]=useState(()=>choice('agy'));
  const [commanderError,setCommanderError]=useState('');
  const [destinations,setDestinations]=useState<Record<Platform,Destination>>();
  const savedDestinations=useRef<Record<Platform,Destination>|undefined>(undefined);
  const [accounts,setAccounts]=useState<Record<Platform,Account[]>>({feishu:[],slack:[]});
  const [messageError,setMessageError]=useState(''),[retry,setRetry]=useState(0);
  const [saving,setSaving]=useState(false),[error,setError]=useState(''),[saved,setSaved]=useState(false),[notice,setNotice]=useState('');
  const savedCommander=useRef<Commander|null>(null);
  useEffect(()=>{
    setAgent(choice(project.default_agent,project.default_model,project.default_provider_id));setWorktree(!!project.default_worktree);
  },[project.id,hostId]);
  useEffect(()=>{
    let current=true;
    setCommander(undefined);setDestinations(undefined);setCommanderError('');setMessageError('');setError('');setSaved(false);setNotice('');
    api<Commander|null>('orchestrator',{id:project.id,hostId}).then(value=>{if(current){setCommander(value);savedCommander.current=value;setCommanderChoice(choice(value?.agent||'agy',value?.model))}}).catch(e=>{if(current)setCommanderError(String(e))});
    const catalog=hostId?Promise.all([accountApi<Account[]>('accounts'),accountApi<Account[]>('slackAccounts')]).then(([feishu,slack])=>({feishu,slack})):connections();
    const bindings=hostId?accountApi<Binding[]>('remoteChannels',{executor:hostId,project:project.id}):Promise.all([
      accountApi<{bindings:Binding[]}>('feishuBindings'),accountApi<{bindings:Binding[]}>('slackBindings'),accountApi<(Binding&{owner:string})[]>('externalChannels',{project:project.id})
    ]).then(([feishu,slack,external])=>[...external.map(b=>({...b,account:b.owner+'/'+b.account})),...feishu.bindings.map(b=>({...b,platform:'feishu' as const})),...slack.bindings.map(b=>({...b,platform:'slack' as const}))]);
    Promise.all([catalog,bindings]).then(([list,rows])=>{if(current){
      const destination=(platform:Platform)=>{const binding=rows.find(b=>b.platform===platform&&b.project_id===project.id&&b.kind==='chat');return {account:binding?.account||'',target:binding?.target||''}};
      const loaded={feishu:destination('feishu'),slack:destination('slack')};setDestinations(loaded);savedDestinations.current=loaded;setAccounts(list);
    }}).catch(e=>{if(current)setMessageError(String(e))});
    return()=>{current=false};
  },[project.id,hostId,retry]);
  const edit=()=>{setSaved(false);setError('');setNotice('')};
  async function save(e:React.FormEvent){
    e.preventDefault();if(saving)return;if(destinations&&platforms.some(p=>destinations[p].account&&!destinations[p].target.trim())){setTab('messages');setError(zh?'请填写群或频道 ID':'Enter the chat or channel ID');return}setSaving(true);setError('');setSaved(false);
    try{
      await api('projectSettings',{id:project.id,hostId,default_agent:agent.agent,default_provider_id:agent.provider_id,default_model:agent.model||null,default_worktree:worktree});
      if(fallback)await api('setProjectAccount',{hostId,id:project.id,...fallback});
      if(commander!==undefined){
        const config=commander?{agent:commanderChoice.agent,model:commanderChoice.model||null}:null;
        if(JSON.stringify(config)!==JSON.stringify(savedCommander.current)){await api('setOrchestrator',{id:project.id,hostId,config});savedCommander.current=config}
      }
      if(destinations){
        for(const platform of platforms){
          const value=destinations[platform],previous=savedDestinations.current?.[platform];
          if(value.account===previous?.account&&value.target===previous?.target)continue;
          await accountApi('channelDestination',{host:hostId,project:project.id,space:spaceId,platform,account:value.account||previous?.account||'',target:value.account?value.target.trim():''});
          if(savedDestinations.current)savedDestinations.current={...savedDestinations.current,[platform]:value};
          if(!window.calaSpaces)setNotice(appearance.t('previewDesktopAction'));
        }
      }
      await onSaved?.();setSaved(true);
    }catch(e){setError(String(e))}finally{setSaving(false)}
  }
  return <div className="project-settings-page" aria-labelledby={id+'-title'}>
    <header className="project-settings-heading"><h1 id={id+'-title'}>{project.name}</h1></header>
    <Tabs.Root className="project-settings-tab-content" value={tab} onValueChange={value=>setTab(String(value))}><Tabs.List className="project-settings-tabs" aria-label={zh?'项目设置':'Project settings'}><Tabs.Tab value="general">{zh?'通用':'General'}</Tabs.Tab>{radar&&<Tabs.Tab value="radar">Radar</Tabs.Tab>}<Tabs.Tab value="agent">{zh?'执行':'Execution'}</Tabs.Tab><Tabs.Tab value="messages">{zh?'群与频道':'Channels'}</Tabs.Tab></Tabs.List>
    <form id={id+'-form'} onSubmit={save} hidden={tab==='radar'}>
    <Tabs.Panel value="general">
    <section className="project-settings-section" aria-labelledby={id+'-repository'}>
      <h2 id={id+'-repository'}>{zh?'仓库':'Repository'}</h2>
      <div className="project-settings-glass"><div className="project-repository-row"><Laptop size={21}/><span>{deviceName||(hostId?(zh?'远端设备':'Remote device'):(zh?'本机':'This Mac'))}</span><code title={project.workdir||''}>{project.workdir||(zh?'未关联仓库':'No repository linked')}</code></div>
</div>
    </section>
    </Tabs.Panel><Tabs.Panel value="agent"><section className="project-settings-section"><label className="project-settings-toggle"><span>Worktree</span><input type="checkbox" role="switch" name="worktree" checked={worktree} onChange={e=>{setWorktree(e.target.checked);edit()}} disabled={saving}/></label></section>

    <section className="project-settings-section">
      <AgentPicker label={zh?'默认 Agent':'Default Agent'} value={agent} onChange={value=>{setAgent(value);edit()}} api={api} hostId={hostId} locale={appearance.locale} hideAccess disabled={saving}/>
    </section>
    {agent.agent==='codex'&&(!agent.provider_id||agent.provider_id==='native-codex'||agent.provider_id.startsWith('account-'))&&<section className="project-settings-section"><label className="project-settings-toggle"><span>{zh?'Codex 账号自动切换':'Codex account fallback'}</span><input type="checkbox" role="switch" checked={fallback?.auto_switch||false} disabled={!fallback||saving} onChange={e=>{setFallback(v=>v?{...v,auto_switch:e.target.checked}:v);edit()}}/></label></section>}
    <section className="project-settings-section project-commander-section">
      <label className="project-settings-toggle"><span>Commander</span><input type="checkbox" role="switch" name="commander" aria-controls={id+'-commander'} checked={!!commander} disabled={saving||commander===undefined} onChange={e=>{setCommander(e.target.checked?{agent:commanderChoice.agent,model:commanderChoice.model}:null);edit()}}/></label>
      {commander&&<div id={id+'-commander'}><AgentPicker label={zh?'指挥 Agent':'Commander Agent'} chooseProvider={false} value={commanderChoice} onChange={value=>{setCommanderChoice(value);edit()}} api={api} hostId={hostId} locale={appearance.locale} hideAccess disabled={saving}/></div>}
      {commander===undefined&&!commanderError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{zh?'加载中…':'Loading…'}</span>}
      {commanderError&&<div className="project-settings-load-error" role="alert"><span>{zh?'无法读取 Commander':'Could not load Commander'}</span><button type="button" title={commanderError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{zh?'重试':'Retry'}</button></div>}
    </section>
    </Tabs.Panel><Tabs.Panel value="messages">
    <section className="project-settings-section" aria-label={zh?'消息通知':'Notifications'}>
      {destinations&&platforms.map(platform=>{
        const allowed=platform==='feishu'?allowedFeishuIds:allowedSlackIds;
        const accountItems=accounts[platform].filter(a=>!allowed||allowed.includes(a.id)).map(a=>({value:a.id,label:a.name}));
        const value=destinations[platform];
        return <div className="project-settings-glass project-message-fields" key={platform}>
          <div className="project-message-brand"><ConnectionIcon kind={platform}/><span>{platform==='feishu'?(zh?'飞书':'Feishu'):'Slack'}</span></div>
          <ChoicePicker label={zh?'连接':'Connection'} value={value.account} items={[{value:'',label:zh?'不连接':'Not connected'},...accountItems]} onChange={account=>{setDestinations({...destinations,[platform]:{account,target:''}});edit()}} disabled={saving}/>
          {value.account&&<><label className="project-chat-field" htmlFor={id+'-'+platform}>{platform==='feishu'?(zh?'群 ID':'Chat ID'):(zh?'频道 ID':'Channel ID')}</label><input id={id+'-'+platform} name={platform+'Target'} placeholder={platform==='feishu'?'oc_…':'C…'} value={value.target} required maxLength={128} disabled={saving} onChange={e=>{setDestinations({...destinations,[platform]:{...value,target:e.target.value}});edit()}} autoCapitalize="none" autoCorrect="off" spellCheck={false}/></>}
          {accountItems.length===0&&<span className="project-settings-loading">{zh?'此 Space 未启用连接':'No connection enabled in this Space'}</span>}
        </div>;
      })}
      {!destinations&&!messageError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{zh?'加载中…':'Loading…'}</span>}
      {messageError&&<div className="project-settings-load-error" role="alert"><span>{zh?'无法读取消息绑定':'Could not load message destinations'}</span><button type="button" title={messageError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{zh?'重试':'Retry'}</button></div>}
    </section>
    </Tabs.Panel></form>{radar&&<Tabs.Panel value="radar" className="project-radar-panel">{radar}</Tabs.Panel>}</Tabs.Root>
    {tab!=='radar'&&notice&&<p className="project-settings-notice" role="status">{notice}</p>}
    {tab!=='radar'&&error&&<p className="project-settings-error" role="alert">{error}</p>}
    {tab!=='radar'&&<footer className="project-settings-footer"><span role="status">{saved&&<><Check size={16}/>{zh?'已保存':'Saved'}</>}</span><button type="submit" form={id+'-form'} disabled={saving}>{saving&&<LoaderCircle size={16} className="spin"/>}{zh?'保存':'Save'}</button></footer>}
  </div>;
}
