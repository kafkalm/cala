import {capturePosition,rememberPosition,restorePosition,savedPosition,type ReadingPosition} from '../../api/mobileReadingPosition';
import {mobileHistory,scopedKey,readWorkspace,saveWorkspace} from '../../api/mobileCache';
import {mobileHostPage,nativeMobile} from '../../api/mobileHost';
import {readTaskEvents,cachedTaskEvents} from './eventCache';
import {Menu} from '@base-ui/react/menu';
import {ContextWindow} from './ContextWindow';
import {VoiceInput} from './VoiceInput';
import type {SessionReply} from './transcript';
import {SessionDelegations} from './SessionDelegations';
import {useSendMode,useSessionQueue} from './SessionMessaging';
import {SessionConfiguration} from './SessionConfiguration';
import {SessionRequest,type SessionRequestData} from './SessionRequest';
import {PREVIEW_SESSION_ID,previewQuestion,previewSessionEntries} from './previewSession';
import React,{useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {ChevronLeft,Ellipsis,Folder,Paperclip,FileText,X,PanelRight,PanelRightClose,ListPlus,CornerUpRight,ArrowUp,ChevronDown,Square,Terminal,Maximize2,Minimize2} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {Topic} from '../topics/topic';
import type {ExecutionTask} from '../topics/TopicExecutionCard';
import {SessionReceipt,SessionTranscript,type FileContent} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionTools} from './SessionTools';
import {sessionMotion} from '../../ui/sessionMotion';
import {receiptText,transcript,type SessionTask,type SessionEvent,type ChatEntry} from './transcript';

const demoTaskNames = {
  TRIAGE_AGENT:'chatTaskTriage', ARCHITECT_SIM:'chatTaskArchitecture', COST_MODELER:'chatTaskCost',
  PROTO_AGENT:'chatTaskPrototype', API_CORE:'chatTaskApi', DB_MIGRATION:'chatTaskDatabase',
  UNIT_TESTS:'chatTaskTests', INFRA_GUARD:'chatTaskBudget', LOAD_BALANCER:'chatTaskCapacity', CORE_BUILDER:'chatTaskDiff',
} as const;

