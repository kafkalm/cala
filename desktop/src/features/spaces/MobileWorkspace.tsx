import React from 'react';
import {mobileHostPage,nativeMobile} from '../../api/mobileHost';
import {Activity, Bell, Columns3, ChevronLeft, ChevronRight, Diamond, Folder, Plus, Settings2, Menu, X} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import type {PendingTask} from '../monitor/WorkspaceMonitor';

export type MobileTab='attention'|'board'|'projects';
function mobileTabs(appearance:Appearance){
  return [
    {id:'attention',label:appearance.t('boardNeedsYou'),Icon:Bell},
    {id:'board',label:appearance.t('kanban'),Icon:Columns3},
    {id:'projects',label:appearance.locale==='zh-CN'?'项目':'Projects',Icon:Folder},
  ] as const;
}
type Project={id:string;icon?:string|null;name:string;attention:number;working:number};
export type MobilePending=PendingTask & {project:string;requestTitle?:string;requestId?:string};

export function MobileWorkspaceHeader({tab,appearance,space,spaces,select,project,projects,openProject,back,settings,projectActions,navigation}:{
  tab:MobileTab;navigation?:React.ReactNode;appearance:Appearance;space:string;spaces:{id:string;name:string;icon?:string}[];select:(id:string)=>void;
  project?:Project;projects:Project[];openProject:(id:string)=>void;back:()=>void;settings:()=>void;projectActions?:React.ReactNode;
}){
  const zh=appearance.locale==='zh-CN';
  return <header className="cala-mobile-header">
    {navigation}
    {project ? <>
      <h1 className="sr-only">{project.name}</h1>
      <button className="mobile-icon mobile-project-back" aria-label={zh?'返回项目':'Back to projects'} onClick={back}><ChevronLeft size={22}/></button>
      <ChoicePicker triggerStyle="title" hideLabel label={zh?'切换项目':'Switch project'} value={project.id} onChange={openProject}
        items={projects.map(p=>({value:p.id,label:p.name,icon:p.icon?<span aria-hidden="true">{p.icon}</span>:<Folder size={16}/>}))}/>
    </> : <>
      {tab==='board'&&<h1 className="mobile-board-title">{appearance.t('kanban')}</h1>}
      <ChoicePicker triggerStyle="capsule" hideLabel label="Space" value={space} onChange={select}
        items={spaces.map(s=>({value:s.id,label:s.name,icon:s.icon?<span aria-hidden="true">{s.icon}</span>:undefined}))}/>
    </>}
    {projectActions||<button className="mobile-icon mobile-settings" aria-label={zh?'设置':'Settings'} onClick={settings}><Settings2 size={18}/></button>}
  </header>;
}

export function MobileProjects({projects,open,appearance,hidden,loading}:{
  projects:Project[];open:(id:string)=>void;appearance:Appearance;hidden:boolean;loading:boolean;
}){
  const zh=appearance.locale==='zh-CN';
  return <main className="cala-mobile-list mobile-projects" hidden={hidden} aria-labelledby="mobile-projects-title">
    <h1 id="mobile-projects-title">{zh?'项目':'Projects'}</h1>
    {loading?<p role="status">{appearance.t('spaceLoading')}</p>:projects.length===0?<p>{zh?'此 Space 没有项目':'No projects in this Space'}</p>:
      <ul>{projects.map(project=><li key={project.id} data-reading-id={project.id}><button className="mobile-card mobile-project" onClick={()=>open(project.id)}>
        <span className="mobile-project-icon" aria-hidden="true">{project.icon||<Folder size={19}/>}</span><strong>{project.name}</strong>
        <span className="mobile-project-stats">
          <span data-tone={project.attention?'attention':undefined}><Diamond size={14}/><span className="sr-only">{appearance.t('boardNeedsYou')} </span>{project.attention}</span>
          <span data-tone={project.working?'working':undefined}><Activity size={14}/><span className="sr-only">{appearance.t('boardWorking')} </span>{project.working}</span>
        </span><ChevronRight size={17} aria-hidden="true"/>
      </button></li>)}</ul>}
  </main>;
}

type WorkingTask={id:string;topicId:string;title:string;project:string};
export function MobileAttention({items,open,working,openWorking,appearance,hidden,loading}:{
  items:MobilePending[];open:(item:MobilePending)=>void;working:WorkingTask[];openWorking:(item:WorkingTask)=>void;
  appearance:Appearance;hidden:boolean;loading:boolean;
}){
  const {t}=appearance;
  const zh=appearance.locale==='zh-CN';
  return <main className="cala-mobile-list mobile-attention" hidden={hidden} aria-labelledby="mobile-attention-title">
    <h1 id="mobile-attention-title">{t('boardNeedsYou')} <span className="mobile-count" data-tone="attention">{loading?'…':items.length}</span></h1>
    {loading?<p role="status">{t('spaceLoading')}</p>:items.length===0?<p>{zh?'暂时没有待处理事项':'You’re all caught up.'}</p>:
      <ul>{items.map(item=><li key={item.requestId||item.id} data-reading-id={item.requestId||item.id}><button className="mobile-card mobile-request" onClick={()=>open(item)}>
        <span className="mobile-request-project"><Folder size={17}/>{item.project}</span>
        <strong>{item.title}</strong>
        <span className="mobile-request-kind"><Diamond size={15}/>{item.requestTitle||t(item.kind)}</span>
        <span className="mobile-request-action">{item.kind==='pendingInput'?(zh?'回复':'Reply'):item.kind==='pendingApproval'?(zh?'审核':'Review'):(zh?'打开会话':'Open Session')}<ChevronRight size={16}/></span>
      </button></li>)}</ul>}
    {working.length>0&&<details className="mobile-card mobile-working">
      <summary><Activity size={18}/><strong>{t('boardWorking')}</strong><span className="mobile-count" data-tone="working">{working.length}</span><ChevronRight size={17} aria-hidden="true"/></summary>
      <ul>{working.map(item=><li key={item.id}><button onClick={()=>openWorking(item)}>
        <span>{item.title}</span><small>{item.project}</small><ChevronRight size={15} aria-hidden="true"/>
      </button></li>)}</ul>
    </details>}
  </main>;
}

