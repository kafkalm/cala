import type {WorkspaceApi} from '../../api/workspace';
import {ExtensionDefaults,ExtensionEditor,ExtensionMode,settingsEntries} from './ExtensionDefaults';
import type {ExtensionSetting} from '../topics/cardExtensionModel';
import {uiText} from '../../i18n';
import {EmojiPicker} from './EmojiPicker';
import {readCommander,saveProjectExecution,type Commander} from '../../api/projectExecution';
import {workspaceError} from '../../api/workspace';
import React,{useEffect,useId,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {Switch} from '@base-ui/react/switch';
import {Laptop,LoaderCircle,ChevronRight,RefreshCw} from 'lucide-react';
import {accountApi,connections,type Account} from '../../api/accounts';
import {accountChoice,ConnectionIcon} from '../settings/ConnectionIcon';
import type {Appearance} from '../../useAppearance';
import {SubmitButton} from '../../ui/SubmitButton';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentPicker,useInstalledAgents,type AgentSelection} from '../topics/AgentPicker';

export type SettingsProject={cardContext?:import('./ExtensionPreview').PreviewContext;id:string;name:string;icon?:string|null;workdir?:string|null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Platform='feishu'|'slack';
type Binding={project_id:string;account:string;kind:string;target:string;platform?:Platform};
type Destination={account:string;target:string};
const platforms:Platform[]=['feishu','slack'];
const choice=(agent='codex',model?:string|null,provider?:string|null):AgentSelection=>({agent,provider_id:provider||undefined,model:model||undefined});

export function ProjectSettings({back,project,inspirationId,api,appearance,hostId='',deviceName,onSaved,allowedFeishuIds,allowedSlackIds,spaceId='',radar,initialTab='general'}:{
  back:()=>void;project:SettingsProject;inspirationId:string;api:WorkspaceApi;appearance:Appearance;hostId?:string;deviceName?:string;
  onSaved?:()=>void|Promise<void>;allowedFeishuIds?:string[]|null;allowedSlackIds?:string[]|null;spaceId?:string;radar?:React.ReactNode;initialTab?:string;
}){
  const id=useId();
  const [editingDefaults,setEditingDefaults]=useState(false);
  const [defaults,setDefaults]=useState<ExtensionSetting[]>();
  const [inherit,setInherit]=useState(false);
  const [extensions,setExtensions]=useState<ExtensionSetting[]>();
  // Older execution hosts require the complete catalog on save.
  const legacyProgress=useRef<ExtensionSetting | undefined>(undefined);
  const [extensionsDirty,setExtensionsDirty]=useState(false);
  const [extensionError,setExtensionError]=useState('');
  const [loadRevision,reload]=useState(0);
  useEffect(()=>{
    let current=true;
    setExtensions(undefined);setExtensionsDirty(false);setExtensionError('');
    api<ExtensionSetting[]|{defaults:ExtensionSetting[];custom:ExtensionSetting[]|null}>('cardExtensionSettings',{id:project.id,hostId}).then(data=>{
      if(!current)return;
      if(!Array.isArray(data)){
        setDefaults(data.defaults);
        setInherit(data.custom===null);
        setExtensions(data.custom??data.defaults);
        return;
      }
      const rows=data;
      legacyProgress.current=rows.find(row=>row.id==='progress');
      setExtensions(rows.filter(row=>row.id!=='progress'));
    }).catch(e=>{if(current)setExtensionError(workspaceError(e))});
    return ()=>{current=false};
  },[project.id,hostId,loadRevision]);
  const installed=useInstalledAgents(api,hostId);
  const [tab,setTab]=useState(initialTab);
  useEffect(()=>setTab(initialTab),[initialTab]);
  const [agent,setAgent]=useState(()=>choice(project.default_agent,project.default_model,project.default_provider_id));
  const [fallback,setFallback]=useState<{account:string|null;auto_switch:boolean}>();
  useEffect(()=>{let active=true;setFallback(undefined);api<{account:string|null;auto_switch:boolean}>('projectAccount',{hostId,id:project.id}).then(v=>{if(active)setFallback(v)}).catch(e=>{if(active)setError(workspaceError(e))});return()=>{active=false}},[api,hostId,project.id]);
  const [commander,setCommander]=useState<Commander|null>();
  const [commanderChoice,setCommanderChoice]=useState(()=>choice('agy'));
  const [commanderError,setCommanderError]=useState('');
  const [destinations,setDestinations]=useState<Record<Platform,Destination>>();
  const savedDestinations=useRef<Record<Platform,Destination>|undefined>(undefined);
  const [accounts,setAccounts]=useState<Record<Platform,Account[]>>({feishu:[],slack:[]});
  const [messageError,setMessageError]=useState(''),[retry,setRetry]=useState(0);
  const [icon,setIcon]=useState<string>();
  const [saving,setSaving]=useState(false),[error,setError]=useState(''),[saved,setSaved]=useState(false);
  const savedCommander=useRef<Commander|null>(null);
  useEffect(()=>{
    setAgent(choice(project.default_agent,project.default_model,project.default_provider_id));
  },[project.id,hostId]);
  useEffect(()=>{
    let current=true;
    setCommander(undefined);setDestinations(undefined);setCommanderError('');setMessageError('');setError('');setSaved(false);
    readCommander(api,hostId,project.id).then(value=>{if(current){setCommander(value);savedCommander.current=value;setCommanderChoice(choice(value?.agent||'agy',value?.model))}}).catch(e=>{if(current)setCommanderError(workspaceError(e))});
    const catalog=hostId?Promise.all([accountApi<Account[]>('accounts'),accountApi<Account[]>('slackAccounts')]).then(([feishu,slack])=>({feishu,slack})):connections();
    const bindings=hostId?accountApi<Binding[]>('remoteChannels',{executor:hostId,project:project.id}):Promise.all([
      accountApi<{bindings:Binding[]}>('feishuBindings'),accountApi<{bindings:Binding[]}>('slackBindings'),accountApi<(Binding&{owner:string})[]>('externalChannels',{project:project.id})
    ]).then(([feishu,slack,external])=>[...external.map(b=>({...b,account:b.owner+'/'+b.account})),...feishu.bindings.map(b=>({...b,platform:'feishu' as const})),...slack.bindings.map(b=>({...b,platform:'slack' as const}))]);
    Promise.all([catalog,bindings]).then(([list,rows])=>{if(current){
      const destination=(platform:Platform)=>{const binding=rows.find(b=>b.platform===platform&&b.project_id===project.id&&b.kind==='chat');return {account:binding?.account||'',target:binding?.target||''}};
      const loaded={feishu:destination('feishu'),slack:destination('slack')};setDestinations(loaded);savedDestinations.current=loaded;setAccounts(list);
    }}).catch(e=>{if(current)setMessageError(workspaceError(e))});
    return()=>{current=false};
  },[project.id,hostId,retry]);
  const edit=()=>{setSaved(false);setError('')};
  async function save(e:React.FormEvent){
    e.preventDefault();if(saving)return;if(destinations&&platforms.some(p=>destinations[p].account&&!destinations[p].target.trim())){setTab('messages');setError(uiText('enterTheChatOrChannelID'));return}setSaving(true);setError('');setSaved(false);
    try{
      await saveProjectExecution(hostId,project.id,async()=>{
        await api('projectSettings',{id:project.id,hostId,icon,default_agent:agent.agent,default_provider_id:agent.provider_id,default_model:agent.model||null});
        if(fallback)await api('setProjectAccount',{hostId,id:project.id,...fallback});
        if(commander!==undefined){
          const config=commander?{agent:commanderChoice.agent,model:commanderChoice.model||null}:null;
          if(JSON.stringify(config)!==JSON.stringify(savedCommander.current)){await api('setOrchestrator',{id:project.id,hostId,config});savedCommander.current=config}
        }
      });
      if(destinations){
        for(const platform of platforms){
          const value=destinations[platform],previous=savedDestinations.current?.[platform];
          if(value.account===previous?.account&&value.target===previous?.target)continue;
          await accountApi('channelDestination',{host:hostId,project:project.id,space:spaceId,platform,account:value.account||previous?.account||'',target:value.account?value.target.trim():''});
          if(savedDestinations.current)savedDestinations.current={...savedDestinations.current,[platform]:value};
        }
      }
      if(extensionsDirty&&extensions){
        const rows=legacyProgress.current?[...extensions,legacyProgress.current]:extensions;
        if(inherit){
          await api('resetCardExtensions',{id:project.id,hostId});
          setExtensions(defaults);
        }else await api('saveCardExtensions',{id:project.id,hostId,entries:settingsEntries(rows)});
        setExtensionsDirty(false);
      }
      await onSaved?.();setSaved(true);
    }catch(e){setError(workspaceError(e))}finally{setSaving(false)}
  }
  function installedExtension(entry:ExtensionSetting){
    setExtensions(rows=>rows&&[...rows,entry]);
    setDefaults(rows=>rows&&[...rows,entry]);
  }
  if(editingDefaults)return <ExtensionDefaults {...{api,hostId,project}} parent={project.name}
    back={()=>setEditingDefaults(false)} onInstalled={installedExtension} onSaved={async rows=>{
      setDefaults(rows);
      if(inherit&&!extensionsDirty)setExtensions(rows);
      await onSaved?.();
    }}/>;
  return <><button className="settings-breadcrumb" onClick={back}>{uiText('projects')}<ChevronRight size={13}/><span>{project.name}</span></button>
  <div className="project-settings-page" aria-labelledby={id+'-title'}>
    <header className="project-settings-heading">
      <EmojiPicker value={icon ?? (project.icon || (project.id===inspirationId?'💡':'📁'))}
        label={appearance.t('chooseIcon',{name:project.name})} locale={appearance.locale} t={appearance.t}
        onChange={value=>{setIcon(value);setSaved(false)}}/>
      <h1 id={id+'-title'}>{project.name}</h1></header>
    <Tabs.Root className="project-settings-tab-content" value={tab} onValueChange={value=>setTab(String(value))}>
      <Tabs.List className="project-settings-tabs" aria-label={uiText('projectSettings')}>
        <Tabs.Tab value="general">{uiText('general')}</Tabs.Tab>
        {radar&&<Tabs.Tab value="radar">{uiText('radarLabel')}</Tabs.Tab>}
        <Tabs.Tab value="agent">{uiText('execution')}</Tabs.Tab>
        <Tabs.Tab value="messages">{uiText('channels')}</Tabs.Tab>
        <Tabs.Indicator className="project-tab-indicator"/>
      </Tabs.List>
    <form id={id+'-form'} onSubmit={save} hidden={tab==='radar'}>
    <Tabs.Panel value="general">
    <section className="project-settings-section" aria-labelledby={id+'-repository'}>
      <h2 id={id+'-repository'}>{uiText('repository')}</h2>
      <div className="project-settings-glass"><div className="project-repository-row"><Laptop size={21}/><span>{deviceName||(hostId?uiText('remoteDevice'):uiText('thisMac'))}</span><code title={project.workdir||''}>{project.workdir||uiText('noRepositoryLinked')}</code></div>
</div>
    </section>
    {extensions?<ExtensionEditor {...{api,hostId,project,saving}} rows={inherit&&defaults?defaults:extensions}
      inherited={inherit} installed={installedExtension} openDefaults={defaults?()=>setEditingDefaults(true):undefined}
      mode={defaults?<ExtensionMode inherit={inherit} disabled={saving} change={next=>{
        setInherit(next);setExtensionsDirty(true);edit();
      }}/>:null}
      change={rows=>{setExtensions(rows);setExtensionsDirty(true);edit()}}/>:
      extensionError?<div className="project-settings-load-error" role="alert">{extensionError}<button type="button" onClick={()=>reload(v=>v+1)}>{uiText('retry')}</button></div>:
      <LoaderCircle size={16} className="spin"/>}
    </Tabs.Panel><Tabs.Panel value="agent">

    <section className="project-settings-section">
      <AgentPicker installed={installed} label={uiText('defaultAgent')} value={agent} onChange={value=>{setAgent(value);edit()}} api={api} hostId={hostId} disabled={saving}/>
    </section>
    {agent.agent==='codex'&&(!agent.provider_id||agent.provider_id==='native-codex'||agent.provider_id.startsWith('account-'))&&<section className="project-settings-section"><label className="project-settings-toggle"><span>{uiText('codexAccountFallback')}</span><Switch.Root className="topic-switch" checked={fallback?.auto_switch||false} disabled={!fallback||saving} onCheckedChange={auto_switch=>{setFallback(v=>v?{...v,auto_switch}:v);edit()}}><Switch.Thumb/></Switch.Root></label></section>}
    <section className="project-settings-section project-commander-section">
      <label className="project-settings-toggle"><span>{appearance.t('commanderRole')}</span><Switch.Root className="topic-switch" name="commander" aria-controls={id+'-commander'} checked={!!commander} disabled={saving||commander===undefined} onCheckedChange={checked=>{const next=checked&&installed.ids?.length&&!installed.ids.includes(commanderChoice.agent)?choice(installed.ids[0]):commanderChoice;setCommanderChoice(next);setCommander(checked?next:null);edit()}}><Switch.Thumb/></Switch.Root></label>
      {commander&&<div id={id+'-commander'}><AgentPicker installed={installed} label={appearance.t('commanderAgent')} chooseProvider={false} value={commanderChoice} onChange={value=>{setCommanderChoice(value);edit()}} api={api} hostId={hostId} disabled={saving}/></div>}
      {commander===undefined&&!commanderError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{uiText('loading')}</span>}
      {commanderError&&<div className="project-settings-load-error" role="alert"><span>{appearance.t('commanderLoadError')}</span><button type="button" title={commanderError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{uiText('retry')}</button></div>}
    </section>
    </Tabs.Panel><Tabs.Panel value="messages">
    <section className="project-settings-section" aria-label={uiText('notifications')}>
      {destinations&&platforms.map(platform=>{
        const allowed=platform==='feishu'?allowedFeishuIds:allowedSlackIds;
        const accountItems=accounts[platform].filter(a=>!allowed||allowed.includes(a.id)).map(accountChoice);
        const value=destinations[platform];
        return <div className="project-settings-glass project-message-fields" key={platform}>
          <div className="project-message-brand"><ConnectionIcon kind={platform}/><span>{platform==='feishu'?uiText('feishuAndLark'):'Slack'}</span></div>
          <ChoicePicker label={uiText('connection')} value={value.account} items={[{value:'',label:uiText('notConnected')},...accountItems]} onChange={account=>{setDestinations({...destinations,[platform]:{account,target:''}});edit()}} disabled={saving}/>
          {value.account&&<><label className="project-chat-field" htmlFor={id+'-'+platform}>{platform==='feishu'?uiText('chatID'):uiText('channelID')}</label><input id={id+'-'+platform} name={platform+'Target'} placeholder={platform==='feishu'?'oc_…':'C…'} value={value.target} required maxLength={128} disabled={saving} onChange={e=>{setDestinations({...destinations,[platform]:{...value,target:e.target.value}});edit()}} autoCapitalize="none" autoCorrect="off" spellCheck={false}/></>}
          {accountItems.length===0&&<span className="project-settings-loading">{uiText('noConnectionEnabledInThisSpace')}</span>}
        </div>;
      })}
      {!destinations&&!messageError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{uiText('loading')}</span>}
      {messageError&&<div className="project-settings-load-error" role="alert"><span>{uiText('couldNotLoadMessageDestinations')}</span><button type="button" title={messageError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{uiText('retry')}</button></div>}
    </section>
    </Tabs.Panel></form>{radar&&<Tabs.Panel value="radar" className="project-radar-panel">{radar}</Tabs.Panel>}</Tabs.Root>
    {tab!=='radar'&&error&&<p className="project-settings-error" role="alert">{error}</p>}
    {tab!=='radar'&&<footer className="project-settings-footer">
      <SubmitButton form={id+'-form'} busy={saving} saved={saved}>{uiText('save')}</SubmitButton>
    </footer>}
  </div></>;
}
