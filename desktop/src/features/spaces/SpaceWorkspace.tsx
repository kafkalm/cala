import {TopicExecutionCard,type ExecutionMetrics,type ExecutionTask,type ExecutionDevice} from '../topics/TopicExecutionCard';
import {SessionMessaging} from '../session/SessionMessaging';
import {Modal} from '../../ui/Modal';
import React,{useEffect,useRef,useState} from 'react';
import {WorkspaceSettings} from '../settings/WorkspaceSettings';
import {Plus,Settings2,Layers, X, PanelLeftOpen, FolderOpen, Search} from 'lucide-react';
import {sessionMotion} from '../../ui/sessionMotion';
import {SessionPage,sessionTasks} from '../session/SessionPage';
import type {SessionTask} from '../session/transcript';
import {AgentPicker,type AgentSelection} from '../topics/AgentPicker';
import {TopicCreateDialog,type TopicProject} from '../topics/TopicCreateDialog';
import {TopicBoard} from '../topics/TopicBoard';
import type {Topic as BoardCard} from '../topics/topic';
import {WorkspaceMonitor,type PendingTask} from '../monitor/WorkspaceMonitor';
import {EmojiPicker} from '../projects/EmojiPicker';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {useAppearance} from '../../useAppearance';
import {ProjectNavigation} from '../projects/ProjectNavigation';
import type {NamedProject} from '../projects/useProjects';
import {previewWorkspace} from '../../api/previewWorkspace';
import type {Agent} from '../projects/ProjectSetup';