export function sessionTasks(topic:{id:string;presentation?:Topic},tasks:ExecutionTask[],t:Appearance['t']):ExecutionTask[]{
  return topic.presentation?[...topic.presentation.sessions.map(s=>({id:topic.id+'-'+s.id,topic_id:topic.id,title:s.name in demoTaskNames?t(demoTaskNames[s.name as keyof typeof demoTaskNames]):s.name.replaceAll('_',' '),status:s.status==='BLOCKED'?'needs_input':s.status==='DONE'?'completed':'running',timing:s.timing,usage:s.usage,attention:s.attention,session:{agent:s.agent||'codex',model:s.model,reasoning_effort:s.reasoning_effort}})),...tasks]:tasks;
}
type RequestRow={request:SessionRequestData;pending:boolean;receipt?:ChatEntry};
interface Props {sources?:React.ReactNode;cachedAttention?:string;navigation?:React.ReactNode;compact?:boolean;openVoiceSettings:()=>void;openTask?:(id:string)=>void;hostId?:string;attentionVisit?:number;attentionRequest?:string; readingPositions:Map<string,ReadingPosition>; appearance:Appearance; topic:{id:string;title:string;presentation?:Topic}; project:string; task:SessionTask; api:<T>(op:string,args?:unknown)=>Promise<T>; refresh:()=>Promise<void>; close:()=>void}
export function SessionPage({sources,navigation,compact,cachedAttention,openVoiceSettings,appearance,topic,project,task,api,refresh,close,openTask,attentionVisit=0,attentionRequest,hostId='',readingPositions}:Props){
  const {t}=appearance, demo=topic.presentation;
  const [sendMode]=useSendMode(),queue=useSessionQueue();
  const queued=queue.messages.filter(m=>m.task===task.id&&m.hostId===hostId);
  const [contextRevision,setContextRevision]=useState(0);
  const contextCompacted=useCallback(()=>{setContextUsage(null);setContextRevision(n=>n+1)},[]);
  const [contextUsage,setContextUsage]=useState<SessionTask['session']['context_usage']>(null);
  useEffect(()=>{let active=true;setContextUsage(null);const read=()=>api<SessionTask>('getTask',{id:task.id}).then(r=>{if(active)setContextUsage(r.session.context_usage)}).catch(()=>{if(active)setContextUsage(null)});void read();const timer=window.calaSpaces?setInterval(read,10000):undefined;return()=>{active=false;clearInterval(timer)}},[api,task.id,contextRevision]);
  const [verified,setVerified]=useState(!mobileHostPage);
  const [canSteer,setCanSteer]=useState<boolean>();
  useEffect(()=>{let active=true;setCanSteer(undefined);if(!verified)return;api<{agents:{id:string;capabilities:{steer:boolean}}[]}>('agents').then(r=>{if(active)setCanSteer(r.agents.find(p=>p.id===task.session.agent)?.capabilities.steer===true)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[task.session.agent,verified]);
  const walkthrough=!window.calaSpaces&&topic.id===PREVIEW_SESSION_ID;
  const topicName=demo?.titleKey?t(demo.titleKey):topic.title;
  const [expanded,setExpanded]=useState(false);
  const [toolsOpen,setToolsOpen]=useState(false);
  const attachmentInput=useRef<HTMLInputElement>(null);
  const attachmentKey=scopedKey('attachments.'+task.id);
  const [attachments,setAttachments]=useState<{name:string;id?:string;file?:File}[]>(()=>nativeMobile?.scope?JSON.parse(localStorage.getItem(attachmentKey)||'[]'):[]);
  useEffect(()=>{if(nativeMobile?.scope)localStorage.setItem(attachmentKey,JSON.stringify(attachments.map(({name,id})=>({name,id}))))},[attachmentKey,attachments]);
  const missingAttachments=attachments.some(item=>!item.id&&!item.file);
  function attach(files:FileList|null){
    if(!files)return;const next=Array.from(files);
    const retained=attachments.filter(item=>item.id||item.file||!next.some(file=>file.name===item.name));
    if(retained.length+next.length>8||next.some(f=>f.size>8*1024*1024)){setError(appearance.locale==='zh-CN'?'最多 8 个附件，每个不超过 8 MiB。':'Up to 8 attachments, 8 MiB each.');return}
    setError('');setAttachments([...retained,...next.map(file=>({name:file.name,file}))]);
  }
  const resizeReading=useRef<ReadingPosition>(undefined);
  function resizeSession(update:()=>void){
    if(!compact&&scroller.current)resizeReading.current=capturePosition(scroller.current,stick.current);
    sessionMotion(update,'resize');
  }
  const hideTools=()=>resizeSession(()=>setToolsOpen(false));
  const [artifact,setArtifact]=useState<SessionArtifact>();
  const apiRef=useRef(api);apiRef.current=api;
  const loadFile=useCallback((path:string)=>apiRef.current<FileContent>('sessionFile',{id:task.id,path}),[task.id]);
  async function openArtifact(value:SessionArtifact){
    try{
      if(value.path&&!value.src&&value.text===undefined&&value.kind!=='diff'){
        const file=await loadFile(value.path);value={...value,...file,kind:file.mime.startsWith('image/')?'image':file.mime.includes('markdown')?'markdown':file.mime.includes('application/pdf')?'pdf':'file'};
      }else if(value.kind==='file'&&/\.md$/i.test(value.name))value={...value,kind:'markdown'};
      resizeSession(()=>{setArtifact({...value});setExpanded(true);setToolsOpen(true)});
    }catch(e){setError(String(e))}
  }
  const contentProps={zh:appearance.locale==='zh-CN',open:openArtifact,loadFile};
  const [split,setSplit]=useState(compact?58:42),[dragging,setDragging]=useState(false);
  const splitArea=useRef<HTMLDivElement>(null);
  const dragStart=useRef({x:0,split:42});
  const resize=(value:number)=>setSplit(Math.min(65,Math.max(30,value)));
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  const [events,setEvents]=useState<SessionEvent[]>([]);
  const [requestRows,setRequestRows]=useState<RequestRow[]>([]);
  const requests=useMemo(()=>requestRows.filter(row=>row.pending).map(row=>row.request),[requestRows]);
  function setRequests(incoming:SessionRequestData[]){
    setRequestRows(previous=>{
      const next=new Map(incoming.map(request=>[request.id,request]));
      const rows=previous.map(row=>{
        const request=next.get(row.request.id);
        next.delete(row.request.id);
        return row.receipt||!request?{...row,pending:false}:{request,pending:true};
      });
      return [...rows,...Array.from(next.values(),request=>({request,pending:true}))];
    });
  }
  const [local,setLocal]=useState<Record<string,ChatEntry[]>>(()=>window.calaSpaces?{}:JSON.parse(localStorage.getItem('cala.preview.chat.'+topic.id)||'{}'));
  const [decisions,setDecisions]=useState<Record<string,SessionReply|null>>(()=>window.calaSpaces?{}:JSON.parse(localStorage.getItem('cala.preview.replies.'+topic.id)||'{}'));
  async function decide(reply:SessionReply|null){setBusy(true);try{await api('reviewDemoTask',{topic:topic.id,id:task.id,reply});const next={...decisions,[task.id]:reply};setDecisions(next);localStorage.setItem('cala.preview.replies.'+topic.id,JSON.stringify(next));await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  const draftKey=scopedKey('cala.session.draft.'+(window.calaSpaces?'host.':'preview.')+(hostId?hostId+'.':'')+task.id);
  const deliveryKey=scopedKey('delivery.'+task.id);
  const samePairing=()=>deliveryKey===scopedKey('delivery.'+task.id);
  const [unconfirmed,setUnconfirmed]=useState(()=>Boolean(mobileHostPage&&localStorage.getItem(deliveryKey)));
  function recordDelivery(pending:boolean){
    if(!mobileHostPage||!samePairing())return;
    if(pending)localStorage.setItem(deliveryKey,'pending');else localStorage.removeItem(deliveryKey);
    setUnconfirmed(pending);
  }
  const [drafts,setDrafts]=useState<Record<string,string>>({});
  const draft=drafts[draftKey] ?? localStorage.getItem(draftKey) ?? '';
  function setDraft(value:string){setDrafts(old=>({...old,[draftKey]:value}));try{if(value)localStorage.setItem(draftKey,value);else localStorage.removeItem(draftKey)}catch{setError('草稿未能保存到本机')}}
  const page=useRef<HTMLElement>(null),scroller=useRef<HTMLDivElement>(null),stick=useRef(true),composer=useRef<HTMLTextAreaElement>(null);
  const compositionEnd=useRef(-Infinity);
  const [hasEarlier,setHasEarlier]=useState(false);
  const detail=useRef<(id:number)=>Promise<void>>(async()=>{});
  const [hasLater,setHasLater]=useState(false);
  const later=useRef<()=>Promise<void>>(async()=>{});
  const earlier=useRef<()=>Promise<void>>(async()=>{});
  const positionKey='reading.'+task.id;
  const desktopPositionKey=JSON.stringify([hostId,task.id]);
  const [position]=useState(()=>attentionVisit?undefined:savedPosition(positionKey)||readingPositions.get(desktopPositionKey));
  const dimensions=useRef({width:0,height:0});
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!nativeMobile?.scope||!node)return;
    const size=()=>({width:node.clientWidth,height:node.clientHeight});
    dimensions.current=size();
    const observer=new ResizeObserver(()=>{
      const next=size(),previous=dimensions.current;
      if(!next.width||!next.height||(previous.width===next.width&&previous.height===next.height))return;
      dimensions.current=next;
      const anchor=savedPosition(positionKey);
      if(anchor){stick.current=anchor.bottom;restorePosition(node,anchor)}
    });
    observer.observe(node);
    return ()=>observer.disconnect();
  },[positionKey]);
  const restored=useRef(false);
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(restored.current||!position||!node||(window.calaSpaces&&!demo&&!events.length))return;
    if(!position.bottom&&position.event&&position.id&&!node.querySelector('[data-reading-id="'+CSS.escape(position.id)+'"]'))return;
    stick.current=position.bottom;restorePosition(node,position);restored.current=true;
  },[events,position,demo]);
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!node)return;
    return ()=>{if(node.clientHeight&&(restored.current||!position))readingPositions.set(desktopPositionKey,capturePosition(node,stick.current))};
  },[compact,desktopPositionKey,position,readingPositions]);
  useLayoutEffect(()=>{
    const saved=resizeReading.current;
    resizeReading.current=undefined;
    if(saved&&scroller.current)restorePosition(scroller.current,saved);
  },[expanded,toolsOpen]);
  const running=task && ['running','waiting_for_approval','needs_input'].includes(task.status);
  const activeAgent=task.session.agent;
  const action=running?(sendMode==='queue'||!canSteer?'queue':'steer'):'reply';
  const sendLabel=action==='steer'?'Steer':action==='queue'?'Queue':t('chatSend');
  useLayoutEffect(()=>{
    const previous=document.activeElement as HTMLElement;
    page.current?.focus({preventScroll:true});
    return ()=>{if(compact)previous?.focus({preventScroll:true})};
  },[compact]);
  useLayoutEffect(()=>{const board=document.querySelector<HTMLElement>('.board-viewport');if(board)board.inert=Boolean(compact||expanded);return()=>{if(board)board.inert=false}},[compact,expanded]);
  useEffect(()=>{
    if(demo||!task||!window.calaSpaces)return;
    let cancelled=false,timer:ReturnType<typeof setTimeout>;
    const pairing=nativeMobile?.scope;
    const requestsKey='requests.'+task.id;
    let gotRequests=false;
    if(pairing)void readWorkspace<SessionRequestData[]>(requestsKey).then(saved=>{if(saved&&!gotRequests&&!cancelled)setRequests(saved)}).catch(()=>{});
    const history=nativeMobile?.scope?mobileHistory(task.id,apiRef.current,setEvents,()=>!cancelled,setHasEarlier,position?.bottom?undefined:position?.event,setHasLater):undefined;
    detail.current=history?.detail|| (async()=>{});
    later.current=history?.later|| (async()=>{});
    earlier.current=history?.earlier|| (async()=>{});
    const eventScope=scopedKey(hostId);
    setEvents(history?[]:cachedTaskEvents(eventScope,task.id));setVerified(!mobileHostPage);
    let polling=false,lastError='';
    async function poll(){
      if(cancelled||polling||document.hidden)return;
      clearTimeout(timer);polling=true;
      const reads=await Promise.allSettled([
        history?history.refresh():readTaskEvents(apiRef.current,eventScope,task.id).then(incoming=>{if(!cancelled)setEvents(incoming)}),
        api<{requests:SessionRequestData[]}>('requests',{id:task.id}).then(result=>{if(!cancelled){gotRequests=true;setRequests(result.requests);setVerified(true);
          if(pairing)void saveWorkspace(requestsKey,result.requests.filter(r=>r.interaction?.kind==='question'&&r.interaction.questions.every(q=>!q.secret)),pairing).catch(()=>{});
        }}).catch(e=>{if(!cancelled)setVerified(false);throw e}),
      ]);
      polling=false;if(cancelled)return;
      const failure=reads.find(read=>read.status==='rejected');
      if(failure){lastError=String(failure.reason);setError(lastError)}
      else setError(current=>current===lastError?'':current);
      timer=setTimeout(poll,failure?5000:1500);
    }
    if(history)void history.hydrate().then(poll);else void poll();
    document.addEventListener('visibilitychange',poll);window.addEventListener('online',poll);
    return()=>{cancelled=true;clearTimeout(timer);document.removeEventListener('visibilitychange',poll);window.removeEventListener('online',poll)};

  },[task?.id,hostId]);
  useEffect(()=>{if(stick.current && scroller.current && !walkthrough && !hasLater && (!position||restored.current))scroller.current.scrollTop=scroller.current.scrollHeight;},[events,local,requests,hasLater,position]);

  useEffect(()=>{if(window.calaSpaces)return;const sync=()=>setLocal(JSON.parse(localStorage.getItem('cala.preview.chat.'+topic.id)||'{}'));window.addEventListener('cala:preview-message',sync);return()=>window.removeEventListener('cala:preview-message',sync)},[topic.id]);
  async function send(){
    const prompt=draft.trim();if(!prompt||busy||!verified||unconfirmed||missingAttachments||(running&&canSteer===undefined))return;setBusy(true);setError('');
    try{
      const uploaded=await Promise.all(attachments.map(async item=>{if(item.id)return {id:item.id,name:item.name};const data=await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result).split(',')[1]);reader.onerror=()=>reject(reader.error);reader.readAsDataURL(item.file!)});return api<{id:string;name:string}>('uploadAttachment',{name:item.name,data})}));
      if(!samePairing())return;
      if(action==='queue'){queue.add({task:task.id,topic:topic.id,hostId,prompt,attachments:uploaded});}
      else if(action==='steer'){
        const current=await api<SessionTask>('getTask',{id:task.id});
        if(!samePairing())return;
        if(!current.session.active_turn_id)throw Error(appearance.locale==='zh-CN'?'当前轮已结束，请再次发送。':'This turn has ended. Send again.');
        recordDelivery(true);await api('steer',{id:task.id,topic:topic.id,prompt,attachments:uploaded,expected_turn_id:current.session.active_turn_id});
      }else {recordDelivery(true);await api('reply',{id:task.id,topic:topic.id,prompt,attachments:uploaded,expected_idle:true});}
      if(!samePairing())return;
      recordDelivery(false);if((localStorage.getItem(draftKey)??'')===draft)setDraft('');setAttachments([]);stick.current=true;await refresh();
    }catch(e){if(/^Error: HTTP 4/.test(String(e)))recordDelivery(false);setError(String(e))}finally{setBusy(false);composer.current?.focus()}
  }
  async function resume(){setBusy(true);setError('');try{await api('resume',{id:task.id});await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  async function run(){setBusy(true);setError('');try{await api('run',{id:task!.id});await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  async function stop(){setBusy(true);try{await api('stop',{id:task!.id});await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  const responseFocus=useRef('');
  async function respond(request:SessionRequestData,response:SessionReply){
    setBusy(true);setError('');
    try{
      if(compact&&window.calaSpaces){
        const live=await api<{requests:SessionRequestData[]}>('requests',{id:task.id});
        const checked=live.requests.find(r=>r.id===request.id);
        if(!checked||JSON.stringify(checked.interaction)!==JSON.stringify(request.interaction)){
          setRequests(live.requests);await refresh();return;
        }
      }
      if(!samePairing())return;
      await api('respond',{id:task.id,request:request.id,response});
      if(!samePairing())return;
      if(nativeMobile?.scope)localStorage.removeItem(scopedKey('answer.'+request.id));
      const privateAnswer=request.interaction.kind==='question'&&request.interaction.questions.some(q=>q.secret);
      const receipt:ChatEntry={
        kind:'receipt',id:'receipt-'+request.id,status:'answered',
        text:privateAnswer?'':receiptText(request.interaction,response),
      };
      const active=document.activeElement?.closest('.session-request');
      if(active?.getAttribute('data-request-id')===request.id||document.activeElement===document.body)responseFocus.current=request.id;
      setRequestRows(rows=>rows.map(row=>row.request.id===request.id?{request,pending:false,receipt}:row));
      await refresh();
    }catch(e){
      setError(String(e));
      try{const current=await api<{requests:SessionRequestData[]}>('requests',{id:task.id});setRequests(current.requests);await refresh()}
      catch(refreshError){setError(String(refreshError))}
    }finally{setBusy(false)}
  }
  useLayoutEffect(()=>{
    if(!responseFocus.current)return;
    page.current?.querySelector<HTMLElement>('[data-request-id="'+CSS.escape(responseFocus.current)+'"] .session-receipt')?.focus({preventScroll:true});
    responseFocus.current='';
  },[requestRows]);
  const focusedVisit=useRef(0);
  useEffect(()=>{
    if(!attentionVisit||focusedVisit.current===attentionVisit)return;
    const requested=attentionRequest
      ?page.current?.querySelector<HTMLElement>('[data-request-id="'+CSS.escape(attentionRequest)+'"],[data-reading-id="receipt-'+CSS.escape(attentionRequest)+'"]')
      :page.current?.querySelector<HTMLElement>('.chat-approval');
    const issue=['failed','interrupted'].includes(task.status);
    const activity=issue?Array.from(page.current?.querySelectorAll<HTMLDetailsElement>('.chat-activity[data-failed]')||[]).at(-1):undefined;
    if(activity)activity.open=true;
    const target=requested?.querySelector<HTMLElement>('.session-receipt')||requested||
      activity?.querySelector<HTMLElement>('summary')||(issue?page.current?.querySelector<HTMLElement>('.chat-run'):undefined);
    if(!target)return;
    focusedVisit.current=attentionVisit;stick.current=false;
    target.scrollIntoView({block:'center'});
    const answer=compact?null:target.querySelector<HTMLInputElement>('input:not(:disabled)');
    (answer||target).focus({preventScroll:true});
  },[attentionVisit,attentionRequest,requestRows,events,demo,compact,task.status]);
  function leave(){if(compact&&toolsOpen){setToolsOpen(false);return}sessionMotion(close,'close')}
  const index=demo?.sessions.findIndex(s=>topic.id+'-'+s.id===task.id)??-1;
  const demoSession=demo?.sessions[index];
  const entries=useMemo(()=>demo?[]:transcript(events,task),[demo,events,task.id,task.prompt]);
  const liveReceipts=new Map(requestRows.filter(row=>!row.pending).map(row=>['receipt-'+row.request.id,row]));
  const receipts=new Map(entries.filter(entry=>liveReceipts.has(entry.id)).map(entry=>[entry.id,entry]));
  const demoEntries:ChatEntry[]=demo&&demoSession?[
    {id:'demo-user',kind:'user',text:t(demo.summaryKey,{project})},
    {id:'demo-plan',kind:'plan',text:'',steps:[{step:appearance.locale==='zh-CN'?'检查问题':'Inspect issue',status:'completed'},{step:appearance.locale==='zh-CN'?'执行任务':'Execute task',status:task.status==='completed'?'completed':'in_progress'},{step:appearance.locale==='zh-CN'?'验证结果':'Verify result',status:task.status==='completed'?'completed':'pending'}]},
    ...demoSession.logs.map((line,i):ChatEntry=>({id:'demo-step-'+i,kind:'activity',title:line.replace(/^\[[^\]]+\]\s*/,''),text:line,status:task.status==='running'&&i===demoSession.logs.length-1?'running':'completed'})),
    {id:'demo-reply',kind:'assistant',text:t(demo.column==='HITL'&&index===0?'chatBudgetReply':task.status==='completed'?'chatDoneReply':'chatWorkingReply')},
    ...(demo.diffContext?[{id:'demo-diff',kind:'diff' as const,text:'',files:[{path:demo.diffContext,diff:(demo.diffBefore||'')+'\n'+(demo.diffAfter||'')}]}]:[]),
    ...(task.status==='completed'?[{id:'demo-image',kind:'image' as const,text:appearance.locale==='zh-CN'?'界面预览示例':'Workspace preview example',title:'workspace-preview.png',src:'./approved-board-web.png'},{id:'demo-report',kind:'file' as const,title:'preview-notes.md',text:'# '+task.title+'\n\n'+t('toolsSample')+'\n\n```text\n'+demoSession.logs.join('\n')+'\n```'}]:[])
  ]:[];
  const review=decisions[task.id];
  const reviewLabel=review?.kind==='approval'?t(review.action_id==='decline'?'chatDeclined':'chatApproved'):t('chatApproveChange');
  const status=task?t(task.status==='completed'?'boardDone':['needs_input','waiting_for_approval','failed','interrupted'].includes(task.status)?'boardNeedsYou':task.status==='queued'?'chatReady':'boardWorking'):t('chatReady');
  return <section ref={page} tabIndex={-1} className="session-page" data-expanded={expanded} data-tools-open={toolsOpen} data-compact={compact} aria-label={t('chatSession')} onKeyDown={e=>{if(e.key==='Escape' && !e.defaultPrevented && !(e.target as Element).closest('.base-popup') && !document.querySelector('[popover]:popover-open')&&!document.querySelector('dialog[open]')&&!document.querySelector('.base-dialog')){e.stopPropagation();void leave()}}}>
    <header className="session-header">
      {compact?<div className="mobile-session-heading">
        {navigation}
        <button className="session-back" aria-label={contentProps.zh?'返回':'Back'} onClick={leave}><ChevronLeft size={23}/></button>
        <h1>{task.title}</h1>
        <button className="session-back mobile-tools-toggle" aria-label={toolsOpen?(contentProps.zh?'收起工具区':'Hide tools'):(contentProps.zh?'显示工具区':'Show tools')} aria-pressed={toolsOpen} onClick={()=>{setExpanded(true);setToolsOpen(!toolsOpen)}}>{toolsOpen?<PanelRightClose size={20}/>:<PanelRight size={20}/>}</button>
        <Menu.Root>
          <Menu.Trigger className="session-back" aria-label={contentProps.zh?'会话操作':'Session actions'}><Ellipsis size={21}/></Menu.Trigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}>
            <Menu.Popup className="base-popup agent-picker-menu">
              <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{setExpanded(true);setToolsOpen(!toolsOpen)}}>{toolsOpen?(contentProps.zh?'返回对话':'Back to chat'):(contentProps.zh?'打开工具':'Open tools')}</Menu.Item>
              {window.calaSpaces&&running&&<Menu.Item nativeButton render={<button type="button"/>} disabled={busy||!verified} onClick={()=>void stop()}>{t('chatStop')}</Menu.Item>}
            </Menu.Popup>
          </Menu.Positioner></Menu.Portal>
        </Menu.Root>
        <div className="mobile-session-context"><Folder size={15}/><span>{project} / {topicName}</span></div>
        <span className="session-status" data-status={task.status}>{status}</span>
      </div>:<><div className="session-toolbar">
        <button className="session-back" aria-label={t('chatClose')} title={t('chatClose')} onClick={()=>void leave()}><X size={16}/></button>
        <span className="session-context" title={topicName}>{topicName}</span>
        <div className="session-view-actions">{expanded&&<button className="session-back" aria-label={toolsOpen&&expanded?(contentProps.zh?'收起工具区':'Hide tools'):(contentProps.zh?'显示工具区':'Show tools')} title={toolsOpen&&expanded?(contentProps.zh?'收起工具区':'Hide tools'):(contentProps.zh?'显示工具区':'Show tools')} aria-pressed={toolsOpen&&expanded} onClick={()=>resizeSession(()=>setToolsOpen(value=>!value))}>{toolsOpen&&expanded?<PanelRightClose size={16}/>:<PanelRight size={16}/>}</button>}
        <button className="session-expand session-back" aria-label={t(expanded?'chatCollapse':'chatExpand')} title={t(expanded?'chatCollapse':'chatExpand')} onClick={()=>resizeSession(()=>setExpanded(value=>!value))}>{expanded?<Minimize2 size={16}/>:<Maximize2 size={16}/>}</button></div>
      </div>
      <h1 className="session-topic-title">{task.title}</h1>
      <div className="session-meta"><span className="session-status" data-status={task.status}>{status}</span></div></>}
      {sources}
    </header>
    <div ref={splitArea} className="session-work-area" data-dragging={dragging} style={{'--chat-split':split+'%'} as React.CSSProperties}><div className="session-chat-pane">

    <div ref={scroller} className="session-scroll" onTouchMove={()=>{restored.current=true}} onWheel={()=>{restored.current=true}} onScroll={e=>{const el=e.currentTarget;if(nativeMobile?.scope&&(el.clientWidth!==dimensions.current.width||el.clientHeight!==dimensions.current.height))return;if(el.scrollTop<120)void earlier.current().catch(e=>setError(String(e)));stick.current=el.scrollHeight-el.scrollTop-el.clientHeight<80&&!hasLater;if(!position||restored.current)rememberPosition(el,positionKey,stick.current)}}><div className="session-transcript" onClickCapture={e=>{
      const target=e.target as HTMLElement;
      if(!target.closest('summary,button'))return;
      const id=target.closest<HTMLElement>('[data-reading-id]')?.dataset.readingId;
      if(!id)return;
      const groupIds=new Set([id,...Array.from(target.closest('.activity-group')?.querySelectorAll<HTMLElement>('[data-event-entry]')||[],n=>n.dataset.eventEntry)]);
      for(const row of events)if(row.cacheDetail&&transcript([row],task).some(entry=>groupIds.has(entry.id)))void detail.current(row.id).catch(err=>setError(String(err)));
    }}>
      {demo&&demoSession&&<>
        <SessionTranscript entries={walkthrough?previewSessionEntries(decisions[task.id]):demoEntries} agent={activeAgent} {...contentProps}/>
        {walkthrough&&(decisions[task.id]?<div className="chat-approval"><button onClick={()=>void decide(null)}>重置示例</button></div>:<SessionRequest zh={contentProps.zh} busy={busy} request={previewQuestion} respond={(_r,response)=>void decide(response)}/>)}
        {demo.diffContext&&index===0&&<div tabIndex={-1} className="chat-approval chat-review">
          <strong>{reviewLabel}</strong>
          <div className="chat-diff"><div>{demo.diffContext}</div><pre className="diff-removed">{demo.diffBefore}</pre><pre className="diff-added">{demo.diffAfter}</pre></div>
          {demo.column==='HITL'&&!decisions[task!.id]&&<div className="chat-review-actions"><button disabled={busy} onClick={()=>void decide({kind:'approval',action_id:'decline'})}>{t('chatDecline')}</button><button disabled={busy} onClick={()=>void decide({kind:'approval',action_id:'accept'})}>{t('chatApprove')}</button></div>}
        </div>}
        {!walkthrough&&demo.column==='HITL'&&index===0&&!demo.diffContext&&<div tabIndex={-1} className="chat-approval"><strong>{reviewLabel}</strong>{!decisions[task!.id]&&<div><button disabled={busy} onClick={()=>void decide({kind:'approval',action_id:'decline'})}>{t('chatDecline')}</button><button disabled={busy} onClick={()=>void decide({kind:'approval',action_id:'accept'})}>{t('chatApprove')}</button></div>}</div>}
      </>}
      {hasEarlier&&<button type="button" className="session-history-sentinel" onClick={()=>void earlier.current().catch(e=>setError(String(e)))}>{contentProps.zh?'更早的消息':'Earlier messages'}</button>}
      <SessionTranscript anchor={position?.id} entries={receipts.size?entries.filter(entry=>!receipts.has(entry.id)):entries} agent={activeAgent} {...contentProps}/>
      {hasLater&&<button type="button" className="session-history-sentinel" onClick={()=>void later.current().catch(e=>setError(String(e)))}>{contentProps.zh?'较新的消息':'Newer messages'}</button>}
      {window.calaSpaces&&task?.status==='queued'&&<button className="chat-run" disabled={busy||!verified} onClick={()=>void run()}>{t('spaceRun')}</button>}
      {window.calaSpaces&&task.status==='interrupted'&&<button className="chat-run" disabled={busy||!verified} onClick={()=>void resume()}>{contentProps.zh?'继续执行':'Resume'}</button>}
      {window.calaSpaces&&task.status==='failed'&&!task.session.native_session_id&&<button className="chat-run" disabled={busy||!verified} onClick={()=>void run()}>{contentProps.zh?'重试':'Retry'}</button>}
      <SessionTranscript entries={local[task.id]||[]} agent={activeAgent} {...contentProps}/>
      {cachedAttention&&!verified&&!requests.length&&<div className="chat-approval" role="status">{cachedAttention}</div>}
      {requestRows.map(row=>{
        const {request}=row;
        if(row.pending)return <SessionRequest key={request.id+JSON.stringify(request.interaction)} {...{request,respond,busy}} verified={verified} zh={contentProps.zh}/>;
        const id='receipt-'+request.id;
        const receipt=receipts.get(id)||row.receipt||{id,kind:'receipt',text:'',status:'unavailable'};
        return <div key={request.id} data-reading-id={id} data-request-id={request.id}><SessionReceipt entry={receipt} zh={contentProps.zh} live/></div>;
      })}
    </div></div>
    <div className="session-compose-wrap">{unconfirmed&&!busy&&<div role="status" className="session-queue">{contentProps.zh?'上次发送结果待确认':'Previous delivery is unconfirmed'}<button type="button" disabled={!verified} onClick={()=>recordDelivery(false)}>{contentProps.zh?'已核对记录':'I checked the conversation'}</button></div>}{queued.length>0&&<div className="session-queue" aria-label="Queue">{queued.map(m=><div key={m.id}><ListPlus size={14}/><span>{m.prompt}{m.state==='paused'&&<small role="alert">{m.error}</small>}</span><button type="button" disabled={m.state==='sending'||busy||attachments.length+(m.attachments?.length||0)>8} aria-label={appearance.locale==='zh-CN'?'撤回排队消息':'Restore queued message'} onClick={()=>{setDraft([draft,m.prompt].filter(Boolean).join('\n'));setAttachments(list=>[...list,...(m.attachments||[])]);queue.remove(m.id)}}><CornerUpRight size={14}/></button></div>)}</div>}{error&&<p className="session-error" role="alert">{error}</p>}<form className="session-compose" onSubmit={e=>{e.preventDefault();void send()}}>
      <input ref={attachmentInput} type="file" multiple hidden onChange={e=>{attach(e.currentTarget.files);e.currentTarget.value=''}}/>
      {attachments.length>0&&<div className="session-attachments">{attachments.map((item,i)=><div className="session-attachment" key={i}><FileText size={14}/><span title={item.name}>{item.name}{!item.id&&!item.file?(contentProps.zh?' · 重新选择':' · Select again'):''}</span><button type="button" disabled={busy} aria-label={(contentProps.zh?'移除 ':'Remove ')+item.name} onClick={()=>setAttachments(list=>list.filter((_,n)=>n!==i))}><X size={13}/></button></div>)}</div>}
      <textarea ref={composer} disabled={Boolean(window.calaSpaces&&task?.status==='queued')} rows={2} aria-label={t('chatMessage')} placeholder={t('chatMessage')} value={draft} onCompositionEnd={e=>{compositionEnd.current=e.timeStamp}} onChange={e=>setDraft(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();if(!e.nativeEvent.isComposing&&e.nativeEvent.keyCode!==229&&Math.abs(e.timeStamp-compositionEnd.current)>=50&&!e.repeat)void send()}}}/>
      <div className="session-compose-actions"><ContextWindow key={task.id} usage={contextUsage} zh={contentProps.zh} id={task.id} api={api} onCompacted={contextCompacted}/><SessionConfiguration id={task.id} api={api} locale={appearance.locale}/><div className="session-send-actions"><button type="button" className="session-attach" disabled={busy||attachments.length>=8} aria-label={contentProps.zh?'添加附件':'Attach files'} title={contentProps.zh?'添加附件':'Attach files'} onClick={()=>attachmentInput.current?.click()}><Paperclip size={17}/></button><VoiceInput compact onSetup={openVoiceSettings} deviceId={localStorage.getItem('cala.voice.microphone')||''} key={task.id} zh={contentProps.zh} disabled={busy||Boolean(window.calaSpaces&&task.status==='queued')} onText={text=>setDraft([draft,text].filter(Boolean).join(' '))}/>{window.calaSpaces&&running&&<button type="button" className="chat-stop" disabled={busy||!verified} aria-label={t('chatStop')} title={t('chatStop')} onClick={()=>void stop()}><Square size={14}/></button>}<button className="chat-send" disabled={busy||!verified||unconfirmed||missingAttachments||!draft.trim()||(running&&canSteer===undefined)||Boolean(window.calaSpaces&&task?.status==='queued')} aria-label={sendLabel} title={sendLabel}>{action==='steer'?<CornerUpRight size={18}/>:action==='queue'?<ListPlus size={18}/>:<ArrowUp size={18}/>}</button></div></div>
    </form></div>
    </div>
    <div className="session-divider" role="separator" aria-orientation="vertical" aria-label={t('toolsResize')} aria-valuemin={30} aria-valuemax={65} aria-valuenow={split} tabIndex={expanded&&toolsOpen?0:-1}
      onPointerDown={e=>{if(e.button!==0)return;dragStart.current={x:e.clientX,split};e.currentTarget.setPointerCapture(e.pointerId);setDragging(true)}}
      onPointerMove={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId)&&splitArea.current)resize(dragStart.current.split+(e.clientX-dragStart.current.x)/splitArea.current.clientWidth*100)}}
      onPointerUp={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId)}} onLostPointerCapture={()=>setDragging(false)}
      onDoubleClick={()=>resize(compact?58:42)} onKeyDown={e=>{if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();resize(split+(e.key==='ArrowRight'?2:-2))}else if(e.key==='Home'||e.key==='End'){e.preventDefault();resize(e.key==='Home'?30:65)}}}/>
    <SessionTools api={api} taskId={task.id} artifact={artifact} contentProps={contentProps} appearance={appearance} onEmpty={hideTools}
      visible={toolsOpen} compact={compact} onAnnotate={feedback=>{
        setDraft([draft,feedback].filter(Boolean).join('\n\n'));
        if(compact)hideTools();
        requestAnimationFrame(()=>{if(!compact)composer.current?.focus({preventScroll:true})});
      }}/>
    </div>
  </section>;
}
