import {currentLocale,uiText} from '../../i18n';
import {RaceSessionAction} from '../topics/RaceRound';
import {raceBoard} from '../topics/raceBoard';
import {raceDefaults} from '../topics/raceDraft';
import type {RaceSource} from '../topics/RaceFields';
import {useWorkspaceScroll} from './useWorkspaceScroll';
import {useWorkspaceRoute} from './useWorkspaceRoute';
import {TopicSources,TopicSourcesDialog} from '../topics/TopicSources';
import {rememberPosition,restorePosition,savedPosition,type ReadingPosition} from '../../api/mobileReadingPosition';
import {nativeMobile} from '../../api/mobileHost';
import {readWorkspace,saveWorkspace,scopedKey} from '../../api/mobileCache';
import {GoTo,type Destination} from '../navigation/GoTo';
import {TopicActions,TopicArchive,BoardContext,ArchiveReceipt} from '../topics/TopicActions';
import {RadarPage} from '../projects/RadarPage';
import {workspaceKey,workspaceRef} from '../../api/workspaceSnapshot';
import {TopicExecutionCard} from '../topics/TopicExecutionCard';
import {SessionMessaging} from '../session/SessionMessaging';
import React,{Activity,useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {WorkspaceSettings} from '../settings/WorkspaceSettings';
import {WorkspaceEditor} from './WorkspaceEditor';
import {Settings2,Folder,Search,Unplug,RefreshCw} from 'lucide-react';
import {sessionMotion} from '../../ui/sessionMotion';
import {SessionDelegations} from '../session/SessionDelegations';
import {SessionPage} from '../session/SessionPage';
import type {SessionTask} from '../session/transcript';
import {TopicCreateDialog,titleFromPrompt,type CreatedTopic} from '../topics/TopicCreateDialog';
import {TopicBoard} from '../topics/TopicBoard';
import type {Topic as BoardCard} from '../topics/topic';
import {MergeList} from '../monitor/MergeQueue';
import {WorkspaceNotifications} from '../monitor/WorkspaceNotifications';
import {type PendingTask,mergeQueue,indexBoard,boardView,boardLane,searchDestinations} from './boardModel';
import {useWorkspaceSnapshot} from './useWorkspaceSnapshot';
import {workspaceReader} from './workspacePolling';
import {TokenStatistics} from '../monitor/TokenStatistics';
import {WorkspaceMonitor} from '../monitor/WorkspaceMonitor';
import {ChoicePicker,type ChoiceRefresh} from '../../ui/ChoicePicker';
import {useAppearance} from '../../useAppearance';
import {ProjectNavigation} from '../projects/ProjectNavigation';
import type {NamedProject} from '../projects/project';
import {defaultSpaceIcon,workspaceApi,workspaceError,type Space} from '../../api/workspace';
import {newId} from '../../ui/newId';
import {MobileAttention,MobileCreate,MobileDock,MobileNavigation,MobileProjects,MobileWorkspaceHeader,useMobileLayout,type MobileTab} from './MobileWorkspace';

declare global { interface Window {calaSpaces?: <T>(action:string,args?:unknown)=>Promise<T>} }
function host<T>(op:string,args?:unknown){return workspaceApi<T>(op,args);}

function WorkspaceConnection({error,loading,retry}:{error:string;loading:boolean;retry:()=>void}){
  const {darkMode}=useAppearance();
  const {mobile,ref}=useMobileLayout();

  const title=loading?uiText('connectingToWorkspace'):uiText('workspaceUnavailable');
  return <main ref={ref} data-mobile={mobile} className="workspace-app connection-screen" data-theme={darkMode?'dark':'light'}>
    <section className="connection-panel" aria-labelledby="connection-title" aria-busy={loading}>
      <div className="connection-symbol" aria-hidden="true">{loading?<RefreshCw size={26}/>:<Unplug size={26}/>}</div>
      {!mobile&&<span className="connection-brand">Cala</span>}
      <h1 id="connection-title" role="status">{title}</h1>
      {!loading&&<p>{uiText('connectionRetryHint')}</p>}
      {error&&<>
        <button className="connection-retry" disabled={loading} onClick={retry}><RefreshCw size={15}/>{loading?uiText('connecting'):uiText('reconnect')}</button>
        <details className="connection-details"><summary>{uiText('errorDetails')}</summary><pre>{error}</pre></details>
      </>}
    </section>
  </main>;
}

export function SpaceWorkspace(){
  const [spaces,setSpaces]=useState<Space[]>([]);
  const [active,setActive]=useState(()=>localStorage.getItem(scopedKey('cala.activeSpace'))||'personal');
  const [error,setError]=useState('');
  const [loading,setLoading]=useState(true);
  const [reader]=useState(()=>workspaceReader(()=>host<Space[]>('spaces'),setSpaces));
  async function load(){
    setLoading(true);
    try {await reader.poll();setError('');}
    catch(e){setError(String(e));}
    finally{setLoading(false);}
  }
  function applySpace(next:Space){
    reader.invalidate();
    setSpaces(current=>current.some(s=>s.id===next.id)
      ?current.map(s=>s.id===next.id?next:s):[...current,next]);
  }
  useEffect(()=>{
    if(!nativeMobile?.scope||!spaces.length)return;
    const names=spaces.map(({id,name,icon,inspiration_id})=>({id,name,icon,inspiration_id}));
    void saveWorkspace('spaces',names,nativeMobile.scope).catch(()=>{});
  },[spaces]);
  useEffect(()=>{let mounted=true;
    if(nativeMobile?.scope)void readWorkspace<Space[]>('spaces').then(cached=>{if(mounted&&cached)setSpaces(current=>current.length?current:cached)}).catch(()=>{});
    void load();return ()=>{mounted=false}
  },[]);
  function select(id:string){
    localStorage.setItem(scopedKey('cala.activeSpace'),id);
    setActive(id);
    // Changing Space replaces the whole board, including the original menu trigger.
    requestAnimationFrame(()=>document.querySelector<HTMLButtonElement>(
      '.space-switcher .agent-picker-trigger,.cala-mobile-header .agent-picker-trigger'
    )?.focus({preventScroll:true}));
  }
  const space=spaces.find(s=>s.id===active)||spaces[0];
  if(!space)return <WorkspaceConnection error={error} loading={loading} retry={load}/>;
  const refreshSpaces={onOpen:load,loading,error:error?uiText('connectionFailed'):''};
  return <SessionMessaging api={host}><Board key={space.id} {...{space,spaces,select,applySpace,refreshSpaces}}/></SessionMessaging>;
}

function Board({space,spaces,select,applySpace,refreshSpaces}:{space:Space;spaces:Space[];refreshSpaces:ChoiceRefresh;select:(id:string)=>void;applySpace:(value:Space)=>void}){
  const {mobile,ref:workspace}=useMobileLayout();
  const appearance=useAppearance(mobile);
  const {t}=appearance;
  const [settingsProject,setSettingsProject]=useState('');
  const [goTo,setGoTo]=useState(false);
  const [locationVisit,setLocationVisit]=useState<{id:string;race?:string}>();
  const located=locationVisit?.id;
  const [createProject,setCreateProject]=useState<string>();
  const {scope,setScope,topic,setTopic,activeTask,setActiveTask,mobileTab,setMobileTab,mobileProject,setMobileProject,lane,setLane}=useWorkspaceRoute(space.id);
  const [view,setView]=useState('KANBAN'),[expanded,setExpanded]=useState(true);
  // Cards remount when completion moves a Topic to a different lane.
  const raceExpansion=useRef(new Map<string,boolean>());
  const [raceSource,setRaceSource]=useState<(RaceSource&{project:string;hostId:string})>();
  const [sourceTopic,setSourceTopic]=useState<string|null>(null);
  const [error,setError]=useState('');
  const [editor,setEditor]=useState<''|'task'|'space'|'topic'>('');
  const [input,setInput]=useState('');
  const {snapshot,setSnapshot,invalidate,refresh,poll,syncAfterWrite,syncError,lastSync}=useWorkspaceSnapshot(space.id,setMobileProject,setActiveTask);
  const {rememberWorkspaceScroll,returnFocus,clearWorkspaceScroll}=useWorkspaceScroll(workspace,mobile,activeTask);
  const relatedHistory=useRef<string[]>([]);
  const sessionReading=useRef(new Map<string,ReadingPosition>());
  const quickSubmission=useRef<{project:string;prompt:string;key:string}>(null);
  const [attentionVisit,setAttentionVisit]=useState(0);
  const [attentionRequest,setAttentionRequest]=useState<string>();
  const [executionHost,setExecutionHost]=useState(()=>workspaceRef(topic).hostId);
  const ready=Boolean(snapshot);
  useLayoutEffect(()=>{
    if(!mobile||!ready||activeTask)return;
    const nodes=Array.from(workspace.current?.querySelectorAll<HTMLElement>('.cala-mobile-list,.stage-cards')||[]).filter(n=>n.clientHeight);
    const cleanup=nodes.map(node=>{
      const key='scroll.'+space.id+'.'+(node.closest('[data-stage]')?scope+'.'+node.closest<HTMLElement>('[data-stage]')?.dataset.stage:node.className);
      let anchor=savedPosition(key);
      if(anchor)restorePosition(node,anchor);
      let frame=0,width=node.clientWidth,inset=node.offsetTop,restoredTop=node.scrollTop;
      const resize=new ResizeObserver(()=>{
        if(!node.clientWidth||(width===node.clientWidth&&inset===node.offsetTop))return;
        cancelAnimationFrame(frame);
        width=node.clientWidth;
        inset=node.offsetTop;
        if(anchor)restorePosition(node,anchor);
        // Don't replace a right-column anchor with its left neighbor on reflow.
        restoredTop=node.scrollTop;
      });
      resize.observe(node);
      const save=()=>{
        cancelAnimationFrame(frame);
        if(node.clientWidth!==width||node.scrollTop===restoredTop)return;
        frame=requestAnimationFrame(()=>{
          anchor=rememberPosition(node,key);
          restoredTop=node.scrollTop;
        });
      };
      node.addEventListener('scroll',save,{passive:true});
      return ()=>{resize.disconnect();node.removeEventListener('scroll',save);cancelAnimationFrame(frame)};
    });
    return ()=>cleanup.forEach(remove=>remove());
  },[ready,space.id,mobile,activeTask,mobileProject,mobileTab,scope,lane]);
  function edit(mode:'space'|'task'|'topic',value=''){
    if(mode!=='space')rememberWorkspaceScroll();
    setCreateProject(undefined);setInput(value);setError('');setEditor(mode);
  }
  async function startTask(created:SessionTask){
    const createdKey=workspaceKey(executionHost,created.id);
    returnFocus.current={task:createdKey};
    // A poll started before creation must not close the new session while run is pending.
    invalidate();
    setSnapshot(current=>current&&({...current,tasks:[...current.tasks.filter(task=>task.id!==createdKey),{...created,id:createdKey,topic_id:topic}]}));
    setAttentionRequest(undefined);setAttentionVisit(0);
    setActiveTask(createdKey);
    try{
      await host('run',{id:created.id,hostId:executionHost});
      await syncAfterWrite();
    }catch(e){setError(workspaceError(e))}
  }
  const index=useMemo(()=>indexBoard(snapshot&&{
    ...snapshot,projects:snapshot.projects.map(p=>p.id===space.inspiration_id?{...p,name:t('inspiration')}:p)
  }),[snapshot,space.inspiration_id,appearance.locale]);
  const {projects,topics,topicsById,projectsById,tasksByTopic,cards,counts,mobileProjects}=index;
  const queue=useMemo(()=>mergeQueue(index),[index]);
  function openMerge(item:{topicId:string;taskId:string},trigger?:HTMLElement){
    setView('KANBAN');
    openTask(item.topicId,item.taskId,false,undefined,trigger);
  }
  const sessionApi=useCallback(async <T,>(op:string,args?:unknown)=>{
    const result=await host<T>(op,{...(args as object),hostId:executionHost});
    if(op==='run')setError('');
    return result;
  },[executionHost]);
  const selected=topicsById.get(topic);
  const task=index.tasksById.get(activeTask);
  const selectedTask=selected&&task?.topic_id===selected.id?task:undefined;
  function sessionRaceAction(){
    if(!selectedTask||!selected?.races?.length)return null;
    const board=raceBoard(tasksByTopic.get(selected.id)||[],selected.races);
    for(const round of [...board.current,...board.history]){
      const index=round.groups.findIndex(group=>group.some(t=>t.id===selectedTask.id));
      if(index>=0)return <RaceSessionAction key={round.race.id} round={round} index={index} hostId={executionHost} api={host} refresh={refresh}/>;
    }
  }
  function openTask(topicId:string,taskId:string,attention=false,requestId?:string,trigger?:HTMLElement){
    relatedHistory.current=[];
    rememberWorkspaceScroll();
    returnFocus.current={trigger,task:taskId};
    sessionMotion(()=>{
      setTopic(topicId);setExecutionHost(workspaceRef(topicId).hostId);setActiveTask(taskId);
      setAttentionRequest(requestId);setAttentionVisit(n=>attention?n+1:0);
    },'open');
  }
  const projectId=scope==='INSPIRATION'?space.inspiration_id:scope;
  function finishTopicCreation(result:CreatedTopic,hostId:string){
    const project=workspaceKey(hostId,result.topic.project_id),topicId=workspaceKey(hostId,result.topic.id);
    if(result.race){
      setScope(project);setView('KANBAN');setTopic(topicId);setActiveTask('');setLocationVisit({id:topicId,race:result.race});
      if(mobile){setMobileTab('projects');setMobileProject(project);setLane('EXECUTING')}
      void syncAfterWrite();return;
    }
    const taskId=workspaceKey(hostId,result.task.id);
    if(project===projectId)rememberWorkspaceScroll();
    else clearWorkspaceScroll();
    returnFocus.current={task:taskId};
    sessionMotion(()=>{
      setSnapshot(current=>current&&({
        ...current,
        topics:current.topics.some(t=>t.id===topicId)?current.topics:[...current.topics,{...result.topic,id:topicId,project_id:project,status:'working'}],
        tasks:current.tasks.some(t=>t.id===taskId)?current.tasks:[...current.tasks,{...result.task,id:taskId,topic_id:topicId}],
      }));
      setExecutionHost(hostId);setTopic(topicId);setActiveTask(taskId);setScope(project);setView('KANBAN');
      setAttentionRequest(undefined);setAttentionVisit(0);
      if(mobile){setMobileTab('projects');setMobileProject(project);setLane('EXECUTING')}
    },'open');
    void syncAfterWrite();
  }
  async function quickCreate(prompt:string,projectKey:string,title=titleFromPrompt(prompt)){
    const project=projectsById.get(projectKey);
    if(!project)return;
    const {id,hostId}=workspaceRef(projectKey);
    if(quickSubmission.current?.project!==projectKey||quickSubmission.current.prompt!==prompt)
      quickSubmission.current={project:projectKey,prompt,key:newId()};
    const result=await host<CreatedTopic>('startTopic',{
      hostId,project_id:id,title,prompt,
      agent:project.default_agent,provider_id:project.default_provider_id??undefined,model:project.default_model??undefined,
      idempotencyKey:quickSubmission.current.key,
    });
    quickSubmission.current=null;
    finishTopicCreation(result,hostId);
  }
  function showProject(id:string){
    clearWorkspaceScroll();setLocationVisit(undefined);
    setMobileProject(id==='ALL'?'':id);setMobileTab(id==='ALL'?'board':'projects');
    setScope(id);setTopic('');setActiveTask('');
    setView(current=>current==='ARCHIVED'||current==='TOKEN_STATISTICS'?current:'KANBAN');
  }
  async function addProject(p:NamedProject){
    const saved=await host<NamedProject>('project',{
      space_id:space.id,name:p.name,icon:p.icon,workdir:p.workdir,default_agent:p.default_agent,
      default_provider_id:p.default_provider_id,default_model:p.default_model||null,
    });
    setSnapshot(current=>current&&!current.projects.some(project=>project.id===saved.id)
      ?{...current,projects:[...current.projects,saved]}:current);
    void syncAfterWrite();
    return saved.id;
  }
  const [undoCards,setUndoCards]=useState<BoardCard[]>([]);
  const {filteredCards,receipts,visibleBoardRows,pending,mobileWorking}=useMemo(
    ()=>boardView(index,projectId,undoCards,mobile,snapshot?.requests),[index,projectId,undoCards,mobile,snapshot?.requests]);
  useEffect(()=>setUndoCards([]),[projectId,view]);
  const boardProject=mobileTab==='projects'?mobileProjects.find(project=>project.id===mobileProject):undefined;
  const allBoard=mobile&&mobileTab==='board';
  const showBoard=!mobile||allBoard||Boolean(boardProject);
  // A Topic may move columns while the session is open. Follow it once on return.
  const returningTopic=useRef('');
  useLayoutEffect(()=>{
    if(!returningTopic.current)return;
    const item=topicsById.get(returningTopic.current);
    returningTopic.current='';
    if(item&&(allBoard||item.project_id===mobileProject)&&item.status!=='archived')setLane(boardLane[item.status]);
  },[topicsById,mobileProject,allBoard]);
  function openMobileProject(id:string){
    showProject(id);
    const projectsInScope=id==='ALL'?mobileProjects:mobileProjects.filter(project=>project.id===id);
    setLane(projectsInScope.some(p=>p.attention)?'HITL':projectsInScope.some(p=>p.working)?'EXECUTING':projectsInScope.some(p=>p.total)?'SHIPPED':'HITL');
  }
  function selectMobileTab(tab:MobileTab){
    clearWorkspaceScroll();
    if(tab==='board'&&!allBoard){openMobileProject('ALL');return}
    setActiveTask('');setMobileTab(tab);setMobileProject('');setView('KANBAN');
  }
  const mobileNavigation=<MobileNavigation tab={mobileTab} select={selectMobileTab} settings={()=>setView('GENERAL_SETTINGS')} appearance={appearance}/>;
  function openPending(item:PendingTask,trigger?:HTMLElement){
    setView('KANBAN');openTask(item.topicId,item.id,true,item.requestId,trigger);
  }
  const statisticsFocus=useRef('');
  function openRadar(id:string){
    rememberWorkspaceScroll();
    setSettingsProject(id==='INSPIRATION'?space.inspiration_id:id);
    setView('RADAR');
  }
  function openStatistics(){
    statisticsFocus.current=document.activeElement?.matches('.statistics-nav')?'.statistics-nav':document.activeElement?.matches('.wm-cell')?'.wm-cell[data-kind=monitorUsage]':'.board-overflow-trigger';
    rememberWorkspaceScroll();setView('TOKEN_STATISTICS');
  }
  function backToBoard(selector:string){
    setView('KANBAN');
    requestAnimationFrame(()=>workspace.current?.querySelector<HTMLButtonElement>(selector)?.focus({preventScroll:true}));
  }
  function openArchive(){setActiveTask('');setView('ARCHIVED')}
  useEffect(()=>{
    const shortcut=(e:KeyboardEvent)=>{
      if(mobile||editor||e.isComposing||!(e.metaKey||e.ctrlKey)||e.key.toLowerCase()!=='k')return;
      e.preventDefault();
      workspace.current?.querySelector<HTMLInputElement>('.goto-command input')?.focus({preventScroll:true});
      setGoTo(true);
    };
    window.addEventListener('keydown',shortcut);return ()=>window.removeEventListener('keydown',shortcut);
  },[mobile,editor]);
  const destinations=useMemo(()=>goTo?searchDestinations(index,space.name):[],[goTo,index,space.name]);
  function visit(item:Destination){
    setGoTo(false);setView(item.archived?'ARCHIVED':'KANBAN');
    if(item.kind==='project'){
      if(mobile)openMobileProject(item.projectId);else showProject(item.projectId);
      requestAnimationFrame(()=>workspace.current?.querySelector<HTMLButtonElement>(mobile
        ?'.cala-mobile-header [data-trigger-style=title] button'
        :'#project-scopes .project-row:is([aria-current=page],[data-current])')?.focus());
      return;
    }
    // A new search destination supersedes the point we left when opening the old session.
    clearWorkspaceScroll();setScope(item.projectId);
    if(mobile){setMobileTab('projects');setMobileProject(item.projectId)}
    if(item.kind==='task'&&!item.archived){
      setLocationVisit(undefined);openTask(item.topicId!,item.id);return;
    }
    setActiveTask('');setLocationVisit({id:item.kind==='task'?item.topicId!:item.id});
  }
  // A newly started race enters the board with the next Core snapshot.
  const locatedTopic=located?topicsById.get(located):undefined;
  const locationReady=!!locatedTopic&&(!locationVisit?.race||!!locatedTopic.races?.some(r=>r.id===locationVisit.race));
  useLayoutEffect(()=>{
    if(!locationVisit||!locationReady)return;
    const target=topicsById.get(locationVisit.id);
    if(target?.status==='archived'&&view!=='ARCHIVED'){setView('ARCHIVED');setLocationVisit({id:target.id});return}
    if(target&&target.status!=='archived')setLane(boardLane[target.status]);
    const node=document.getElementById((view==='ARCHIVED'?'archive-':'topic-')+locationVisit.id);
    if(!node)return;
    const details=node.querySelector('details');
    if(details)details.open=true;
    // Distant rows acquire their actual height as they enter the viewport.
    // Jump directly there so intermediate layout changes cannot interrupt a long scroll.
    const nearby=Math.abs(node.getBoundingClientRect().top-window.innerHeight/2)<window.innerHeight;
    const smooth=nearby&&!matchMedia('(prefers-reduced-motion: reduce)').matches;
    node.scrollIntoView({block:'center',behavior:smooth?'smooth':'instant'});
    node.focus({preventScroll:true});
  },[locationVisit,locationReady]);
  async function connect(account=space.feishu_account) {
    try {
      const installed=await host<{feishu:boolean}>('connectorInstallations');
      if(!installed.feishu){setView('CONNECTIONS');return}
      await (window as unknown as {calaFeishu:{connect:(id:string)=>Promise<void>}}).calaFeishu.connect(account);}
    catch(e){setError(workspaceError(e));}
  }
  useEffect(()=>{
    const open=()=>{void connect()};
    window.addEventListener('cala-connect-current',open);
    return ()=>window.removeEventListener('cala-connect-current',open);
  },[space.feishu_account]);
  const globalCards=view==='CARD_EXTENSIONS';
  const exampleTopic=(globalCards||!!settingsProject)?snapshot?.topics.find(t=>t.status!=='archived'&&
    (globalCards?!workspaceRef(t.project_id).hostId:t.project_id===settingsProject)):undefined;
  const settingsKey=globalCards?(exampleTopic?.project_id||space.inspiration_id):settingsProject;
  const settingsTarget=workspaceRef(settingsKey);
  const settingsItem=projectsById.get(settingsKey);
  const settingsProjectData=settingsItem?{...settingsItem,id:settingsTarget.id,
    cardContext:exampleTopic?{topic:exampleTopic,tasks:snapshot!.tasks.filter(task=>task.topic_id===exampleTopic.id)}:undefined}:undefined;
  async function openSettingsTopic(id:string,stillSelected:()=>boolean){
    await refresh();
    if(!stillSelected())return;
    const key=workspaceKey(settingsTarget.hostId,id);
    if(mobile){setMobileTab('projects');setMobileProject(settingsProject)}
    setLocationVisit({id:key});
    setScope(settingsProject);
    setView('KANBAN');
    setTopic(key);
    setActiveTask('');
  }
  const spacePicker=<ChoicePicker label={uiText('spaceLabel')} hideLabel value={space.id} onChange={select}
    triggerStyle={mobile?'capsule':undefined} refresh={refreshSpaces}
    items={spaces.map(s=>({value:s.id,label:s.name,icon:<span aria-hidden="true" className="space-icon">{s.icon||defaultSpaceIcon}</span>}))}
    action={mobile?undefined:{label:t('newSpace'),onClick:()=>edit('space')}}/>;
  const goToProps={
    space,projects,items:destinations,unavailable:Boolean(snapshot?.unavailable?.length),
    open:visit,settings:()=>{setGoTo(false);setView('GENERAL_SETTINGS')},
    create:(query:string,project:string)=>{
      setGoTo(false);setView('KANBAN');edit('topic',query);setCreateProject(project==='ALL'?'':workspaceRef(project).id);
      setExecutionHost(project==='ALL'?'':workspaceRef(project).hostId);
    },
  };
  return <div ref={workspace} data-mobile={mobile} data-session={Boolean(selectedTask&&view==='KANBAN')} data-theme={appearance.darkMode?'dark':'light'} className={'workspace-app space-workspace relative flex flex-col overflow-hidden '+appearance.textMain}>
    {sourceTopic&&<TopicSourcesDialog topic={sourceTopic} api={host} refresh={refresh} close={()=>setSourceTopic(null)}/>}
    <div className="workspace-layout" data-expanded={expanded}>
      {mobile&&view==='KANBAN'&&<MobileWorkspaceHeader tab={mobileTab} navigation={mobileNavigation} appearance={appearance} spacePicker={spacePicker}
        project={boardProject} projects={mobileProjects} openProject={openMobileProject} back={()=>setMobileProject('')}
        settings={()=>setView('GENERAL_SETTINGS')} projectActions={showBoard&&<BoardContext radarPending={boardProject?.radar_pending} onRadar={boardProject?()=>openRadar(boardProject.id):undefined} name={boardProject?.name||t('allProjects')} onArchive={openArchive} onStatistics={openStatistics}/>}/>}
      {!mobile&&<>
      <ProjectNavigation createTopic={id=>goToProps.create('',id)} spaceNavigation={<div className="space-switcher">
        {spacePicker}
        <button aria-label={t('spaceSettings')} title={t('spaceSettings')} onClick={()=>setView('SPACE_SETTINGS')}><Settings2 size={16}/></button>
      </div>} spaceId={space.id} appearance={appearance} counts={counts} total={cards.length} inspirationId={space.inspiration_id}
        activeScope={scope===space.inspiration_id?'INSPIRATION':scope} setActiveScope={showProject} activeView={view} setActiveView={setView} iconRail={!expanded}
        onCollapse={()=>setExpanded(value=>!value)} openUserSettings={()=>setView('GENERAL_SETTINGS')} openProjectRadar={openRadar} openStatistics={openStatistics} openProjectSettings={id=>{setSettingsProject(id==='INSPIRATION'?space.inspiration_id:id);setView('PROJECT_SETTINGS')}} projects={projects.filter(p=>p.id!==space.inspiration_id).map(p=>({...p,icon:p.icon||'📁'}))} addProject={addProject}/>
      <div className="workspace-toolbar relative z-20"><header className="liquid-pane workspace-header h-12 px-4 flex items-center gap-3">
        <GoTo {...goToProps} expanded={goTo} initialProject={scope==='ALL'?'ALL':projectId}
          onExpand={()=>setGoTo(true)} close={()=>setGoTo(false)} start={quickCreate}/>
        <WorkspaceNotifications appearance={appearance} queue={queue} openMerge={openMerge} pending={pending} openPending={openPending} loading={!snapshot}/>
      </header></div></>}
      <div className="workspace-body relative z-10 flex overflow-hidden">
        {((!editor&&(error||syncError))||Boolean(snapshot?.unavailable?.length))&&<div className="workspace-host-notice" role="status">
          {!editor&&(error||syncError)&&<p>{nativeMobile&&!error&&lastSync?uiText('hostOfflineLastSynced')+new Date(lastSync).toLocaleString(currentLocale()):error||syncError}</p>}
          {snapshot?.unavailable?.map(peer=><div key={peer.host_id}>{peer.name} · {peer.state}</div>)}
        </div>}
        {view==='RADAR'&&<div className="workspace-radar">{settingsProjectData?<RadarPage key={settingsProject} api={host} hostId={settingsTarget.hostId} project={settingsProjectData} allowedFeishuIds={space.feishu_connections} back={()=>{backToBoard('.board-radar');void syncAfterWrite()}} openTopic={openSettingsTopic}/>:<button className="settings-button" onClick={()=>setView('KANBAN')}>{uiText('backToBoard')}</button>}</div>}
        {view==='TOKEN_STATISTICS'&&<TokenStatistics api={host} space={space.id} mobile={mobile} initialScope={mobile?boardProject?.id||'ALL':projectId} projects={projects.map(p=>({...p,deviceName:p.deviceName||index.deviceNames.get(p.id)}))} back={()=>backToBoard(statisticsFocus.current)}/>}
        {view!=='KANBAN'&&view!=='RADAR'&&view!=='ARCHIVED'&&view!=='TOKEN_STATISTICS'&&<WorkspaceSettings openRemoteProject={async(hostId,project)=>{await refresh();showProject(workspaceKey(hostId,project.id))}} compact={mobile} voiceBack={selectedTask?()=>setView('KANBAN'):undefined} projects={projects} openProject={id=>{setSettingsProject(id);setView('PROJECT_SETTINGS')}} view={view} setView={setView} appearance={appearance} api={host} space={space} applySpace={applySpace} project={settingsProjectData} hostId={settingsTarget.hostId} refresh={refresh} delegateConnection={service=>quickCreate(uiText('connectorPrompt',{service}),space.inspiration_id,uiText('connect')+' '+service)} openTopic={openSettingsTopic} back={()=>setView('KANBAN')}/>}
        {view==='ARCHIVED'&&<TopicArchive key={scope} topics={topics.filter(item=>item.status==='archived'&&(scope==='ALL'||item.project_id===projectId))} projects={projects} name={scope==='ALL'?t('allProjects'):projectsById.get(projectId)?.name||t('inspiration')} all={scope==='ALL'} api={host} refresh={refresh} back={()=>setView('KANBAN')}/>}
        <Activity mode={view==='KANBAN'?'visible':'hidden'}>
          {mobile&&<>
          <MobileAttention merges={queue.pending.length||queue.uncertain.length||queue.merged.length||queue.checking?<MergeList compact queue={queue} open={openMerge}/>:null} items={pending} open={openPending} working={mobileWorking} openWorking={(item,trigger)=>openTask(item.topicId,item.id,false,undefined,trigger)}
            appearance={appearance} hidden={mobileTab!=='attention'} loading={!snapshot}/>
          <MobileProjects openStatistics={openStatistics} projects={mobileProjects} open={openMobileProject} appearance={appearance} hidden={mobileTab!=='projects'||showBoard} loading={!snapshot}/></>}
        {!snapshot?(mobile?null:<p>{t('spaceLoading')}</p>):
          showBoard&&<TopicBoard located={located} selected={topic} receipts={new Map(receipts.map(card=>[card.id,<ArchiveReceipt key={card.id} title={card.title||''} restore={async()=>{
            const ref=workspaceRef(card.id);
            await host('archiveTopic',{id:ref.id,hostId:ref.hostId,archived:false});
            await refresh();
            requestAnimationFrame(()=>document.getElementById('topic-'+card.id)?.focus({preventScroll:true}));
          }} dismiss={()=>setUndoCards(rows=>rows.filter(row=>row.id!==card.id))}/>]))} inert={mobile&&Boolean(selectedTask)} compact={mobile} header={<BoardContext radarPending={projectsById.get(projectId)?.radar_pending} onRadar={scope!=='ALL'?()=>openRadar(projectId):undefined} monitor={!mobile&&<WorkspaceMonitor openStatistics={openStatistics} space={space.id} projectId={projectId} cards={filteredCards} appearance={appearance}/>} name={scope==='ALL'?t('allProjects'):projectsById.get(projectId)?.name||t('inspiration')} onArchive={openArchive} onStatistics={openStatistics} onCreate={!mobile&&scope!=='ALL'?()=>goToProps.create('',projectId):undefined}/>} appearance={appearance} topics={{mobileLane:lane,setMobileLane:id=>{returningTopic.current='';setLane(id)},filteredCards:visibleBoardRows}} renderCard={card=>{
            const item=topicsById.get(card.id)!;
            const project=projectsById.get(item.project_id);
            const cardTasks=(tasksByTopic.get(card.id)||[]);
            const ref=workspaceRef(item.id);
            const races=item.races||[],current=races.filter(r=>!r.decision);
            const primary=current.some(r=>!r.commander);
            const start=(commander?:string)=>{
              setRaceSource({...ref,title:item.title,project:workspaceRef(item.project_id).id,
                prompt:commander?'':item.prompt||item.title,commander,
                ...raceDefaults(commander?cardTasks:visible,races,item.orchestrate,commander)});
            };
            const rounds=races.length?raceBoard(cardTasks,races):undefined;
            const visible=rounds?.ordinary??cardTasks;
            return <TopicExecutionCard expansion={raceExpansion.current} rounds={rounds} blockAdd={primary} workerRace={task=>{
              const id=workspaceRef(task.id).id;
              return !current.some(r=>r.commander===id)&&<button className="worker-race" onClick={()=>start(id)}>{t('workerRace')}</button>
            }} topic={item} order={project?.card_extensions} zones={project?.card_extension_zones} api={host} refresh={syncAfterWrite} actions={<TopicActions onRace={primary?undefined:()=>start()} onArchived={()=>setUndoCards(rows=>[...rows.filter(row=>row.id!==card.id),card])} onSources={()=>setSourceTopic(item.id)} topic={item} api={host} refresh={syncAfterWrite} startable={!cardTasks.length||cardTasks.some(task=>task.status==='queued')}/>} key={card.id} title={card.titleKey?t(card.titleKey):card.title}
              projectHeading={(allBoard||(!mobile&&scope==="ALL"))&&<span className="mobile-topic-project">
                <span aria-hidden="true">{project?.icon||<Folder size={16}/>}</span>
                <span title={project?.name||item.project_id}>{project?.name||item.project_id}</span>
              </span>}
              tasks={cardTasks} activeTask={activeTask} snapshotAt={item.snapshot_at??snapshot.snapshot_at}
              onAttention={(task,trigger)=>openTask(card.id,task.id,true,task.attention?.request_id,trigger)} onTask={(task,trigger)=>openTask(card.id,task.id,false,undefined,trigger)} onAdd={()=>{setExecutionHost(workspaceRef(card.id).hostId);setTopic(card.id);edit('task')}}/>;
          }}/>}
        </Activity>
        {/* Hiding an Activity tears down effects, including live terminal sockets. */}
        {selected&&selectedTask&&<SessionPage raceAction={sessionRaceAction()} visible={view==='KANBAN'} sources={<TopicSources topic={selected.id} summary={selected.source_summary} api={host} refresh={refresh}/>} navigation={mobileNavigation} compact={mobile} cachedAttention={nativeMobile?pending.find(p=>p.id===selectedTask.id&&(!attentionRequest||p.requestId===attentionRequest))?.requestTitle:undefined} openVoiceSettings={()=>setView('VOICE_SETTINGS')} key={selectedTask.id} appearance={appearance} topic={{...selected,id:workspaceRef(selected.id).id}}
          project={projectsById.get(selected.project_id)?.name||selected.project_id}
          hostId={executionHost} task={{...selectedTask,id:workspaceRef(selectedTask.id).id,topic_id:workspaceRef(selectedTask.topic_id).id}} attentionVisit={attentionVisit} attentionRequest={attentionRequest} api={sessionApi} refresh={syncAfterWrite}
          readingPositions={sessionReading.current} delegations={<SessionDelegations current={selectedTask} tasks={tasksByTopic.get(selected.id)||[]} openTask={id=>{
            const path=relatedHistory.current.at(-1)===activeTask?relatedHistory.current:[activeTask];
            const index=path.indexOf(id);
            relatedHistory.current=index<0?[...path,id]:path.slice(0,index+1);
            setAttentionRequest(undefined);setAttentionVisit(0);setActiveTask(id);
          }}/>} close={()=>{
            const path=relatedHistory.current;
            if(path.length>1&&path.at(-1)===activeTask){path.pop();setActiveTask(path.at(-1)!)}
            else{
              relatedHistory.current=[];
              sessionMotion(()=>{
                if(mobile&&showBoard){
                  returningTopic.current=selected.id;
                  if(selected.status!=='archived')setLane(boardLane[selected.status]);
                }
                void poll();
                setActiveTask('');
              },'close');
            }
          }}/>}

      </div>
      {mobile&&view==='KANBAN'&&<>
        {!boardProject&&!selectedTask&&<button className="duo-goto-trigger" aria-label={uiText('goTo')} onClick={()=>setGoTo(true)}>
          <Search size={18}/><span>{uiText('goTo')}</span>
        </button>}
        {boardProject&&!selectedTask&&<MobileCreate label={t('newTopic')} onClick={()=>{setExecutionHost(workspaceRef(boardProject.id).hostId);edit('topic')}}/>}
        <MobileDock tab={mobileTab} select={selectMobileTab} count={pending.length} appearance={appearance} settings={()=>setView('GENERAL_SETTINGS')}/>
      </>}
    </div>
    {mobile&&goTo&&<GoTo {...goToProps} compact close={()=>{setGoTo(false);requestAnimationFrame(()=>workspace.current?.querySelector<HTMLButtonElement>('.duo-goto-trigger')?.focus())}}/>}
    {raceSource&&<TopicCreateDialog source={raceSource} initialPrompt={raceSource.prompt} appearance={appearance} api={host} projects={projects} initialProject={raceSource.project} initialHost={raceSource.hostId} close={()=>setRaceSource(undefined)} created={finishTopicCreation}/>}
    {(editor==='topic'||(editor==='task'&&selected))&&<TopicCreateDialog
      destination={editor==='task'&&selected?{id:workspaceRef(selected.id).id,title:selected.title,start:startTask}:undefined}
      paused={view!=='KANBAN'} configure={(hostId,id)=>{
      setSettingsProject(workspaceKey(hostId,id));setView('PROJECT_AGENT');
    }} initialPrompt={input} appearance={appearance} api={host} projects={projects} initialProject={editor==='task'&&selected?workspaceRef(selected.project_id).id:createProject??workspaceRef(scope==='ALL'?space.inspiration_id:projectId).id} initialHost={executionHost} close={()=>setEditor('')} created={finishTopicCreation}/>}
    {editor==='space'&&<WorkspaceEditor appearance={appearance} close={()=>setEditor('')}
      openSpace={created=>{applySpace(created);select(created.id)}}/>}
  </div>;
}
