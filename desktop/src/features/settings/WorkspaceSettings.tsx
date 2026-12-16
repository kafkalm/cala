import {uiText} from '../../i18n';
import {mobileClient} from '../../api/mobileHost';
import {chatFontSizes} from '../../useTheme';
import {presets,terminalColors,type TerminalTheme} from '../session/terminalThemes';
import {DeviceInvite} from './DeviceInvite';
import {AgentModelsSettings} from './AgentModelsSettings';
import {VoiceSettings} from './VoiceSettings';
import {Switch} from '@base-ui/react/switch';
import {ThemeSwitch} from '../../ui/ThemeSwitch';
import {RadarPage,type OpenRadarTopic} from '../projects/RadarPage';
import {useSendMode} from '../session/SessionMessaging';
import React,{useEffect,useRef,useState} from 'react';
import {ArrowLeft,Link2,Monitor,Layers,FolderOpen,ChevronRight,Search,Mic,Puzzle,SlidersHorizontal,KeyRound} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {SpaceSettings} from './SpaceSettings';
import type {Space} from '../../api/workspace';
import {ConnectionsPage} from './ConnectionsPage';
import {DevicesPage} from './DevicesPage';
import {languageOptions} from '../../ui/LanguageMap';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {ExtensionDefaults} from '../projects/ExtensionDefaults';
import {ProjectSettings} from '../projects/ProjectSettings';

type DockIconMode = 'light' | 'dark';
declare global {
  interface Window {
    calaDockIcon?: (mode?: DockIconMode) => Promise<DockIconMode>;
  }
}

