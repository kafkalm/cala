import {useSendMode} from '../session/SessionMessaging';
import React,{useEffect,useRef} from 'react';
import {ArrowLeft,Link2,Monitor,Layers,FolderOpen,SlidersHorizontal,Sun,Moon} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {SpaceSettings,type SettingsSpace} from './SpaceSettings';
import {ConnectionsPage} from './ConnectionsPage';
import {DevicesPage} from './DevicesPage';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {ProjectSettings} from '../projects/ProjectSettings';

export function WorkspaceSettings({compact,view,setView,appearance,api,space,reload,project,hostId,refresh,connectFeishu,back}:{compact?:boolean;view:string;setView:(view:string)=>void;appearance:Appearance;api:WorkspaceApi;space:SettingsSpace;reload:()=>Promise<void>;project?:{id:string;name:string;workdir?:string|null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};hostId:string;refresh:()=>Promise<void>;connectFeishu:(id:string)=>Promise<void>;back:()=>void}){
  const [sendMode,setSendMode]=useSendMode();
  const zh=appearance.locale==='zh-CN',content=useRef<HTMLDivElement>(null);
  const current=view==='CONNECTORS'?'CONNECTIONS':view;
  useEffect(()=>{content.current?.focus()},[current]);
  const links=[{id:'GENERAL_SETTINGS',name:zh?'通用':'General',Icon:SlidersHorizontal},{id:'CONNECTIONS',name:zh?'连接':'Connections',Icon:Link2},{id:'DEVICES',name:zh?'设备':'Devices',Icon:Monitor},{id:'SPACE_SETTINGS',name:space.name,Icon:Layers},...(project?[{id:'PROJECT_SETTINGS',name:project.name,Icon:FolderOpen,SlidersHorizontal,Sun,Moon}]:[])];
  return <section className="workspace-settings" data-compact={compact}><nav className="settings-navigation" aria-label={zh?'设置导航':'Settings navigation'}><button className="settings-back" onClick={back}><ArrowLeft size={16}/>{compact?(zh?'返回':'Back'):(zh?'返回看板':'Back to board')}</button><h2>{zh?'设置':'Settings'}</h2>{!compact&&links.map(({id,name,Icon})=><button key={id} aria-current={current===id?'page':undefined} onClick={()=>setView(id)}><Icon size={17}/>{name}</button>)}</nav><div ref={content} tabIndex={-1} className="settings-content"><div className="settings-content-inner">
    {current==='GENERAL_SETTINGS'?<>
      <header className="settings-page-heading"><h1>{zh?'通用':'General'}</h1></header>
      <div className="settings-form settings-preferences">
        <ChoicePicker label={zh?'主题':'Theme'} value={appearance.darkMode?'dark':'light'} onChange={value=>{if((value==='dark')!==appearance.darkMode)appearance.toggleTheme()}} items={[{value:'light',label:zh?'浅色':'Light',icon:<Sun size={17}/>},{value:'dark',label:zh?'深色':'Dark',icon:<Moon size={17}/>}]} />
        <ChoicePicker label={zh?'语言':'Language'} value={appearance.locale} onChange={appearance.setLocale} items={[{value:'zh-CN',label:'简体中文',icon:<span aria-hidden="true">🇨🇳</span>},{value:'en',label:'English',icon:<span aria-hidden="true">🇬🇧</span>}]} />
        <ChoicePicker label={zh?'运行中发送':'Send while running'} value={sendMode} onChange={setSendMode} items={[{value:'steer',label:zh?'Steer · 立即补充':'Steer · Send now'},{value:'queue',label:zh?'Queue · 等待本轮结束':'Queue · After this turn'}]} />
      </div>
    </>:current==='SPACE_SETTINGS'?<SpaceSettings key={space.id} {...{space,appearance,api,reload}} openConnections={()=>setView('CONNECTIONS')}/>:current==='PROJECT_SETTINGS'&&project?<ProjectSettings key={project.id} {...{project,appearance,api,hostId}} spaceId={space.id} allowedSlackIds={space.slack_connections??null} allowedFeishuIds={space.feishu_connections??null} onSaved={refresh}/>:current==='DEVICES'?<DevicesPage {...{appearance,api}}/>:<ConnectionsPage {...{appearance,api,connectFeishu}}/>}
  </div></div></section>;
}