type Named={id:string;name:string};
type Space=Named & {icon?:string;inspiration_id:string; feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Task=ExecutionTask;
type Snapshot={snapshot_at?:number;projects:TopicProject[];topics:{id:string;project_id:string;title:string;presentation?:BoardCard;timing?:ExecutionMetrics['timing'];usage?:ExecutionMetrics['usage'];device?:ExecutionDevice}[];tasks:Task[]};
declare global { interface Window {calaSpaces?: <T>(action:string,args?:unknown)=>Promise<T>} }
function host<T>(op:string,args?:unknown){return window.calaSpaces ? window.calaSpaces<T>(op,args) : previewWorkspace<T>(op,args);}
function stage(tasks:Task[]){
  if(tasks.some(t=>['waiting_for_approval','needs_input','interrupted','failed'].includes(t.status)))return 'HITL';
  if(tasks.length && tasks.every(t=>t.status==='completed'))return 'SHIPPED';
  return 'EXECUTING';
}

export function SpaceWorkspace(){
  const [spaces,setSpaces]=useState<Space[]>([]);
  const [active,setActive]=useState(()=>localStorage.getItem('cala.activeSpace')||'personal');
  const [error,setError]=useState('');
  async function load(){
    try {const list=await host<Space[]>('spaces');setSpaces(list);setError('');}
    catch(e){setError(String(e));}
  }
  useEffect(()=>{void load()},[]);
  function select(id:string){localStorage.setItem('cala.activeSpace',id);setActive(id);}
  const space=spaces.find(s=>s.id===active)||spaces[0];
  if(!space)return <main className="p-8">{error?<><p role="alert">无法连接 Cala Core · {error}</p><button onClick={load}>重试</button></>:'正在加载 Space…'}</main>;
  return <SessionMessaging api={host}><Board key={space.id} {...{space,spaces,select}} reload={load}/></SessionMessaging>;
}

function Board({space,spaces,select,reload}:{space:Space;spaces:Space[];select:(id:string)=>void;reload:()=>Promise<void>}){
  const appearance=useAppearance();
  const {t}=appearance;
  const [settingsProject,setSettingsProject]=useState('');
  const [mobile,setMobile]=useState(()=>window.matchMedia('(width < 768px)').matches);
  const [scope,setScope]=useState('ALL'),[view,setView]=useState('KANBAN'),[expanded,setExpanded]=useState(()=>!window.matchMedia('(width < 768px)').matches);
  const menuTrigger=useRef<HTMLButtonElement>(null);
  useEffect(()=>{const media=window.matchMedia('(width < 768px)');const change=()=>{setMobile(media.matches);setExpanded(!media.matches)};media.addEventListener('change',change);return()=>media.removeEventListener('change',change)},[]);
  useEffect(()=>{if(!mobile||!expanded)return;const sidebar=document.getElementById('project-nav')!;sidebar.querySelector<HTMLButtonElement>('.project-toggle')?.focus();
    const key=(e:KeyboardEvent)=>{if(document.querySelector('.base-dialog,[data-base-ui-portal] [data-open]'))return;if(e.key==='Escape'){e.preventDefault();setExpanded(false)}if(e.key==='Tab'){const items=Array.from(sidebar.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),[tabindex="0"]')).filter(el=>el.getClientRects().length);const first=items[0],last=items.at(-1);if(e.shiftKey&&document.activeElement===first){e.preventDefault();last?.focus()}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first?.focus()}}};
    document.addEventListener('keydown',key);return()=>{document.removeEventListener('keydown',key);menuTrigger.current?.focus()};
  },[mobile,expanded]);
  const [snapshot,setSnapshot]=useState<Snapshot>(),[error,setError]=useState('');
  const [editor,setEditor]=useState(''),[input,setInput]=useState(''),[busy,setBusy]=useState(false);
  const [icon,setIcon]=useState('🏝️');
  const [taskAgent,setTaskAgent]=useState<AgentSelection>({agent:'codex',access:'read-only'});
  const [accounts,setAccounts]=useState<Named[]>([]);
  const [activeTask,setActiveTask]=useState('');
  const [attentionVisit,setAttentionVisit]=useState(0);
  const [executionHost,setExecutionHost]=useState('');
  const [topic,setTopic]=useState(''),[lane,setLane]=useState('EXECUTING');
  const [defaults,setDefaults]=useState<Record<string,Agent>>(()=>JSON.parse(localStorage.getItem('cala.projectAgents.'+(window.calaSpaces ? '' : 'preview.')+space.id)||'{}'));
  const nav=useRef<HTMLButtonElement>(null),revision=useRef(0);
  async function refresh(){
    const version=++revision.current;
    const snap=await host<Snapshot>(executionHost?'deviceSnapshot':'snapshot',{id:space.id,hostId:executionHost});
    if(version===revision.current)setSnapshot(snap);
  }
  useEffect(()=>{
    const poll=()=>refresh().catch(e=>setError(String(e)));
    void poll();const timer=setInterval(poll,3500);
    return ()=>{revision.current++;clearInterval(timer)};
  },[executionHost]);
  function edit(mode:string,value=''){setInput(value);setIcon('🏝️');setError('');setEditor(mode);}
  async function submit(e:React.FormEvent<HTMLFormElement>){
    e.preventDefault();if(busy)return;
    const data=new FormData(e.currentTarget),name=input.trim();
    setBusy(true);setError('');
    try{
      if(editor==='space'){
        const created=await host<Space>('createSpace',{name,icon});await reload();select(created.id);
      }else if(editor==='task'){
        const created=await host<SessionTask>('task',{hostId:executionHost,topic_id:topic,title:Array.from(name.split('\n')[0]).slice(0,64).join(''),prompt:name,...taskAgent});
        if(window.calaSpaces)await host('run',{id:created.id,hostId:executionHost});
        setActiveTask(created.id);await refresh();
      }
      setEditor('');
    }catch(e){setError(String(e));}finally{setBusy(false);}
  }
  const projects=snapshot?.projects||[],topics=snapshot?.topics||[],tasks=snapshot?.tasks||[];
  const selected=topics.find(t=>t.id===topic);
  const selectedTask=selected?sessionTasks(selected,tasks.filter(k=>k.topic_id===selected.id),t).find(k=>k.id===activeTask):undefined;
  function openTask(topicId:string,taskId:string){sessionMotion(()=>{setTopic(topicId);setActiveTask(taskId)},'open')}
  const projectId=scope==='INSPIRATION'?space.inspiration_id:scope;
  function showProject(id:string){setScope(id);setTopic('');setActiveTask('');setView('KANBAN');}
  async function addProject(p:NamedProject){
    const saved=await host<Named>('project',{space_id:space.id,name:p.name,workdir:p.workdir});
    await host('projectSettings',{id:saved.id,default_agent:p.default_agent,default_provider_id:p.default_provider_id,default_model:p.default_model||null,default_worktree:p.default_worktree||false});await refresh();return saved.id;
  }
  const cards:BoardCard[]=topics.map(item=>item.presentation || ({id:item.id,title:item.title,project:item.project_id,column:stage(tasks.filter(k=>k.topic_id===item.id)),type:'TOPIC',summaryKey:'spaceQueued',timestampKey:'timestamp5',sessions:[]}));
  const filteredCards=cards.filter(card=>scope==='ALL'||topics.find(item=>item.id===card.id)?.project_id===projectId);
  const pending:PendingTask[]=filteredCards.flatMap(card=>{
    const item=topics.find(topic=>topic.id===card.id)!;
    return sessionTasks(item,tasks.filter(task=>task.topic_id===item.id),t)
      .filter(task=>['waiting_for_approval','needs_input','failed','interrupted'].includes(task.status))
      .map(task=>({id:task.id,topicId:item.id,title:task.title,topicTitle:card.titleKey?t(card.titleKey):item.title,
        kind:task.status==='waiting_for_approval'||item.presentation?.diffContext?'pendingApproval':task.status==='needs_input'?'pendingInput':'pendingIssue'}));
  });
  useEffect(()=>{
    const shortcut=(e:KeyboardEvent)=>{if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();edit('topic')}};
    window.addEventListener('keydown',shortcut);return ()=>window.removeEventListener('keydown',shortcut);
  },[]);
  const title=t(editor==='space'?'newSpace':editor==='task'?'addTask':'newTopic');
  async function connect(account=space.feishu_account) {
    if (!window.calaSpaces) {setError(t('previewDesktopAction')); return;}
    try {await (window as unknown as {calaFeishu:{connect:(id:string)=>Promise<void>}}).calaFeishu.connect(account);}
    catch(e){setError(String(e));}
  }
  useEffect(()=>{
    const open=()=>{void connect()};
    window.addEventListener('cala-connect-current',open);
    return ()=>window.removeEventListener('cala-connect-current',open);
  },[space.feishu_account]);
  return <div data-theme={appearance.darkMode?'dark':'light'} className={'workspace-app space-workspace relative flex flex-col overflow-hidden '+appearance.textMain}>
    <div className="workspace-layout" data-expanded={expanded}>
      {mobile&&expanded&&<div className="navigation-scrim" aria-hidden="true" onClick={()=>setExpanded(false)}/>}
      <ProjectNavigation spaceNavigation={<div className="space-switcher">
        <ChoicePicker label="Space" hideLabel value={space.id} onChange={select}
          items={spaces.map(s=>({value:s.id,label:s.name,icon:s.icon?<span className="space-icon">{s.icon}</span>:<Layers size={17}/>}))}
          action={{label:t('newSpace'),onClick:()=>edit('space')}}/>
        <button aria-label={t('spaceSettings')} title={t('spaceSettings')} onClick={()=>setView('SPACE_SETTINGS')}><Settings2 size={16}/></button>
      </div>} spaceId={window.calaSpaces ? space.id : 'preview.'+space.id} appearance={appearance} cards={topics.map(t=>({project:t.project_id===space.inspiration_id?'INSPIRATION':t.project_id}))}
        activeScope={scope} setActiveScope={showProject} activeView={view} setActiveView={setView} navigationOpen={expanded} drawer={mobile} iconRail={!expanded && !mobile}
        collapseButton={nav} onCollapse={()=>setExpanded(!expanded)} onNavigate={()=>{if(mobile)setExpanded(false)}} defaults={defaults} saveDefault={(id,agent)=>{
          const next={...defaults};if(agent)next[id]=agent;else delete next[id];setDefaults(next);localStorage.setItem('cala.projectAgents.'+(window.calaSpaces ? '' : 'preview.')+space.id,JSON.stringify(next));
        }} openUserSettings={()=>setView('GENERAL_SETTINGS')} openProjectSettings={id=>{setSettingsProject(id==='INSPIRATION'?space.inspiration_id:id);setView('PROJECT_SETTINGS')}} projects={projects.filter(p=>p.id!==space.inspiration_id).map(p=>({...p,icon:'📁'}))} addProject={addProject}/>
      <div inert={mobile&&expanded} className="workspace-toolbar relative z-20"><header className="liquid-pane workspace-header h-12 px-4 flex items-center gap-3">
        {mobile&&<button ref={menuTrigger} aria-expanded={expanded} aria-controls="project-nav" className="project-toggle space-mobile-menu" aria-label={t('expandNavigation')} onClick={()=>setExpanded(true)}><PanelLeftOpen size={18}/></button>}
        <button aria-label={t('commandSearch')} onClick={()=>edit('topic')}
          className={`command-trigger flex-1 max-w-md px-3.5 py-1.5 border flex items-center justify-between font-mono-tech text-xs ${appearance.darkMode?'bg-white/[0.04] border-white/[0.12] text-slate-300':'bg-white/60 border-slate-900/10 text-slate-600'}`}>
          <span className="flex items-center gap-2 truncate"><Search size={14} className="text-cyan-400 shrink-0"/><span className="truncate">{t('commandSearch')}</span></span>
          <span className="ml-2 px-1.5 py-0.5 rounded border text-[10px] shrink-0">⌘K</span>
        </button>
        {!window.calaSpaces&&<span className="workspace-demo-label">{t('chatDemoMode')}</span>}
        <WorkspaceMonitor cards={filteredCards} appearance={appearance} pending={pending} openPending={item=>{setView('KANBAN');setAttentionVisit(n=>n+1);openTask(item.topicId,item.id)}}/>
      </header></div>
      <div inert={mobile&&expanded} className="workspace-body relative z-10 flex overflow-hidden">
        {error&&!editor&&<p role="alert">{error}</p>}
        {view!=='KANBAN'?<WorkspaceSettings view={view} setView={setView} appearance={appearance} api={host} space={space} reload={reload} project={projects.find(p=>p.id===settingsProject)} hostId={executionHost} refresh={refresh} connectFeishu={async id=>{if(!window.calaSpaces)throw Error(t('previewDesktopAction'));await (window as any).calaFeishu.connect(id)}} back={()=>setView('KANBAN')}/>:         !snapshot?<p>{t('spaceLoading')}</p>:
          <TopicBoard appearance={appearance} topics={{mobileLane:lane,setMobileLane:setLane,filteredCards}} renderCard={card=>{
            const item=topics.find(item=>item.id===card.id)!;
            const project=projects.find(p=>p.id===item.project_id);
            return <TopicExecutionCard key={card.id} title={card.titleKey?t(card.titleKey):card.title} project={project?.name||item.project_id}
              device={item.device||{name:executionHost||(appearance.locale==='zh-CN'?'本机':'This device')}} metrics={item}
              tasks={sessionTasks(item,tasks.filter(k=>k.topic_id===card.id),t)} activeTask={activeTask} zh={appearance.locale==='zh-CN'} snapshotAt={snapshot.snapshot_at}
              onAttention={task=>{setAttentionVisit(n=>n+1);openTask(card.id,task.id)}} onTask={task=>openTask(card.id,task.id)} onAdd={()=>{setTopic(card.id);setTaskAgent({agent:project?.default_agent||'codex',provider_id:project?.default_provider_id||undefined,model:project?.default_model||undefined,access:'read-only'});edit('task')}}/>;
          }}/>}
        {selected&&selectedTask&&view==='KANBAN'&&<SessionPage key={selectedTask.id} appearance={appearance} topic={selected}
          project={projects.find(p=>p.id===selected.project_id)?.name||selected.project_id}
          hostId={executionHost} task={selectedTask} attentionVisit={attentionVisit} api={(op,args)=>host(op,{...(args as object),hostId:executionHost})} refresh={refresh}
          close={()=>setActiveTask('')}/>}

      </div>
    </div>
    {editor==='topic'&&<TopicCreateDialog appearance={appearance} api={host} projects={projects} initialProject={scope==='ALL'?space.inspiration_id:projectId} initialHost={executionHost} close={()=>setEditor('')} created={async(result,hostId)=>{setExecutionHost(hostId);const snap=await host<Snapshot>(hostId?'deviceSnapshot':'snapshot',{id:space.id,hostId});setSnapshot(snap);setTopic(result.topic.id);setActiveTask(result.task.id);setScope(result.topic.project_id===space.inspiration_id?'INSPIRATION':result.topic.project_id);setView('KANBAN')}}/>}
    {editor&&editor!=='topic'&&<Modal className="project-editor project-sheet space-editor" onClose={()=>setEditor('')} aria-labelledby="space-editor">
      <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="space-editor">{title}</h1><button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} onClick={()=>setEditor('')}><X size={16}/></button></header><div className="project-fields">
        {editor==='space'?<div className="editor-row"><EmojiPicker value={icon} onChange={setIcon} locale={appearance.locale} t={t} label={t('chooseIcon',{name:input||title})}/><input required aria-label={t('spaceName')} placeholder={t('spaceName')} value={input} onChange={e=>setInput(e.target.value)}/></div>:<><textarea className="topic-intent" aria-label={t('taskPrompt')} placeholder={t('taskPrompt')} required autoFocus value={input} onChange={e=>setInput(e.target.value)}/><div className="topic-execution"><AgentPicker value={taskAgent} onChange={setTaskAgent} api={host} hostId={executionHost} locale={appearance.locale}/></div></>}
        {error&&<p role="alert">{error}</p>}</div><footer><button type="button" onClick={()=>setEditor('')}>{t('cancelEdit')}</button><button disabled={busy||!input.trim()}>{t('createSpaceItem')}</button></footer>
      </form></Modal>}
  </div>;
}
