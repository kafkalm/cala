import {projectAgentChoice,type ProjectSummary} from './project';
import type {WorkspaceApi} from '../../api/workspace';
import {useSettingSave} from './useSettingSave';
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
import {FeishuProjectChannels,type FeishuChatBinding} from './FeishuProjectChannels';
import type {Appearance} from '../../useAppearance';
import {SubmitButton} from '../../ui/SubmitButton';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {AgentPicker,useInstalledAgents,type AgentSelection} from '../topics/AgentPicker';

export type SettingsProject=ProjectSummary & {cardContext?:import('./ExtensionPreview').PreviewContext};
type Platform='feishu'|'slack';
type Binding={project_id:string;account:string;kind:string;target:string;name?:string|null;platform?:Platform};
type Destination={account:string;target:string};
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
  const cards=useSettingSave(), emoji=useSettingSave(), worker=useSettingSave(), lead=useSettingSave(), accountSave=useSettingSave();
  const [extensionError,setExtensionError]=useState('');
  const [loadRevision,reload]=useState(0);
  useEffect(()=>{
    let current=true;
    setExtensions(undefined);setExtensionError('');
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
  const [agent,setAgent]=useState<AgentSelection>(()=>projectAgentChoice(project));
  const [accountError,setAccountError]=useState('');
  const [fallback,setFallback]=useState<{account:string|null;auto_switch:boolean}>();
  useEffect(()=>{let active=true;setFallback(undefined);api<{account:string|null;auto_switch:boolean}>('projectAccount',{hostId,id:project.id}).then(v=>{if(active)setFallback(v)}).catch(e=>{if(active)setAccountError(workspaceError(e))});return()=>{active=false}},[api,hostId,project.id]);
  const [commander,setCommander]=useState<Commander|null>();
  const [commanderChoice,setCommanderChoice]=useState(()=>choice('agy'));
  const [commanderError,setCommanderError]=useState('');
  const [slackDestination,setSlackDestination]=useState<Destination>();
  const savedSlackDestination=useRef<Destination|undefined>(undefined);
  const [feishuBindings,setFeishuBindings]=useState<FeishuChatBinding[]>();
  const [accounts,setAccounts]=useState<Record<Platform,Account[]>>({feishu:[],slack:[]});
  const [messageError,setMessageError]=useState(''),[retry,setRetry]=useState(0),[channelsRevision,setChannelsRevision]=useState(0);
  const [icon,setIcon]=useState<string>();
  const [saving,setSaving]=useState(false),[error,setError]=useState('');

  useEffect(()=>{
    setAgent(projectAgentChoice(project));
  },[project.id,hostId]);
  useEffect(()=>{
    let current=true;
    setCommander(undefined);setCommanderError('');setError('');
    readCommander(api,hostId,project.id).then(value=>{if(current){setCommander(value);setCommanderChoice(value?{...value,model:value.model??undefined}:choice('agy'))}}).catch(e=>{if(current)setCommanderError(workspaceError(e))});
    return()=>{current=false};
  },[api,project.id,hostId,retry]);
  useEffect(()=>{
    let current=true;
    if(!channelsRevision){setSlackDestination(undefined);setFeishuBindings(undefined);}
    setMessageError('');
    const catalog=hostId?accountApi<{feishu:Account[];slack:Account[]}>('connectionCatalog'):connections();
    const bindings=hostId?accountApi<Binding[]>('remoteChannels',{executor:hostId,project:project.id}):Promise.all([
      accountApi<{bindings:Binding[]}>('feishuBindings'),accountApi<{bindings:Binding[]}>('slackBindings'),accountApi<(Binding&{owner:string})[]>('externalChannels',{project:project.id})
    ]).then(([feishu,slack,external])=>[...external.map(b=>({...b,account:b.owner+'/'+b.account})),...feishu.bindings.map(b=>({...b,platform:'feishu' as const})),...slack.bindings.map(b=>({...b,platform:'slack' as const}))]);
    Promise.all([catalog,bindings]).then(([list,rows])=>{if(current){
      const slackBinding=rows.find(b=>b.platform==='slack'&&b.project_id===project.id&&b.kind==='chat');
      const loadedSlack={account:slackBinding?.account||'',target:slackBinding?.target||''};
      const loadedFeishu=rows.filter(b=>b.platform==='feishu'&&b.project_id===project.id&&b.kind==='chat'&&b.target);
      setSlackDestination(prev=>prev&&channelsRevision?prev:loadedSlack);savedSlackDestination.current=loadedSlack;setFeishuBindings(loadedFeishu);setAccounts(list);
    }}).catch(e=>{if(current)setMessageError(workspaceError(e))});
    return()=>{current=false};
  },[project.id,hostId,retry,channelsRevision]);
  const target={hostId,id:project.id};
  async function execution(method:string,fields:Record<string,unknown>){
    await api(method,{...target,...fields});
    await onSaved?.();
  }
  function changeAgent(value:AgentSelection){
    setAgent(value);
    worker.save(()=>execution('projectSettings',{default_agent:value.agent,default_provider_id:value.provider_id??null,default_model:value.model??null,default_reasoning_effort:value.reasoning_effort??null,default_service_tier:value.service_tier??null}));
  }
  function changeCommander(value:AgentSelection|null){
    if(value)setCommanderChoice(value);
    const config=value?{agent:value.agent,model:value.model||null,reasoning_effort:value.reasoning_effort,service_tier:value.service_tier}:null;
    setCommander(config);
    void saveProjectExecution(hostId,project.id,()=>lead.save(()=>execution('setOrchestrator',{config})));
  }
  function changeCards(rows:ExtensionSetting[],follow=false){
    setInherit(follow);
    setExtensions(rows);
    cards.save(async()=>{
      if(follow)await api('resetCardExtensions',target);
      else {
        const entries=settingsEntries(legacyProgress.current?[...rows,legacyProgress.current]:rows);
        await api('saveCardExtensions',{...target,entries});
      }
      await onSaved?.();
    });
  }
  const changed=slackDestination&&(slackDestination.account!==savedSlackDestination.current?.account||slackDestination.target!==savedSlackDestination.current?.target);
  async function save(e:React.FormEvent){
    e.preventDefault();
    if(!slackDestination||!changed||saving)return;
    if(slackDestination.account&&!slackDestination.target.trim()){setError(uiText('enterTheChatOrChannelID'));return}
    setSaving(true);setError('');
    try{
      const value=slackDestination,previous=savedSlackDestination.current;
      await accountApi('channelDestination',{host:hostId,project:project.id,space:spaceId,platform:'slack',account:value.account||previous?.account||'',target:value.account?value.target.trim():''});
      savedSlackDestination.current=value;
      await onSaved?.();
    }catch(e){setError(workspaceError(e))}finally{setSaving(false)}
  }
  function installedExtension(entry:ExtensionSetting){
    setExtensions(rows=>rows&&[...rows,entry]);
    setDefaults(rows=>rows&&[...rows,entry]);
  }
  if(editingDefaults)return <ExtensionDefaults {...{api,hostId,project}} parent={project.name}
    back={()=>setEditingDefaults(false)} onInstalled={installedExtension} onSaved={async rows=>{
      setDefaults(rows);
      if(inherit)setExtensions(rows);
      await onSaved?.();
    }}/>;
  return <><button className="settings-breadcrumb" onClick={back}>{uiText('projects')}<ChevronRight size={13}/><span>{project.name}</span></button>
  <div className="project-settings-page" aria-labelledby={id+'-title'}>
    <header className="project-settings-heading">
      <EmojiPicker value={icon ?? (project.icon || (project.id===inspirationId?'💡':'📁'))}
        label={appearance.t('chooseIcon',{name:project.name})} locale={appearance.locale} t={appearance.t}
        onChange={value=>{setIcon(value);emoji.save(async()=>{await api('projectSettings',{...target,icon:value});await onSaved?.()})}}/>
      <h1 id={id+'-title'}>{project.name}</h1>{emoji.feedback}</header>
    <Tabs.Root className="project-settings-tab-content" value={tab} onValueChange={value=>setTab(String(value))}>
      <Tabs.List className="project-settings-tabs" aria-label={uiText('projectSettings')}>
        <Tabs.Tab value="general">{uiText('general')}</Tabs.Tab>
        {radar&&<Tabs.Tab value="radar">{uiText('radarLabel')}</Tabs.Tab>}
        <Tabs.Tab value="agent">{uiText('execution')}</Tabs.Tab>
        <Tabs.Tab value="messages">{uiText('channels')}</Tabs.Tab>
        <Tabs.Indicator className="project-tab-indicator"/>
      </Tabs.List>
    <Tabs.Panel value="general">
    <section className="project-settings-section" aria-labelledby={id+'-repository'}>
      <h2 id={id+'-repository'}>{uiText('repository')}</h2>
      <div className="project-settings-glass"><div className="project-repository-row"><Laptop size={21}/><span>{deviceName||(hostId?uiText('remoteDevice'):uiText('thisMac'))}</span><code title={project.workdir||''}>{project.workdir||uiText('noRepositoryLinked')}</code></div>
</div>
    </section>
    {extensions?<ExtensionEditor {...{api,hostId,project}} saving={cards.busy} rows={inherit&&defaults?defaults:extensions}
      inherited={inherit} installed={installedExtension} openDefaults={defaults?()=>setEditingDefaults(true):undefined}
      mode={defaults?<ExtensionMode inherit={inherit} disabled={cards.busy} change={next=>changeCards(next?defaults:extensions,next)}/>:null}
      change={changeCards}/>:
      extensionError?<div className="project-settings-load-error" role="alert">{extensionError}<button type="button" onClick={()=>reload(v=>v+1)}>{uiText('retry')}</button></div>:
      <LoaderCircle size={16} className="spin"/>}
    {cards.feedback}
    </Tabs.Panel><Tabs.Panel value="agent">

    <section className="project-settings-section">
      <AgentPicker installed={installed} label={uiText('defaultAgent')} value={agent} onChange={changeAgent} api={api} hostId={hostId}/>
      {worker.feedback}
    </section>
    {agent.agent==='codex'&&(!agent.provider_id||agent.provider_id==='native-codex'||agent.provider_id.startsWith('account-'))&&<section className="project-settings-section"><label className="project-settings-toggle"><span>{uiText('codexAccountFallback')}</span><Switch.Root className="topic-switch" checked={fallback?.auto_switch||false} disabled={!fallback} onCheckedChange={auto_switch=>{if(fallback){const next={...fallback,auto_switch};setFallback(next);accountSave.save(()=>execution('setProjectAccount',next))}}}><Switch.Thumb/></Switch.Root></label>{accountSave.feedback}{accountError&&<p role="alert">{accountError}</p>}</section>}
    <section className="project-settings-section project-commander-section">
      <label className="project-settings-toggle"><span>{appearance.t('commanderRole')}</span><Switch.Root className="topic-switch" name="commander" aria-controls={id+'-commander'} checked={!!commander} disabled={commander===undefined} onCheckedChange={checked=>{const next=checked&&installed.ids?.length&&!installed.ids.includes(commanderChoice.agent)?choice(installed.ids[0]):commanderChoice;changeCommander(checked?next:null)}}><Switch.Thumb/></Switch.Root></label>
      {commander&&<div id={id+'-commander'}><AgentPicker installed={installed} label={appearance.t('commanderAgent')} chooseProvider={false} value={commanderChoice} onChange={changeCommander} api={api} hostId={hostId}/></div>}
      {lead.feedback}
      {commander===undefined&&!commanderError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{uiText('loading')}</span>}
      {commanderError&&<div className="project-settings-load-error" role="alert"><span>{appearance.t('commanderLoadError')}</span><button type="button" title={commanderError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{uiText('retry')}</button></div>}
    </section>
    </Tabs.Panel><Tabs.Panel value="messages">
    <form onSubmit={save}>
    <section className="project-settings-section" aria-label={uiText('notifications')}>
      {feishuBindings&&<FeishuProjectChannels
        projectId={project.id}
        spaceId={spaceId}
        hostId={hostId}
        accounts={accounts.feishu.filter(a=>!allowedFeishuIds||allowedFeishuIds.includes(a.id))}
        bindings={feishuBindings}
        disabled={saving}
        onRefresh={()=>setChannelsRevision(x=>x+1)}
      />}
      {slackDestination&&(()=>{
        const accountItems=accounts.slack.filter(a=>!allowedSlackIds||allowedSlackIds.includes(a.id)).map(accountChoice);
        return <div className="project-settings-glass project-message-fields">
          <div className="project-message-brand"><ConnectionIcon kind="slack"/><span>Slack</span></div>
          <ChoicePicker label={uiText('connection')} value={slackDestination.account} items={[{value:'',label:uiText('notConnected')},...accountItems]} onChange={account=>{setSlackDestination({account,target:''});setError('')}} disabled={saving}/>
          {slackDestination.account&&<><label className="project-chat-field" htmlFor={id+'-slack'}>{uiText('channelID')}</label><input id={id+'-slack'} name="slackTarget" placeholder="C…" value={slackDestination.target} required maxLength={128} disabled={saving} onChange={e=>{setSlackDestination({...slackDestination,target:e.target.value});setError('')}} autoCapitalize="none" autoCorrect="off" spellCheck={false}/></>}
          {accountItems.length===0&&<span className="project-settings-loading">{uiText('noConnectionEnabledInThisSpace')}</span>}
        </div>;
      })()}
      {(!slackDestination||!feishuBindings)&&!messageError&&<span className="project-settings-loading" role="status"><LoaderCircle size={15} className="spin"/>{uiText('loading')}</span>}
      {messageError&&<div className="project-settings-load-error" role="alert"><span>{uiText('couldNotLoadMessageDestinations')}</span><button type="button" title={messageError} onClick={()=>setRetry(x=>x+1)}><RefreshCw size={15}/>{uiText('retry')}</button></div>}
    </section>
    {error&&<p className="project-settings-error" role="alert">{error}</p>}
    {changed&&<footer className="project-settings-footer">
      <SubmitButton busy={saving} saved={false}>{uiText('save')}</SubmitButton>
    </footer>}
    </form></Tabs.Panel>{radar&&<Tabs.Panel value="radar" className="project-radar-panel">{radar}</Tabs.Panel>}</Tabs.Root>
  </div></>;
}
