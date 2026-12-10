import {TopicSources,TopicSourcesDialog,type SourceSummary} from '../topics/TopicSources';
import {rememberPosition,restorePosition,savedPosition,type ReadingPosition} from '../../api/mobileReadingPosition';
import {nativeMobile} from '../../api/mobileHost';
import {projectSnapshot,readWorkspace,saveWorkspace,scopedKey} from '../../api/mobileCache';
import {GoTo,type Destination} from '../navigation/GoTo';
import {TopicActions,TopicArchive,BoardContext,ArchiveReceipt} from '../topics/TopicActions';
import {CreationAttachments,useCreationAttachments} from '../topics/CreationAttachments';
import {RadarPage} from '../projects/RadarPage';
import {workspaceKey,workspaceRef} from '../../api/workspaceSnapshot';
import {TopicExecutionCard,type ExecutionMetrics,type ExecutionTask,type ExecutionDevice} from '../topics/TopicExecutionCard';
import {SessionMessaging} from '../session/SessionMessaging';
import {Modal} from '../../ui/Modal';
import React,{Activity,useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react';
import {WorkspaceSettings} from '../settings/WorkspaceSettings';
import {Settings2,Layers,X,Search,Unplug,RefreshCw} from 'lucide-react';
import {sessionMotion} from '../../ui/sessionMotion';
import {SessionDelegations} from '../session/SessionDelegations';
import {SessionPage} from '../session/SessionPage';
import type {SessionTask} from '../session/transcript';
import {AgentPicker,type AgentSelection} from '../topics/AgentPicker';
import {TopicCreateDialog,titleFromPrompt,type CreatedTopic,type TopicProject} from '../topics/TopicCreateDialog';
import {TopicBoard} from '../topics/TopicBoard';
import {boardStage,type Topic as BoardCard} from '../topics/topic';
import type {SessionRequestData} from '../session/SessionRequest';
import {TokenStatistics} from '../monitor/TokenStatistics';
import {WorkspaceMonitor,type PendingTask} from '../monitor/WorkspaceMonitor';
import {EmojiPicker} from '../projects/EmojiPicker';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {useAppearance} from '../../useAppearance';
import {ProjectNavigation} from '../projects/ProjectNavigation';
import type {NamedProject} from '../projects/project';
import {workspaceApi} from '../../api/workspace';
import {newId} from '../../ui/newId';
import type {Agent} from '../projects/ProjectSetup';
import {MobileAttention,MobileCreate,MobileDock,MobileNavigation,MobileProjects,MobileWorkspaceHeader,useMobileLayout,type MobilePending,type MobileTab} from './MobileWorkspace';

type Named={id:string;name:string};
type Space=Named & {icon?:string;inspiration_id:string; feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Task=ExecutionTask;
type Snapshot={requests?: (SessionRequestData & {task_id:string;status:string})[];unavailable?:{host_id:string;name:string;state:string}[];snapshot_at?:number;projects:TopicProject[];topics:{source_summary?:SourceSummary;id:string;project_id:string;title:string;status:TopicStatus;hostId?:string;snapshot_at?:number;timing?:ExecutionMetrics['timing'];usage?:ExecutionMetrics['usage'];device?:ExecutionDevice}[];tasks:Task[]};
declare global { interface Window {calaSpaces?: <T>(action:string,args?:unknown)=>Promise<T>} }
function host<T>(op:string,args?:unknown){return workspaceApi<T>(op,args);}
type TopicStatus='working'|'needs_you'|'done'|'archived';
function approvalTitle(detail:unknown){
  if(!detail||typeof detail!=='object')return;
  const {reason,toolCall,tool_name,command}=detail as {reason?:string;toolCall?:{title?:string};tool_name?:string;command?:string};
  return [reason,toolCall?.title,tool_name,command].find(value=>typeof value==='string'&&value);
}
const boardLane={working:'EXECUTING',needs_you:'HITL',done:'SHIPPED'} as const;

function WorkspaceConnection({error,loading,retry}:{error:string;loading:boolean;retry:()=>void}){
  const {darkMode,locale}=useAppearance();
  const zh=locale==='zh-CN';
  const title=loading?(zh?'正在连接工作区':'Connecting to workspace'):(zh?'暂时无法连接工作区':'Workspace unavailable');
  return <main className="workspace-app connection-screen" data-theme={darkMode?'dark':'light'}>
    <section className="connection-panel" aria-labelledby="connection-title" aria-busy={loading}>
      <div className="connection-symbol" aria-hidden="true">{loading?<RefreshCw size={26}/>:<Unplug size={26}/>}</div>
      <span className="connection-brand">Cala</span>
      <h1 id="connection-title" role="status">{title}</h1>
      {!loading&&<p>{zh?'连接未能完成，请重试。':'The connection could not be completed. Try again.'}</p>}
      {error&&<>
        <button className="connection-retry" disabled={loading} onClick={retry}><RefreshCw size={15}/>{loading?(zh?'正在连接…':'Connecting…'):(zh?'重新连接':'Reconnect')}</button>
        <details className="connection-details"><summary>{zh?'错误详情':'Error details'}</summary><pre>{error}</pre></details>
      </>}
    </section>
  </main>;
}

export function SpaceWorkspace(){
  const [spaces,setSpaces]=useState<Space[]>([]);
  const [active,setActive]=useState(()=>localStorage.getItem(scopedKey('cala.activeSpace'))||'personal');
  const [error,setError]=useState('');
  const [loading,setLoading]=useState(true);
  async function load(){
    setLoading(true);
    const scope=nativeMobile?.scope;
    try {const list=await host<Space[]>('spaces');setSpaces(list);setError('');
      if(scope)void saveWorkspace('spaces',list.map(({id,name,icon,inspiration_id})=>({id,name,icon,inspiration_id})),scope).catch(()=>{});
    }
    catch(e){setError(String(e));}
    finally{setLoading(false);}
  }
  useEffect(()=>{let mounted=true;
    if(nativeMobile?.scope)void readWorkspace<Space[]>('spaces').then(cached=>{if(mounted&&cached)setSpaces(current=>current.length?current:cached)}).catch(()=>{});
    void load();return ()=>{mounted=false}
  },[]);
  function select(id:string){localStorage.setItem(scopedKey('cala.activeSpace'),id);setActive(id);}
  const space=spaces.find(s=>s.id===active)||spaces[0];
  if(!space)return <WorkspaceConnection error={error} loading={loading} retry={load}/>;
  return <SessionMessaging api={host}><Board key={space.id} {...{space,spaces,select}} reload={load}/></SessionMessaging>;
}

function Board({space,spaces,select,reload}:{space:Space;spaces:Space[];select:(id:string)=>void;reload:()=>Promise<void>}){
  const appearance=useAppearance();
  const {t}=appearance;
  const [settingsProject,setSettingsProject]=useState('');
  const [goTo,setGoTo]=useState(false);
  const [locationVisit,setLocationVisit]=useState<{id:string}>();
  const located=locationVisit?.id;
  const [createProject,setCreateProject]=useState<string>();
  const {mobile,ref:workspace}=useMobileLayout();
  const routeKey=scopedKey('route.'+space.id);
  const [route]=useState(()=>nativeMobile?.scope?JSON.parse(localStorage.getItem(routeKey)||'{}'):{});
  const [sourceTopic,setSourceTopic]=useState<string|null>(null);
  const [scope,setScope]=useState(route.scope||'ALL'),[view,setView]=useState('KANBAN'),[expanded,setExpanded]=useState(true);
  const [mobileTab,setMobileTab]=useState<MobileTab>(route.mobileTab||'attention');
  const [mobileProject,setMobileProject]=useState(route.mobileProject||'');
  const [telemetry,setTelemetry]=useState<{total_tokens:number|null;complete:boolean;output_tokens_per_second:number|null}>();
  const [lastSync,setLastSync]=useState<number>();
  const [snapshot,setSnapshot]=useState<Snapshot>(),[error,setError]=useState('');
  const [editor,setEditor]=useState(''),[input,setInput]=useState(''),[busy,setBusy]=useState(false);
  const [icon,setIcon]=useState('🏝️');
  const [taskAgent,setTaskAgent]=useState<AgentSelection>({agent:'codex'});
  const [accounts,setAccounts]=useState<Named[]>([]);
  const [activeTask,setActiveTask]=useState(route.activeTask||'');
  const returnScroll=useRef<{node:HTMLElement;top:number;left:number}[]>([]);
  const returnFocus=useRef<{trigger?:HTMLElement;task?:string}>(null);
  const relatedHistory=useRef<string[]>([]);
  const sessionReading=useRef(new Map<string,ReadingPosition>());
  const quickSubmission=useRef<{project:string;prompt:string;key:string}>(null);
  function rememberWorkspaceScroll(){
    if(activeTask)return;
    returnScroll.current=Array.from(workspace.current?.querySelectorAll<HTMLElement>('.stage-cards,.stage-grid,.cala-mobile-list')||[])
      .map(node=>({node,top:node.scrollTop,left:node.scrollLeft}));
  }
  useLayoutEffect(()=>{
    if(activeTask)return;
    for(const {node,top,left} of returnScroll.current){node.scrollTop=top;node.scrollLeft=left}
    returnScroll.current=[];
    const previous=returnFocus.current;
    returnFocus.current=null;
    if(mobile||!previous)return;
    const frame=requestAnimationFrame(()=>{
      if(previous.trigger?.getClientRects().length){previous.trigger.focus({preventScroll:true});return}
      if(!previous.task)return;
      const task=workspace.current?.querySelector<HTMLButtonElement>('[data-board-task="'+CSS.escape(previous.task)+'"]');
      if(!task){workspace.current?.querySelector<HTMLButtonElement>('.board-overflow-trigger')?.focus({preventScroll:true});return;}
      const card=task.closest('details');
      if(card)card.open=true;
      task.scrollIntoView({block:'nearest',inline:'nearest'});
      task.focus({preventScroll:true});
    });
    return ()=>cancelAnimationFrame(frame);
  },[activeTask]);
  const [attentionVisit,setAttentionVisit]=useState(0);
  const [attentionRequest,setAttentionRequest]=useState<string>();
  const [executionHost,setExecutionHost]=useState('');
  const [topic,setTopic]=useState(route.topic||''),[lane,setLane]=useState(route.lane||'HITL');
  const [defaults,setDefaults]=useState<Record<string,Agent>>(()=>JSON.parse(localStorage.getItem('cala.projectAgents.'+space.id)||'{}'));
  const ready=Boolean(snapshot);
  useLayoutEffect(()=>{
    if(!nativeMobile?.scope||!ready||activeTask)return;
    const nodes=Array.from(workspace.current?.querySelectorAll<HTMLElement>('.cala-mobile-list,.stage-cards')||[]).filter(n=>n.clientHeight);
    const cleanup=nodes.map(node=>{
      const key='scroll.'+space.id+'.'+(node.closest('[data-stage]')?scope+'.'+node.closest<HTMLElement>('[data-stage]')?.dataset.stage:node.className);
      const saved=savedPosition(key);
      if(saved)restorePosition(node,saved);
      let frame=0;
      const save=()=>{cancelAnimationFrame(frame);frame=requestAnimationFrame(()=>rememberPosition(node,key))};
      node.addEventListener('scroll',save,{passive:true});
      return ()=>{node.removeEventListener('scroll',save);cancelAnimationFrame(frame)};
    });
    return ()=>cleanup.forEach(remove=>remove());
  },[ready,space.id,mobile,activeTask,mobileProject,mobileTab,scope,lane]);
  const nav=useRef<HTMLButtonElement>(null),revision=useRef(0);
  useEffect(()=>{
    if(nativeMobile?.scope)localStorage.setItem(routeKey,JSON.stringify({mobileTab,mobileProject,scope,topic,activeTask,lane}));
  },[routeKey,mobileTab,mobileProject,scope,topic,activeTask,lane]);
  useEffect(()=>{let mounted=true;
    if(nativeMobile?.scope)void readWorkspace<Snapshot>('board.'+space.id).then(cached=>{
      if(mounted&&cached){setSnapshot(current=>current||cached);setLastSync(current=>current??cached.snapshot_at)}
    }).catch(()=>{});
    return ()=>{mounted=false};
  },[space.id]);
  async function refresh(){
    const pairing=nativeMobile?.scope;
    const version=++revision.current;
    const snap=await host<Snapshot>('snapshot',{id:space.id});
    if(version===revision.current){
      setSnapshot(snap);setLastSync(Date.now());
      if(pairing){
        setMobileProject((id:string)=>id&&!snap.projects.some(p=>p.id===id)?'':id);
        setActiveTask((id:string)=>id&&!snap.tasks.some(t=>t.id===id)?'':id);
      }
      if(pairing)void saveWorkspace('board.'+space.id,projectSnapshot(snap),pairing).catch(()=>{});
    }
    if(mobile)return;
    const start=new Date();start.setHours(0,0,0,0);const end=new Date(start);end.setDate(end.getDate()+1);
    const project=scope==='ALL'?undefined:workspaceRef(scope==='INSPIRATION'?space.inspiration_id:scope);
    const reading=await host<{total_tokens:number|null;complete:boolean;output_tokens_per_second:number|null}>('workspaceMonitor',{space:space.id,executor:project?.hostId,project_id:project?.id,from_ms:start.getTime(),to_ms:end.getTime()});
    if(version===revision.current)setTelemetry(reading);
  }
  const pollError=useRef('');
  useEffect(()=>{
    let stopped=false,running=false,delay=3500,timer:ReturnType<typeof setTimeout>;
    async function poll(){
      clearTimeout(timer);
      if(stopped||running||document.hidden)return;
      running=true;
      try{await refresh();if(!stopped)setError(current=>current===pollError.current?'':current);delay=3500}
      catch(e){if(!stopped){pollError.current=String(e);setError(pollError.current)}delay=Math.min(30000,delay*2)}
      finally{running=false;if(!stopped)timer=setTimeout(poll,delay)}
    }
    void poll();document.addEventListener('visibilitychange',poll);window.addEventListener('online',poll);
    return ()=>{stopped=true;revision.current++;clearTimeout(timer);document.removeEventListener('visibilitychange',poll);window.removeEventListener('online',poll)};

  },[space.id,scope,mobile]);
  const creationAttachments=useCreationAttachments(host,executionHost);
  const [creatingStage,setCreatingStage]=useState('');
  const taskSubmission=useRef<{body:string;key:string}>(null);
  function edit(mode:string,value=''){if(mode==='topic'||mode==='task')rememberWorkspaceScroll();taskSubmission.current=null;setCreateProject(undefined);setInput(value);creationAttachments.setFiles([]);setIcon('🏝️');setError('');setEditor(mode);}
  async function submit(e:React.FormEvent<HTMLFormElement>){
    e.preventDefault();if(busy)return;
    const name=input.trim();
    setBusy(true);setError('');
    try{
      if(editor==='space'){
        const created=await host<Space>('createSpace',{name,icon});await reload();select(created.id);
      }else if(editor==='task'){
        setCreatingStage(creationAttachments.files.length?'upload':'create');
        const attachments=await creationAttachments.upload();setCreatingStage('create');
        const payload={attachments,hostId:executionHost,topic_id:workspaceRef(topic).id,title:Array.from(name.split('\n')[0]).slice(0,64).join(''),prompt:name,...taskAgent};
        const body=JSON.stringify(payload);
        if(taskSubmission.current?.body!==body)taskSubmission.current={body,key:newId()};
        const created=await host<SessionTask>('task',{...payload,idempotencyKey:taskSubmission.current.key});
        const createdKey=workspaceKey(executionHost,created.id);
        setSnapshot(current=>current&&({...current,tasks:[...current.tasks.filter(task=>task.id!==createdKey),{...created,id:createdKey,topic_id:topic}]}));
        setEditor('');setActiveTask(createdKey);
        await host('run',{id:created.id,hostId:executionHost});
        void refresh().catch(e=>setError(String(e)));
      }
      setEditor('');
    }catch(e){setError(String(e));}finally{setBusy(false);setCreatingStage('');}
  }
  const projects=snapshot?.projects||[],topics=snapshot?.topics||[],tasks=snapshot?.tasks||[];
  const tasksByTopic=new Map<string,ExecutionTask[]>();
  for(const task of tasks){
    const group=tasksByTopic.get(task.topic_id);
    if(group)group.push(task);
    else tasksByTopic.set(task.topic_id,[task]);
  }
  const sessionApi=useCallback(<T,>(op:string,args?:unknown)=>host<T>(op,{...(args as object),hostId:executionHost}),[executionHost]);
  const selected=topics.find(t=>t.id===topic);
  const selectedTask=selected?(tasksByTopic.get(selected.id)||[]).find(k=>k.id===activeTask):undefined;
  function openTask(topicId:string,taskId:string,attention=false,requestId?:string,trigger?:HTMLElement){
    relatedHistory.current=[];
    rememberWorkspaceScroll();
    if(trigger)returnFocus.current={trigger,task:taskId};
    else if(!activeTask)returnFocus.current={task:taskId};
    sessionMotion(()=>{
      setTopic(topicId);setExecutionHost(workspaceRef(topicId).hostId);setActiveTask(taskId);
      setAttentionRequest(requestId);setAttentionVisit(n=>attention?n+1:0);
    },'open');
  }
  const projectId=scope==='INSPIRATION'?space.inspiration_id:scope;
  function finishTopicCreation(result:CreatedTopic,hostId:string){
    const project=workspaceKey(hostId,result.topic.project_id),topicId=workspaceKey(hostId,result.topic.id);
    const taskId=workspaceKey(hostId,result.task.id);
    if(project===projectId)rememberWorkspaceScroll();
    else returnScroll.current=[];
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
    void refresh().catch(e=>setError(String(e)));
  }
  async function quickCreate(prompt:string,projectKey:string){
    const project=projects.find(p=>p.id===projectKey);
    if(!project)return;
    const {id,hostId}=workspaceRef(projectKey);
    if(quickSubmission.current?.project!==projectKey||quickSubmission.current.prompt!==prompt)
      quickSubmission.current={project:projectKey,prompt,key:newId()};
    const result=await host<CreatedTopic>('startTopic',{
      hostId,project_id:id,title:titleFromPrompt(prompt),prompt,
      agent:project.default_agent,provider_id:project.default_provider_id??undefined,model:project.default_model??undefined,
      idempotencyKey:quickSubmission.current.key,
    });
    quickSubmission.current=null;
    finishTopicCreation(result,hostId);
  }
  useEffect(()=>{const saved=sessionStorage.getItem('cala.openRemoteProject');if(!saved)return;const {host,project}=JSON.parse(saved);sessionStorage.removeItem('cala.openRemoteProject');showProject(workspaceKey(host,project.id));},[]);
  function showProject(id:string){returnScroll.current=[];returnFocus.current=null;setMobileProject(id);setMobileTab('projects');setScope(id);setTopic('');setActiveTask('');setView(current=>current==='ARCHIVED'||current==='TOKEN_STATISTICS'?current:'KANBAN');}
  async function addProject(p:NamedProject){
    const saved=await host<Named>('project',{
      space_id:space.id,name:p.name,icon:p.icon,workdir:p.workdir,default_agent:p.default_agent,
      default_provider_id:p.default_provider_id,default_model:p.default_model||null,
    });
    await refresh();
    return saved.id;
  }
  const [undoCards,setUndoCards]=useState<BoardCard[]>([]);
  const cards:BoardCard[]=topics.filter(item=>item.status!=='archived').map(item=>({id:item.id,title:item.title,project:item.project_id,column:boardLane[item.status as keyof typeof boardLane],type:'TOPIC',summaryKey:'spaceQueued',timestampKey:'timestamp5',sessions:[]}));
  const topicsById=new Map(topics.map(item=>[item.id,item]));
  const projectsById=new Map(projects.map(item=>[item.id,item]));
  const tasksById=new Map(tasks.map(item=>[item.id,item]));
  const filteredCards=cards.filter(card=>scope==='ALL'||topicsById.get(card.id)?.project_id===projectId);
  const receipts=undoCards.filter(card=>topicsById.get(card.id)?.status==='archived'&&(scope==='ALL'||card.project===projectId));
  const boardRows=new Map([...filteredCards,...receipts].map(card=>[card.id,card]));
  const visibleBoardRows=topics.flatMap(topic=>boardRows.get(topic.id)||[]);
  useEffect(()=>setUndoCards([]),[projectId,scope,view]);
  const snapshotRequests=snapshot?.requests?.filter(request=>request.interaction)||[];
  const needsReply=new Set(snapshotRequests.filter(request=>request.status==='pending').map(request=>request.task_id));
  const pendingRequests:MobilePending[]=snapshotRequests.flatMap(({id,task_id,interaction,status})=>{
    const task=tasksById.get(task_id);
    const item=task&&topicsById.get(task.topic_id);
    if(!task||!item||status!=='pending')return [];
    const kind=interaction.kind==='approval'?'pendingApproval':'pendingInput';
    const requestTitle=interaction.kind==='question'?interaction.questions[0]?.text:
      task.attention?.request_id===id?task.attention?.title:approvalTitle(interaction.detail);
    return [{id:task.id,topicId:item.id,title:task.title,topicTitle:item.title,kind,requestId:id,
      project:projectsById.get(item.project_id)?.name||item.project_id,requestTitle}];
  });
  const pending:MobilePending[]=(mobile?cards:filteredCards).flatMap(card=>{
    const item=topicsById.get(card.id)!;
    return (tasksByTopic.get(item.id)||[])
      .filter(task=>['waiting_for_approval','needs_input','failed','interrupted'].includes(task.status)&&(!mobile||!needsReply.has(task.id)))
      .map(task=>({id:task.id,topicId:item.id,title:task.title,topicTitle:card.titleKey?t(card.titleKey):item.title,
        project:projectsById.get(item.project_id)?.name||item.project_id,requestTitle:task.attention?.title,
        kind:task.status==='waiting_for_approval'?'pendingApproval':task.status==='needs_input'?'pendingInput':'pendingIssue'}));
  });
  const mobilePending=[...pendingRequests,...pending];
  const mobileWorking=mobile?cards.flatMap(card=>{
    const item=topicsById.get(card.id)!;
    return (tasksByTopic.get(item.id)||[]).filter(task=>task.status==='running')
      .map(task=>({id:task.id,topicId:item.id,title:task.title,project:projectsById.get(item.project_id)?.name||item.project_id}));
  }):[];
  const mobileProjects=projects.map(project=>{
    const owned=cards.filter(card=>topicsById.get(card.id)?.project_id===project.id);
    return {...project,attention:owned.filter(card=>boardStage(card.column)==='HITL').length,
      working:owned.filter(card=>boardStage(card.column)==='EXECUTING').length};
  });
  const mobileBoard=mobileTab==='projects'&&mobileProjects.find(project=>project.id===mobileProject);
  function openMobileProject(id:string){
    const project=mobileProjects.find(project=>project.id===id);
    showProject(id);setMobileProject(id);setMobileTab('projects');
    setLane(project?.attention?'HITL':project?.working?'EXECUTING':cards.some(card=>topicsById.get(card.id)?.project_id===id)?'SHIPPED':'HITL');
  }
  function selectMobileTab(tab:MobileTab){setActiveTask('');setMobileTab(tab);setMobileProject('');setView('KANBAN')}
  const mobileNavigation=<MobileNavigation tab={mobileTab} select={selectMobileTab} settings={()=>setView('GENERAL_SETTINGS')} appearance={appearance}/>;
  function openPending(item:PendingTask & {requestId?:string}){
    setView('KANBAN');openTask(item.topicId,item.id,true,item.requestId);
  }
  function openStatistics(){rememberWorkspaceScroll();setView('TOKEN_STATISTICS')}
  function closeStatistics(){setView('KANBAN');requestAnimationFrame(()=>{const trigger=workspace.current?.querySelector<HTMLButtonElement>('button.wm-cell[data-kind=monitorUsage]')||workspace.current?.querySelector<HTMLButtonElement>('.board-overflow-trigger');trigger?.focus({preventScroll:true})})}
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
  const destinations:Destination[]=[
    ...projects.map(p=>({id:p.id,kind:'project' as const,title:p.name,projectId:p.id,context:space.name})),
    ...topics.map(item=>({id:item.id,kind:'topic' as const,title:item.title,projectId:item.project_id,context:projectsById.get(item.project_id)?.name||item.project_id,status:item.status,archived:item.status==='archived'})),
    ...topics.flatMap(parent=>(tasksByTopic.get(parent.id)||[])).flatMap(task=>{const parent=topicsById.get(task.topic_id);return parent?[{id:task.id,kind:'task' as const,title:task.title,topicId:parent.id,projectId:parent.project_id,context:(projectsById.get(parent.project_id)?.name||parent.project_id)+' / '+parent.title,status:task.status,archived:parent.status==='archived'}]:[]})
  ];
  function visit(item:Destination){
    setGoTo(false);setScope(item.projectId);setActiveTask('');setView(item.archived?'ARCHIVED':'KANBAN');
    if(mobile){setMobileTab('projects');setMobileProject(item.projectId)}
    if(item.archived){setLocationVisit({id:item.kind==='task'?item.topicId!:item.id});return}
    if(item.kind==='task'&&!item.archived){openTask(item.topicId!,item.id);return}
    if(item.kind==='topic'&&!item.archived){const found=topicsById.get(item.id);if(found)setLane(boardLane[found.status as keyof typeof boardLane]);setLocationVisit({id:item.id})}
  }
  useLayoutEffect(()=>{
    if(!locationVisit)return;
    const node=document.getElementById((view==='ARCHIVED'?'archive-':'topic-')+locationVisit.id);
    if(!node)return;
    const details=node.querySelector('details');
    if(details)details.open=true;
    node.scrollIntoView({block:'center',behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth'});
    node.focus({preventScroll:true});
  },[locationVisit]);
  const title=t(editor==='space'?'newSpace':editor==='task'?'addTask':'newTopic');
  async function connect(account=space.feishu_account) {
    try {await (window as unknown as {calaFeishu:{connect:(id:string)=>Promise<void>}}).calaFeishu.connect(account);}
    catch(e){setError(String(e));}
  }
  useEffect(()=>{
    const open=()=>{void connect()};
    window.addEventListener('cala-connect-current',open);
    return ()=>window.removeEventListener('cala-connect-current',open);
  },[space.feishu_account]);
  const goToProps={
    space,projects,items:destinations,zh:appearance.locale==='zh-CN',unavailable:Boolean(snapshot?.unavailable?.length),
    open:visit,settings:()=>{setGoTo(false);setView('GENERAL_SETTINGS')},
    create:(query:string,project:string)=>{
      setGoTo(false);edit('topic',query);setCreateProject(project==='ALL'?'':workspaceRef(project).id);
      setExecutionHost(project==='ALL'?'':workspaceRef(project).hostId);
    },
  };
  return <div ref={workspace} data-mobile={mobile} data-session={Boolean(selectedTask&&view==='KANBAN')} data-theme={appearance.darkMode?'dark':'light'} className={'workspace-app space-workspace relative flex flex-col overflow-hidden '+appearance.textMain}>
    {sourceTopic&&<TopicSourcesDialog topic={sourceTopic} api={host} refresh={refresh} zh={appearance.locale==='zh-CN'} close={()=>setSourceTopic(null)}/>}
    <div className="workspace-layout" data-expanded={expanded}>
      {mobile&&view==='KANBAN'&&<MobileWorkspaceHeader navigation={mobileNavigation} appearance={appearance} space={space.id} spaces={spaces} select={select}
        project={mobileBoard||undefined} projects={mobileProjects} openProject={openMobileProject} back={()=>setMobileProject('')}
        settings={()=>setView('GENERAL_SETTINGS')} projectActions={mobileBoard&&<BoardContext name={mobileBoard.name} zh={appearance.locale==='zh-CN'} onArchive={openArchive} onStatistics={openStatistics}/>}/>}
      <ProjectNavigation spaceNavigation={<div className="space-switcher">
        <ChoicePicker label="Space" hideLabel value={space.id} onChange={select}
          items={spaces.map(s=>({value:s.id,label:s.name,icon:s.icon?<span className="space-icon">{s.icon}</span>:<Layers size={17}/>}))}
          action={{label:t('newSpace'),onClick:()=>edit('space')}}/>
        <button aria-label={t('spaceSettings')} title={t('spaceSettings')} onClick={()=>setView('SPACE_SETTINGS')}><Settings2 size={16}/></button>
      </div>} spaceId={space.id} appearance={appearance} cards={topics.filter(t=>t.status!=='archived').map(t=>({project:t.project_id===space.inspiration_id?'INSPIRATION':t.project_id}))}
        activeScope={scope} setActiveScope={showProject} activeView={view} setActiveView={setView} navigationOpen={expanded} drawer={false} iconRail={!expanded}
        collapseButton={nav} onCollapse={()=>setExpanded(!expanded)} onNavigate={()=>{}} defaults={defaults} saveDefault={(id,agent)=>{
          const next={...defaults};if(agent)next[id]=agent;else delete next[id];setDefaults(next);localStorage.setItem('cala.projectAgents.'+space.id,JSON.stringify(next));
        }} openUserSettings={()=>setView('GENERAL_SETTINGS')} openProjectRadar={id=>{setSettingsProject(id==='INSPIRATION'?space.inspiration_id:id);setView('RADAR')}} openProjectSettings={id=>{setSettingsProject(id==='INSPIRATION'?space.inspiration_id:id);setView('PROJECT_SETTINGS')}} projects={projects.filter(p=>p.id!==space.inspiration_id).map(p=>({...p,icon:p.icon||'📁'}))} addProject={addProject}/>
      <div className="workspace-toolbar relative z-20"><header className="liquid-pane workspace-header h-12 px-4 flex items-center gap-3">
        {!mobile&&<GoTo {...goToProps} expanded={goTo} initialProject={scope==='ALL'?'ALL':projectId}
          onExpand={()=>setGoTo(true)} close={()=>setGoTo(false)} start={quickCreate}/>}
        <WorkspaceMonitor openStatistics={openStatistics} telemetry={telemetry} cards={filteredCards} appearance={appearance} pending={pending} openPending={openPending}/>
      </header></div>
      <div className="workspace-body relative z-10 flex overflow-hidden" data-project-board={Boolean(mobileBoard)}>
        {error&&!editor&&<p role="status">{nativeMobile&&error===pollError.current&&lastSync?(appearance.locale==='zh-CN'?'主机离线 · 上次同步 ':'Host offline · Last synced ')+new Date(lastSync).toLocaleString():error}</p>}{snapshot?.unavailable?.map(peer=><div className="workspace-host-notice" role="status" key={peer.host_id}>{peer.name} · {peer.state}</div>)}
        {view==='RADAR'&&<div className="workspace-radar"><button className="settings-button" onClick={()=>setView('KANBAN')}>{appearance.locale==='zh-CN'?'返回看板':'Back to board'}</button>{projects.filter(p=>p.id===settingsProject).map(p=><RadarPage key={p.id} api={host} hostId={workspaceRef(p.id).hostId} project={{...p,id:workspaceRef(p.id).id}} zh={appearance.locale==='zh-CN'} allowedFeishuIds={space.feishu_connections} openSettings={()=>setView('PROJECT_RADAR')} openTopic={async id=>{await refresh();setScope(settingsProject);setView('KANBAN');setTopic(workspaceKey(workspaceRef(settingsProject).hostId,id));setActiveTask('')}}/>)}</div>}{view==='TOKEN_STATISTICS'&&<TokenStatistics api={host} space={space.id} scope={scope==='ALL'?'ALL':projectId} projects={projects.map(p=>({...p,deviceName:(p as TopicProject & {deviceName?:string}).deviceName||topics.find(topic=>topic.project_id===p.id)?.device?.name}))} onScope={id=>setScope(id===space.inspiration_id?'INSPIRATION':id)} back={closeStatistics} zh={appearance.locale==='zh-CN'}/>}{view!=='KANBAN'&&view!=='RADAR'&&view!=='ARCHIVED'&&view!=='TOKEN_STATISTICS'&&<WorkspaceSettings openRemoteProject={async(hostId,project)=>{await refresh();showProject(workspaceKey(hostId,project.id))}} compact={mobile} voiceBack={selectedTask?()=>setView('KANBAN'):undefined} projects={projects} openProject={id=>{setSettingsProject(id);setView('PROJECT_SETTINGS')}} view={view} setView={setView} appearance={appearance} api={host} space={space} reload={reload} project={(()=>{const p=projects.find(p=>p.id===settingsProject);return p?{...p,id:workspaceRef(p.id).id}:undefined})()} hostId={workspaceRef(settingsProject).hostId} refresh={refresh} connectFeishu={async id=>{await (window as any).calaFeishu.connect(id)}} openTopic={async id=>{await refresh();setScope(settingsProject);setView('KANBAN');setTopic(workspaceKey(workspaceRef(settingsProject).hostId,id));setActiveTask('')}} back={()=>setView('KANBAN')}/>}{view==='ARCHIVED'&&<TopicArchive key={scope} topics={topics.filter(item=>item.status==='archived'&&(scope==='ALL'||item.project_id===projectId))} projects={projects} name={scope==='ALL'?t('allProjects'):projects.find(p=>p.id===projectId)?.name||t('inspiration')} all={scope==='ALL'} api={host} refresh={refresh} zh={appearance.locale==='zh-CN'} back={()=>setView('KANBAN')}/>}<Activity mode={view==='KANBAN'?'visible':'hidden'}>
          <MobileAttention items={mobilePending} open={openPending} working={mobileWorking} openWorking={(item)=>openTask(item.topicId,item.id)}
            appearance={appearance} hidden={!mobile||mobileTab!=='attention'} loading={!snapshot}/>
          <MobileProjects projects={mobileProjects} open={openMobileProject} appearance={appearance} hidden={!mobile||mobileTab!=='projects'||Boolean(mobileBoard)} loading={!snapshot}/>
        {!snapshot?(mobile?null:<p>{t('spaceLoading')}</p>):
          <TopicBoard receipts={new Map(receipts.map(card=>[card.id,<ArchiveReceipt key={card.id} title={card.title||''} zh={appearance.locale==='zh-CN'} restore={async()=>{
            const ref=workspaceRef(card.id);
            await host('archiveTopic',{id:ref.id,hostId:ref.hostId,archived:false});
            await refresh();
            requestAnimationFrame(()=>document.getElementById('topic-'+card.id)?.focus({preventScroll:true}));
          }} dismiss={()=>setUndoCards(rows=>rows.filter(row=>row.id!==card.id))}/>]))} inert={mobile&&Boolean(selectedTask)} compact={mobile} header={<BoardContext name={scope==='ALL'?t('allProjects'):projects.find(p=>p.id===projectId)?.name||t('inspiration')} zh={appearance.locale==='zh-CN'} onArchive={openArchive} onStatistics={openStatistics} onCreate={!mobile&&scope!=='ALL'?()=>goToProps.create('',projectId):undefined}/>} appearance={appearance} topics={{mobileLane:lane,setMobileLane:setLane,filteredCards:visibleBoardRows}} renderCard={card=>{
            const item=topicsById.get(card.id)!;
            const project=projectsById.get(item.project_id);
            const cardTasks=(tasksByTopic.get(card.id)||[]);
            return <div key={item.id} data-reading-id={item.id} id={'topic-'+item.id} tabIndex={-1} className={located===item.id?'goto-located':undefined}><TopicExecutionCard sources={<TopicSources topic={item.id} summary={item.source_summary} api={host} refresh={refresh} zh={appearance.locale==='zh-CN'}/>} actions={<TopicActions onArchived={()=>setUndoCards(rows=>[...rows.filter(row=>row.id!==card.id),card])} onSources={()=>setSourceTopic(item.id)} topic={item} api={host} refresh={refresh} zh={appearance.locale==='zh-CN'} startable={!cardTasks.length||cardTasks.some(task=>task.status==='queued')}/>} key={card.id} title={card.titleKey?t(card.titleKey):card.title} project={project?.name||item.project_id}
              device={item.device||{name:executionHost||(appearance.locale==='zh-CN'?'本机':'This device')}} metrics={item}
              tasks={cardTasks} activeTask={activeTask} zh={appearance.locale==='zh-CN'} snapshotAt={item.snapshot_at??snapshot.snapshot_at}
              onAttention={(task,trigger)=>openTask(card.id,task.id,true,task.attention?.request_id,trigger)} onTask={(task,trigger)=>openTask(card.id,task.id,false,undefined,trigger)} onAdd={()=>{setExecutionHost(workspaceRef(card.id).hostId);setTopic(card.id);setTaskAgent({agent:project?.default_agent||'codex',provider_id:project?.default_provider_id||undefined,model:project?.default_model||undefined});edit('task')}}/></div>;
          }}/>}
        {selected&&selectedTask&&<SessionPage sources={<TopicSources topic={selected.id} summary={selected.source_summary} api={host} refresh={refresh} zh={appearance.locale==='zh-CN'}/>} navigation={mobileNavigation} compact={mobile} cachedAttention={nativeMobile?pendingRequests.find(p=>p.id===selectedTask.id&&(!attentionRequest||p.requestId===attentionRequest))?.requestTitle:undefined} openVoiceSettings={()=>setView('VOICE_SETTINGS')} key={selectedTask.id} appearance={appearance} topic={{...selected,id:workspaceRef(selected.id).id}}
          project={projects.find(p=>p.id===selected.project_id)?.name||selected.project_id}
          hostId={executionHost} task={{...selectedTask,id:workspaceRef(selectedTask.id).id,topic_id:workspaceRef(selectedTask.topic_id).id}} attentionVisit={attentionVisit} attentionRequest={attentionRequest} api={sessionApi} refresh={refresh}
          readingPositions={sessionReading.current} delegations={<SessionDelegations current={selectedTask} tasks={tasksByTopic.get(selected.id)||[]} zh={appearance.locale==='zh-CN'} openTask={id=>{
            const path=relatedHistory.current.at(-1)===activeTask?relatedHistory.current:[activeTask];
            const index=path.indexOf(id);
            relatedHistory.current=index<0?[...path,id]:path.slice(0,index+1);
            setAttentionRequest(undefined);setAttentionVisit(0);setActiveTask(id);
          }}/>} close={()=>{
            const path=relatedHistory.current;
            if(path.length>1&&path.at(-1)===activeTask){path.pop();setActiveTask(path.at(-1)!)}
            else{relatedHistory.current=[];sessionMotion(()=>setActiveTask(''),'close')}
          }}/>}</Activity>

      </div>
      {mobile&&view==='KANBAN'&&<>
        {!mobileBoard&&!selectedTask&&<button className="duo-goto-trigger" onClick={()=>setGoTo(true)}><Search size={18}/>Go To…</button>}
        {mobileBoard&&!selectedTask&&<MobileCreate label={t('newTopic')} onClick={()=>{setExecutionHost(workspaceRef(mobileBoard.id).hostId);edit('topic')}}/>}
        <MobileDock tab={mobileTab} select={selectMobileTab} count={mobilePending.length} appearance={appearance} settings={()=>setView('GENERAL_SETTINGS')}/>
      </>}
    </div>
    {mobile&&goTo&&<GoTo {...goToProps} compact close={()=>{setGoTo(false);requestAnimationFrame(()=>workspace.current?.querySelector<HTMLButtonElement>('.duo-goto-trigger')?.focus())}}/>}
    {editor==='topic'&&<TopicCreateDialog initialPrompt={input} appearance={appearance} api={host} projects={projects.filter(p=>workspaceRef(p.id).hostId===executionHost).map(p=>({...p,id:workspaceRef(p.id).id}))} initialProject={createProject??workspaceRef(scope==='ALL'?space.inspiration_id:projectId).id} initialHost={executionHost} close={()=>setEditor('')} created={finishTopicCreation}/>}
    {editor&&editor!=='topic'&&<Modal className="project-editor project-sheet space-editor" onClose={()=>{if(!busy)setEditor('')}} aria-labelledby="space-editor">
      <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="space-editor">{title}</h1><button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} disabled={busy} onClick={()=>setEditor('')}><X size={16}/></button></header><div className="project-fields">
        {editor==='space'?<div className="editor-row"><EmojiPicker value={icon} onChange={setIcon} locale={appearance.locale} t={t} label={t('chooseIcon',{name:input||title})}/><input required aria-label={t('spaceName')} placeholder={t('spaceName')} value={input} onChange={e=>setInput(e.target.value)}/></div>:<><textarea className="topic-intent" aria-label={t('taskPrompt')} placeholder={t('taskPrompt')} required autoFocus value={input} onChange={e=>setInput(e.target.value)}/><CreationAttachments files={creationAttachments.files} onChange={creationAttachments.setFiles} zh={appearance.locale==='zh-CN'} disabled={busy}/><div className="topic-execution"><AgentPicker value={taskAgent} onChange={setTaskAgent} api={host} hostId={executionHost} locale={appearance.locale}/></div></>}
        {error&&<p role="alert">{error}</p>}</div><footer><button type="button" disabled={busy} onClick={()=>setEditor('')}>{t('cancelEdit')}</button><button className="settings-primary" disabled={busy||!input.trim()}>{busy?(creatingStage==='upload'?(appearance.locale==='zh-CN'?'上传附件…':'Uploading…'):(appearance.locale==='zh-CN'?'创建中…':'Creating…')):t('createSpaceItem')}</button></footer>
      </form></Modal>}
  </div>;
}
