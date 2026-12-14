import {nativeMobile} from '../../api/mobileHost';
import {presets,terminalColors,type TerminalTheme} from '../session/terminalThemes';
import {DeviceInvite} from './DeviceInvite';
import {AgentModelsSettings} from './AgentModelsSettings';
import {VoiceSettings} from './VoiceSettings';
import {Switch} from '@base-ui/react/switch';
import {ThemeSwitch} from '../../ui/ThemeSwitch';
import {RadarPage,type OpenRadarTopic} from '../projects/RadarPage';
import {useSendMode} from '../session/SessionMessaging';
import React,{useEffect,useRef,useState} from 'react';
import {ArrowLeft,Link2,Monitor,Layers,FolderOpen,ChevronRight,Search,Mic,SlidersHorizontal,KeyRound} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {SpaceSettings,type SettingsSpace} from './SpaceSettings';
import {ConnectionsPage} from './ConnectionsPage';
import {DevicesPage} from './DevicesPage';
import {languageOptions} from '../../ui/LanguageMap';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {ProjectSettings} from '../projects/ProjectSettings';

type DockIconMode = 'light' | 'dark';
declare global {
  interface Window {
    calaDockIcon?: (mode?: DockIconMode) => Promise<DockIconMode>;
  }
}

function DockIconSetting({zh}:{zh:boolean}) {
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
    <ChoicePicker label={zh?'Dock 图标':'Dock icon'} value={mode} onChange={select}
      items={(['light', 'dark'] as const).map(value => ({
        value,
        label: value==='light' ? (zh?'浅色':'Light') : (zh?'深色':'Dark'),
        icon: <img src={value==='light'?'../../../desktop/assets/cala-light.png':'../../../desktop/assets/cala.png'} alt="" width="28" height="28"/>
      }))}/>
    {failed && <span role="alert">{zh?'无法更新 Dock 图标，请重试。':'Could not update the Dock icon. Try again.'}</span>}
  </>;
}