export function MobileDock({tab,select,count,appearance,settings}:{
  tab:MobileTab;select:(tab:MobileTab)=>void;count:number;appearance:Appearance;settings:()=>void;
}){
  const zh=appearance.locale==='zh-CN';
  return <nav className="cala-mobile-dock" aria-label={zh?'工作区':'Workspace'}>
    <div className="mobile-tabs">
      {mobileTabs(appearance).map(({id,label,Icon})=>
        <button key={id} aria-label={label} title={label} aria-current={tab===id?'page':undefined} onClick={()=>select(id)}>
          <span><Icon size={22}/>{id==='attention'&&count>0&&<b className="mobile-count">{count>99?'99+':count}</b>}</span>
          <span className="mobile-nav-label">{label}</span>
        </button>)}
    </div>
    <button className="mobile-rail-settings" aria-label={zh?'设置':'Settings'} title={zh?'设置':'Settings'} onClick={settings}><Settings2 size={19}/></button>
  </nav>;
}

export function MobileNavigation({tab,select,settings,appearance}:{tab:MobileTab;select:(tab:MobileTab)=>void;settings:()=>void;appearance:Appearance}){
  const [open,setOpen]=React.useState(false);
  const zh=appearance.locale==='zh-CN';
  function visit(action:()=>void){setOpen(false);action()}
  return <div className="mobile-workspace-menu">
    <button className="mobile-icon" aria-label={zh?'工作区导航':'Workspace navigation'} onClick={()=>setOpen(true)}><Menu size={21}/></button>
    {open&&<Modal className="mobile-navigation-sheet" aria-label={zh?'工作区导航':'Workspace navigation'} onClose={()=>setOpen(false)}>
      <header><button className="mobile-icon" aria-label={zh?'关闭':'Close'} onClick={()=>setOpen(false)}><X size={20}/></button></header>
      <nav>
        {mobileTabs(appearance).map(({id,label,Icon})=>
          <button key={id} aria-current={tab===id?'page':undefined} onClick={()=>visit(()=>select(id))}><Icon size={20}/>{label}</button>)}
        <button onClick={()=>visit(settings)}><Settings2 size={20}/>{zh?'设置':'Settings'}</button>
      </nav>
    </Modal>}
  </div>;
}

export function MobileCreate({label,onClick}:{label:string;onClick:()=>void}){
  return <button className="cala-mobile-create" aria-label={label} onClick={onClick}><Plus size={25} aria-hidden="true"/></button>;
}

export function useMobileLayout(){
  const [mobile,setMobile]=React.useState(isMobileLayout);
  const ref=React.useRef<HTMLDivElement>(null);
  React.useEffect(()=>{
    const query=window.matchMedia(mobileQuery);
    const update=()=>setMobile(isMobileLayout());
    query.addEventListener('change',update);
    return ()=>query.removeEventListener('change',update);
  },[]);
  React.useEffect(()=>{
    const viewport=window.visualViewport;
    const root=ref.current;
    if(!mobile||!viewport||!root)return;
    const update=()=>{
      const editing=document.activeElement?.matches('textarea, input:not([type]), input[type="text"], input[type="search"], input[type="password"]');
      // WKWebView can pan the page as well as resize it, even for the accessory bar.
      const covered=window.innerHeight+viewport.offsetTop-viewport.height;
      const keyboard=editing&&viewport.scale===1&&(nativeMobile||covered>100);
      // A hardware keyboard can leave the floating iOS accessory bar over an unchanged viewport.
      const height=nativeMobile?Math.min(viewport.height,window.innerHeight-64):viewport.height;
      root.style.setProperty('--mobile-keyboard-height',keyboard?`${height}px`:'');
      root.style.setProperty('--mobile-viewport-top',keyboard?`${viewport.offsetTop}px`:'');
      root.toggleAttribute('data-keyboard-open',Boolean(keyboard));
      root.toggleAttribute('data-software-keyboard',Boolean(keyboard&&covered>100));
    };
    window.addEventListener('resize',update);
    viewport.addEventListener('resize',update);
    viewport.addEventListener('scroll',update);
    document.addEventListener('focusin',update);
    document.addEventListener('focusout',update);
    return ()=>{
      window.removeEventListener('resize',update);
      viewport.removeEventListener('resize',update);
      viewport.removeEventListener('scroll',update);
      document.removeEventListener('focusin',update);
      document.removeEventListener('focusout',update);
      root.style.removeProperty('--mobile-keyboard-height');
      root.style.removeProperty('--mobile-viewport-top');
      root.removeAttribute('data-keyboard-open');
      root.removeAttribute('data-software-keyboard');
    };
  },[mobile]);
  return {mobile,ref};
}

// Input method never decides how much content fits. CSS expands this shell with available width.
const mobileQuery='(width < 1100px)';
function isMobileLayout(){
  return mobileHostPage||new URLSearchParams(location.search).get('layout')==='mobile'||window.matchMedia(mobileQuery).matches;
}