function DockIconSetting() {
  const [mode, setMode] = useState<DockIconMode>();
  const [failed, setFailed] = useState(false);
  const dockIcon = window.calaDockIcon;
  useEffect(() => {
    dockIcon?.().then(setMode, () => setFailed(true));
  }, [dockIcon]);
  if (!dockIcon) return null;

  async function select(value: DockIconMode) {
    try {
      setMode(await dockIcon!(value));
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }
  return <>
    <ChoicePicker label={uiText('dockIcon')} value={mode} onChange={select}
      items={(['light', 'dark'] as const).map(value => ({
        value,
        label: value==='light' ? uiText('light') : uiText('dark'),
        icon: <img src={value==='light'?'../../../desktop/assets/cala-light.png':'../../../desktop/assets/cala.png'} alt="" width="28" height="28"/>
      }))}/>
    {failed && <span role="alert">{uiText('couldNotUpdateTheDockIconTry')}</span>}
  </>;
}

export function WorkspaceSettings({compact,view,setView,appearance,api,space,applySpace,projects,openProject,openRemoteProject,project,hostId,refresh,delegateConnection,openTopic,back,voiceBack}:{compact?:boolean;voiceBack?:()=>void;view:string;setView:(view:string)=>void;appearance:Appearance;api:WorkspaceApi;space:Space;applySpace:(value:Space)=>void;projects:{id:string;name:string;workdir?:string|null;deviceName?:string}[];openProject:(id:string)=>void;openRemoteProject:(host:string,project:import('./RemoteConnect').RemoteProject)=>Promise<void>;project?:{id:string;name:string;workdir?:string|null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};hostId:string;refresh:()=>Promise<void>;delegateConnection:(service:string)=>Promise<void>;openTopic:OpenRadarTopic;back:()=>void}){
  const [inviting,setInviting]=useState(false);
  const [sendMode,setSendMode]=useSendMode();
  const [query,setQuery]=useState('');
  const content=useRef<HTMLDivElement>(null);
  const current=view==='PROJECT_AGENT'?'PROJECT_SETTINGS':view==='CONNECTORS'?'CONNECTIONS':view;
  useEffect(()=>{content.current?.focus()},[current]);
  const [advanced,setAdvanced]=useState(false);
  const settingsLinks=<>
        {compact&&<button className="settings-project-item" aria-haspopup="dialog" onClick={()=>setInviting(true)}><Monitor size={18}/><span>{uiText('inviteNewDevice')}</span><ChevronRight size={16}/></button>}
        {compact&&<button className="settings-project-item" onClick={()=>setView('CONNECTIONS')}><Link2 size={18}/><span>{uiText('connections')}</span><ChevronRight size={16}/></button>}
        {compact&&<button className="settings-project-item" onClick={()=>setView('PROJECTS_SETTINGS')}><FolderOpen size={18}/><span>{uiText(mobileClient?'projects':'projectSettings')}</span><ChevronRight size={16}/></button>}
        {inviting&&<DeviceInvite api={api} close={()=>setInviting(false)}/>}
        <button className="settings-project-item" onClick={()=>setView('VOICE_SETTINGS')}><Mic size={18}/><span>{uiText('voiceInput')}</span><ChevronRight size={16}/></button>
        {!mobileClient&&<button className="settings-project-item" onClick={()=>setView('CARD_EXTENSIONS')}><Puzzle size={18}/><span>{uiText('cardExtensions')}</span><ChevronRight size={16}/></button>}
  </>;
  const returnToGeneral=compact&&['CONNECTIONS','PROJECTS_SETTINGS','VOICE_SETTINGS'].includes(current);
  const links=[{id:'GENERAL_SETTINGS',name:uiText('general'),Icon:SlidersHorizontal},{id:'CONNECTIONS',name:uiText('connections'),Icon:Link2},{id:'DEVICES',name:uiText('devices'),Icon:Monitor},{id:'PROVIDERS',name:uiText('agentsLabel'),Icon:KeyRound},{id:'SPACE_SETTINGS',name:uiText('spaceLabel'),Icon:Layers},{id:'PROJECTS_SETTINGS',name:uiText('projects'),Icon:FolderOpen}];
  return <section className="workspace-settings" data-compact={compact}><nav className="settings-navigation" aria-label={uiText('settingsNavigation')}><button className="settings-back" onClick={current==='VOICE_SETTINGS'&&voiceBack?voiceBack:returnToGeneral?()=>setView('GENERAL_SETTINGS'):back}><ArrowLeft size={16}/>{compact?uiText('back'):uiText('backToBoard')}</button><h2>{uiText('settings')}</h2>{!compact&&links.map(({id,name,Icon})=><React.Fragment key={id}>{id==='CONNECTIONS'&&<span className="settings-nav-group">{uiText('resources')}</span>}{id==='SPACE_SETTINGS'&&<span className="settings-nav-group">{uiText('workspace')}</span>}<button key={id} aria-current={(current===id||(id==='GENERAL_SETTINGS'&&(current==='VOICE_SETTINGS'||current==='CARD_EXTENSIONS'))||(id==='PROJECTS_SETTINGS'&&(current==='PROJECT_SETTINGS'||current==='PROJECT_RADAR')))?'page':undefined} onClick={()=>setView(id)}><Icon size={17}/>{name}</button></React.Fragment>)}</nav><div ref={content} tabIndex={-1} className="settings-content"><div className="settings-content-inner">
    {current==='CARD_EXTENSIONS'?<ExtensionDefaults api={api} compact={compact} project={project||{id:space.inspiration_id,name:appearance.t('inspiration')}} parent={uiText('general')} back={()=>setView('GENERAL_SETTINGS')} onSaved={refresh}/>:current==='PROVIDERS'?<AgentModelsSettings api={api}/>:current==='VOICE_SETTINGS'?<VoiceSettings back={voiceBack||(()=>setView('GENERAL_SETTINGS'))}/>:current==='PROJECTS_SETTINGS'?<>
      <header className="settings-page-heading"><h1>{uiText('projects')}</h1></header>
      <label className="settings-project-search"><Search size={16}/><input aria-label={uiText('searchProjects')} placeholder={uiText('searchProjectsPlaceholder')} value={query} onChange={e=>setQuery(e.target.value)}/></label>
      <div className="settings-project-list">{projects.filter(p=>p.name.toLowerCase().includes(query.toLowerCase())).map(p=>mobileClient?
        <div key={p.id} className="settings-project-item project-summary">
          <FolderOpen size={20}/><span><strong>{p.name}</strong>
            <small>{p.deviceName&&p.deviceName+' · '}{p.workdir||uiText('noRepositoryLinked')}</small>
          </span>
        </div>:
        <button key={p.id} className="settings-project-item" onClick={()=>openProject(p.id)}><FolderOpen size={20}/><span><strong>{p.name}</strong>{p.workdir&&<small>{p.workdir}</small>}</span><ChevronRight size={16}/></button>)}</div>
      {!projects.some(p=>p.name.toLowerCase().includes(query.toLowerCase()))&&<p className="settings-empty">{uiText('noMatchingProjects')}</p>}
    </>:current==='GENERAL_SETTINGS'?<>
      <header className="settings-page-heading"><h1>{uiText('general')}</h1></header>
      <div className="settings-form settings-preferences">
        {!mobileClient&&settingsLinks}
        <section className="settings-theme" aria-label={uiText('theme')}>
          <div className="settings-theme-preview"><div><h2>{uiText('theme')}</h2><span>{appearance.darkMode?uiText('dark'):uiText('light')}</span></div><ThemeSwitch appearance={appearance}/></div>
          <label className="settings-theme-system"><span>{uiText('followSystem')}</span><Switch.Root className="topic-switch" checked={appearance.themeMode==='system'} onCheckedChange={checked=>appearance.setTheme(checked?'system':appearance.darkMode?'dark':'light')}><Switch.Thumb/></Switch.Root></label>
        </section>
        <ChoicePicker label={uiText('chatFontSize')} value={appearance.chatFontSize} onChange={appearance.setChatFontSize}
          items={chatFontSizes.map(size=>({value:size,label:size+' px',labelStyle:{fontSize:size+'px'}}))}/>
        {!mobileClient&&<ChoicePicker label={uiText('terminalTheme')} value={appearance.terminalTheme} onChange={appearance.setTerminalTheme}
          items={(['auto',...Object.keys(presets)] as TerminalTheme[]).map(value=>{
            const colors=terminalColors(value,appearance.darkMode);
            return {value,label:value==='auto'?uiText('followCala'):value,
              icon:<span aria-hidden="true" className="terminal-swatch" style={{background:colors.background}}>
                {[colors.red,colors.green,colors.blue,colors.magenta].map(color=><i key={color} style={{background:color}}/>)}
              </span>};
          })}/>}
        <DockIconSetting/>
        <ChoicePicker label={appearance.t('language')} value={appearance.locale} onChange={appearance.setLocale}
          items={languageOptions.map(l=>({value:l.value,label:l.label,icon:l.flag
            ?<img src={l.flag} alt="" width="20" height="15"/>
            :<span aria-hidden="true" style={{width:20,flex:'none'}}/>}))} />
        <ChoicePicker label={uiText('sendWhileRunning')} value={sendMode} onChange={setSendMode} items={[{value:'steer',label:uiText('steerSendNow')},{value:'queue',label:uiText('queueAfterThisTurn')}]} />
        {mobileClient&&<details className="mobile-disclosure settings-advanced" open={advanced} onToggle={event=>setAdvanced(event.currentTarget.open)}>
          <summary>{uiText('advanced')}<ChevronRight size={16}/></summary>
          {settingsLinks}
        </details>}
      </div>
    </>:current==='SPACE_SETTINGS'?<SpaceSettings key={space.id} {...{space,appearance,api,applySpace}} openConnections={()=>setView('CONNECTIONS')}/>:(current==='PROJECT_SETTINGS'||current==='PROJECT_RADAR')&&project?<ProjectSettings back={()=>setView('PROJECTS_SETTINGS')} compact={compact} initialTab={current==='PROJECT_RADAR'?'radar':view==='PROJECT_AGENT'?'agent':'general'} radar={<RadarPage settingsOnly openFindings={()=>setView('RADAR')} allowedFeishuIds={space.feishu_connections} {...{api,hostId,project,openTopic}}/>} key={hostId+project.id} {...{project,appearance,api,hostId}} spaceId={space.id} allowedSlackIds={space.slack_connections??null} allowedFeishuIds={space.feishu_connections??null} onSaved={refresh}/>:current==='DEVICES'?<DevicesPage {...{api,compact}} spaceId={space.id} openProject={openRemoteProject}/>:<ConnectionsPage {...{api,delegateConnection}}/>}
  </div></div></section>;
}