export function WorkspaceSettings({compact,view,setView,appearance,api,space,reload,projects,openProject,openRemoteProject,project,hostId,refresh,connectFeishu,openTopic,back,voiceBack}:{compact?:boolean;voiceBack?:()=>void;view:string;setView:(view:string)=>void;appearance:Appearance;api:WorkspaceApi;space:SettingsSpace;reload:()=>Promise<void>;projects:{id:string;name:string;workdir?:string|null}[];openProject:(id:string)=>void;openRemoteProject:(host:string,project:import('./RemoteConnect').RemoteProject)=>Promise<void>;project?:{id:string;name:string;workdir?:string|null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};hostId:string;refresh:()=>Promise<void>;connectFeishu:(id:string)=>Promise<void>;openTopic:OpenRadarTopic;back:()=>void}){
  const [inviting,setInviting]=useState(false);
  const [sendMode,setSendMode]=useSendMode();
  const [query,setQuery]=useState('');
  const zh=appearance.locale==='zh-CN',content=useRef<HTMLDivElement>(null);
  const current=view==='CONNECTORS'?'CONNECTIONS':view;
  useEffect(()=>{content.current?.focus()},[current]);
  const links=[{id:'GENERAL_SETTINGS',name:zh?'通用':'General',Icon:SlidersHorizontal},{id:'CONNECTIONS',name:zh?'连接':'Connections',Icon:Link2},{id:'DEVICES',name:zh?'设备':'Devices',Icon:Monitor},{id:'PROVIDERS',name:zh?'Agent 与模型':'Agents & models',Icon:KeyRound},{id:'SPACE_SETTINGS',name:'Space',Icon:Layers},{id:'PROJECTS_SETTINGS',name:zh?'项目':'Projects',Icon:FolderOpen}];
  return <section className="workspace-settings" data-compact={compact}><nav className="settings-navigation" aria-label={zh?'设置导航':'Settings navigation'}><button className="settings-back" onClick={back}><ArrowLeft size={16}/>{compact?(zh?'返回':'Back'):(zh?'返回看板':'Back to board')}</button><h2>{zh?'设置':'Settings'}</h2>{!compact&&links.map(({id,name,Icon})=><React.Fragment key={id}>{id==='CONNECTIONS'&&<span className="settings-nav-group">{zh?'资源':'Resources'}</span>}{id==='SPACE_SETTINGS'&&<span className="settings-nav-group">{zh?'工作空间':'Workspace'}</span>}<button key={id} aria-current={(current===id||(id==='GENERAL_SETTINGS'&&current==='VOICE_SETTINGS')||(id==='PROJECTS_SETTINGS'&&(current==='PROJECT_SETTINGS'||current==='PROJECT_RADAR')))?'page':undefined} onClick={()=>setView(id)}><Icon size={17}/>{name}</button></React.Fragment>)}</nav><div ref={content} tabIndex={-1} className="settings-content"><div className="settings-content-inner">
    {current==='PROVIDERS'?<AgentModelsSettings api={api} zh={zh}/>:current==='VOICE_SETTINGS'?<VoiceSettings zh={zh} back={voiceBack||(()=>setView('GENERAL_SETTINGS'))}/>:current==='PROJECTS_SETTINGS'?<>
      <header className="settings-page-heading"><h1>{zh?'项目':'Projects'}</h1></header>
      <label className="settings-project-search"><Search size={16}/><input aria-label={zh?'搜索项目':'Search projects'} placeholder={zh?'搜索项目…':'Search projects…'} value={query} onChange={e=>setQuery(e.target.value)}/></label>
      <div className="settings-project-list">{projects.filter(p=>p.name.toLowerCase().includes(query.toLowerCase())).map(p=><button key={p.id} className="settings-project-item" onClick={()=>openProject(p.id)}><FolderOpen size={20}/><span><strong>{p.name}</strong>{p.workdir&&<small>{p.workdir}</small>}</span><ChevronRight size={16}/></button>)}</div>
      {!projects.some(p=>p.name.toLowerCase().includes(query.toLowerCase()))&&<p className="settings-empty">{zh?'没有匹配的项目':'No matching projects'}</p>}
    </>:current==='GENERAL_SETTINGS'?<>
      <header className="settings-page-heading"><h1>{zh?'通用':'General'}</h1></header>
      <div className="settings-form settings-preferences">
        {compact&&<button className="settings-project-item" aria-haspopup="dialog" onClick={()=>setInviting(true)}><Monitor size={18}/><span>{zh?'邀请新设备':'Invite new device'}</span><ChevronRight size={16}/></button>}
        {inviting&&<DeviceInvite api={api} zh={zh} close={()=>setInviting(false)}/>}
        <button className="settings-project-item" onClick={()=>setView('VOICE_SETTINGS')}><Mic size={18}/><span>{zh?'语音输入':'Voice input'}</span><ChevronRight size={16}/></button>
        <section className="settings-theme" aria-label={zh?'主题':'Theme'}>
          <div className="settings-theme-preview"><div><h2>{zh?'主题':'Theme'}</h2><span>{appearance.darkMode?(zh?'深色':'Dark'):(zh?'浅色':'Light')}</span></div><ThemeSwitch appearance={appearance}/></div>
          <label className="settings-theme-system"><span>{zh?'跟随系统':'Follow system'}</span><Switch.Root className="topic-switch" checked={appearance.themeMode==='system'} onCheckedChange={checked=>appearance.setTheme(checked?'system':appearance.darkMode?'dark':'light')}><Switch.Thumb/></Switch.Root></label>
        </section>
        {!nativeMobile&&<ChoicePicker label={zh?'终端配色':'Terminal theme'} value={appearance.terminalTheme} onChange={appearance.setTerminalTheme}
          items={(['auto',...Object.keys(presets)] as TerminalTheme[]).map(value=>{
            const colors=terminalColors(value,appearance.darkMode);
            return {value,label:value==='auto'?(zh?'跟随 Cala':'Follow Cala'):value,
              icon:<span aria-hidden="true" className="terminal-swatch" style={{background:colors.background}}>
                {[colors.red,colors.green,colors.blue,colors.magenta].map(color=><i key={color} style={{background:color}}/>)}
              </span>};
          })}/>}
        <DockIconSetting zh={zh}/>
        <ChoicePicker label={appearance.t('language')} value={appearance.locale} onChange={appearance.setLocale} items={languageOptions.map(l=>({value:l.value,label:l.label,icon:l.flag?<img src={l.flag} alt="" width="20" height="15"/>:<span aria-hidden="true" style={{width:20,flexShrink:0}}/>}))} />
        <ChoicePicker label={zh?'运行中发送':'Send while running'} value={sendMode} onChange={setSendMode} items={[{value:'steer',label:zh?'Steer · 立即补充':'Steer · Send now'},{value:'queue',label:zh?'Queue · 等待本轮结束':'Queue · After this turn'}]} />
      </div>
    </>:current==='SPACE_SETTINGS'?<SpaceSettings key={space.id} {...{space,appearance,api,reload}} openConnections={()=>setView('CONNECTIONS')}/>:(current==='PROJECT_SETTINGS'||current==='PROJECT_RADAR')&&project?<><button className="settings-breadcrumb" onClick={()=>setView('PROJECTS_SETTINGS')}>{zh?'项目':'Projects'}<ChevronRight size={13}/><span>{project.name}</span></button><ProjectSettings initialTab={current==='PROJECT_RADAR'?'radar':'general'} radar={<RadarPage settingsOnly openFindings={()=>setView('RADAR')} allowedFeishuIds={space.feishu_connections} {...{api,hostId,project,zh,openTopic}}/>} key={hostId+project.id} {...{project,appearance,api,hostId}} spaceId={space.id} allowedSlackIds={space.slack_connections??null} allowedFeishuIds={space.feishu_connections??null} onSaved={refresh}/></>:current==='DEVICES'?<DevicesPage {...{appearance,api,compact}} spaceId={space.id} openProject={openRemoteProject}/>:<ConnectionsPage {...{appearance,api,connectFeishu}}/>}
  </div></div></section>;
}
