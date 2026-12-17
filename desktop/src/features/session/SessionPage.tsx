import {GitStatus} from '../monitor/MergeQueue';
import type {TopicGit} from '../spaces/boardModel';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {capturePosition,rememberPosition,restorePosition,savedPosition,type ReadingPosition} from '../../api/mobileReadingPosition';
import {mobileHistory,scopedKey,readWorkspace,saveWorkspace} from '../../api/mobileCache';
import {mobileClient,mobileDeviceToken,mobileHostPage,nativeMobile} from '../../api/mobileHost';
import {readTaskEvents,cachedTaskEvents} from './eventCache';
import {Menu} from '@base-ui/react/menu';
import {Tooltip} from '@base-ui/react/tooltip';
import {flushSync} from 'react-dom';
import {TurnNavigator} from './TurnNavigator';
import {ChatSwitch,SideChat,useSideChat} from './SideChat';
import {sideQuestion} from './completion';
import {ComposerInput} from './ComposerInput';
import {ContextWindow} from './ContextWindow';
import {VoiceInput} from './VoiceInput';
import type {SessionReply} from './transcript';
import {useSendMode,useSessionQueue} from './SessionMessaging';
import {addAttachments,needsFile,uploadAttachments,type DraftAttachment} from '../../api/attachments';
import {useAgentAccess} from '../topics/AgentPicker';
import {SessionConfiguration,type ConfigChange} from './SessionConfiguration';
import {SessionRequest,type SessionRequestData} from './SessionRequest';
import React,{useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {GitBranch,MessageSquare,ChevronLeft,Ellipsis,Folder,Plus,FileText,X,PanelRight,PanelRightClose,ListPlus,CornerUpRight,ArrowUp,ChevronDown,Square,Terminal,Maximize2,Minimize2,LoaderCircle} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {SessionReceipt,SessionTranscript,type FileContent} from './SessionContent';
import type {FilePatch,SessionArtifact} from './transcript';
import {absolute,workspacePath,type RootInfo} from './fileLinks';
import {SessionImageDialog,type ChatImage} from './SessionImageDialog';
import {SessionTools} from './SessionTools';
import {AttachmentName,AttachmentThumbnail,focusBesideAttachment,pasteImages,useAttachmentTray} from '../../ui/AttachmentTray';
import {sessionMotion} from '../../ui/sessionMotion';
import {responseReceipt,transcript,type SessionTask,type SessionEvent,type ChatEntry} from './transcript';

import {entryLabel,taskHeading,type Race} from '../topics/raceDraft';

function SessionTitle({name}:{name:string}){
  const text=useRef<HTMLSpanElement>(null);
  const [clipped,setClipped]=useState(false);
  useLayoutEffect(()=>{
    const el=text.current!;
    const measure=()=>setClipped(el.scrollWidth>el.clientWidth);
    measure();
    const observer=new ResizeObserver(measure);
    observer.observe(el);
    return ()=>observer.disconnect();
  },[name]);

  return <Tooltip.Root disabled={!clipped}>
    <Tooltip.Trigger render={<span ref={text}/>} className="session-title-text" data-clipped={clipped||undefined}
      tabIndex={clipped?0:undefined} delay={240}>{name}</Tooltip.Trigger>
    {clipped&&<Tooltip.Portal container={document.querySelector('.workspace-app')}>
      <Tooltip.Positioner className="base-positioner" side="bottom" align="start" sideOffset={7} collisionPadding={12}>
        <Tooltip.Popup className="base-popup session-title-tip">{name}</Tooltip.Popup>
      </Tooltip.Positioner>
    </Tooltip.Portal>}
  </Tooltip.Root>;
}

type RequestRow={request:SessionRequestData;pending:boolean;receipt?:ChatEntry};
interface Props {visible:boolean;raceAction?:React.ReactNode;sources?:React.ReactNode;cachedAttention?:string;navigation?:React.ReactNode;compact?:boolean;openVoiceSettings:()=>void;delegations?:React.ReactNode;hostId?:string;attentionVisit?:number;attentionRequest?:string; readingPositions:Map<string,ReadingPosition>; appearance:Appearance; topic:{id:string;title:string;entry_task_id?:string|null;git?:TopicGit;races?:Race[]}; project:string; task:SessionTask; api:<T>(op:string,args?:unknown)=>Promise<T>; refresh:()=>Promise<void>; close:()=>void}
export function SessionPage({visible,raceAction,sources,navigation,compact,cachedAttention,openVoiceSettings,appearance,topic,project,task,api,refresh,close,delegations,attentionVisit=0,attentionRequest,hostId='',readingPositions}:Props){
  const {t}=appearance;
  const [sendMode]=useSendMode(),queue=useSessionQueue();
  const {deliveries,draftFiles}=queue;
  const queued=queue.messages.filter(m=>m.task===task.id&&m.hostId===hostId);
  // A paired phone can see the workspace snapshot, but cannot proxy via a second Core.
  const snapshotOnly=Boolean(mobileClient&&hostId&&mobileDeviceToken());
  const [contextRevision,setContextRevision]=useState(0);
  const contextCompacted=useCallback(()=>{setContextUsage(null);setContextRevision(n=>n+1)},[]);
  const [contextUsage,setContextUsage]=useState<SessionTask['session']['context_usage']>(null);
  useEffect(()=>{if(!visible||snapshotOnly)return;let active=true;setContextUsage(null);const read=()=>api<SessionTask>('getTask',{id:task.id}).then(r=>{if(active)setContextUsage(r.session.context_usage)}).catch(()=>{if(active)setContextUsage(null)});void read();const timer=setInterval(read,10000);return()=>{active=false;clearInterval(timer)}},[api,task.id,contextRevision,visible,snapshotOnly]);
  const [verified,setVerified]=useState(!mobileHostPage&&!snapshotOnly);
  const agentOptions=useAgentAccess(api,hostId,verified);
  const canSteer=agentOptions.agents?.some(a=>a.id===task.session.agent&&a.capabilities.steer);
  const entry=topic.races?.find(r=>r.roots.includes(task.id))?.roots.indexOf(task.id);
  const taskName=taskHeading(task,entry,topic);
  const heading=<>{entry!=null&&<span className="race-entry-label">{entryLabel(entry)}</span>}<SessionTitle name={taskName}/></>;
  const context=entry==null&&topic.title===taskName?project:topic.title;
  const [expanded,setExpanded]=useState(false);
  const [toolsOpen,setToolsOpen]=useState(false);
  const chat=useSideChat(api,task.id);
  const [side,setSide]=useState<'closed'|'main'|'side'>('closed');
  const [narrow,setNarrow]=useState(false);
  const switches=side!=='closed'&&(compact||narrow)&&!toolsOpen;
  const showingSide=side==='side'&&!toolsOpen;
  const parallel=showingSide&&!switches&&expanded;
  const attachmentInput=useRef<HTMLInputElement>(null);
  const deliveryName='delivery.'+(hostId?JSON.stringify([hostId,task.id]):task.id);
  const deliveryKey=scopedKey(deliveryName);
  const samePairing=()=>deliveryKey===scopedKey(deliveryName);
  const [delivery,setDelivery]=useState(()=>deliveries.get(deliveryKey));
  const attachmentKey=scopedKey('attachments.'+task.id);
  const [attachments,setAttachments]=useState<DraftAttachment[]>(()=>draftFiles.get(deliveryKey)??(nativeMobile?.scope?JSON.parse(localStorage.getItem(attachmentKey)||'[]'):[]));
  useEffect(()=>{
    if(attachments.length)draftFiles.set(deliveryKey,attachments);else draftFiles.delete(deliveryKey);
    if(nativeMobile?.scope)localStorage.setItem(attachmentKey,JSON.stringify(attachments.map(({name,id})=>({name,id}))));
  },[draftFiles,deliveryKey,attachmentKey,attachments]);
  const tray=useAttachmentTray(attachments.length);
  const missingAttachments=attachments.some(needsFile);
  function attach(files:FileList|File[]|null){
    if(!files?.length)return;
    const next=addAttachments(attachments,files);
    if(!next){setError(uiText('upTo8Attachments8MiBEach'));return}
    setError('');setAttachments(next);
  }
  const resizeReading=useRef<ReadingPosition>(undefined);
  function resizeSession(update:()=>void){
    if(!compact&&scroller.current)resizeReading.current=capturePosition(scroller.current,stick.current);
    sessionMotion(update,'resize');
  }
  const [terminalRequest,setTerminalRequest]=useState(0);
  const [terminalActive,setTerminalActive]=useState(false);
  const showTerminal=()=>{
    if(terminalActive&&toolsOpen&&expanded){hideTools();page.current?.focus({preventScroll:true});return}
    resizeSession(()=>{setExpanded(true);setToolsOpen(true);setTerminalRequest(n=>n+1)});
  };
  useEffect(()=>{
    if(!visible||mobileClient)return;
    function shortcut(event:KeyboardEvent){
      if(event.code!=='Backquote'||!event.ctrlKey||event.altKey||event.metaKey||event.isComposing||document.querySelector('.base-dialog'))return;
      event.preventDefault();event.stopPropagation();
      if(!event.repeat)showTerminal();
    }
    window.addEventListener('keydown',shortcut,true);
    return ()=>window.removeEventListener('keydown',shortcut,true);
  },[expanded,toolsOpen,terminalActive,compact,visible]);
  const hideTools=()=>resizeSession(()=>setToolsOpen(false));
  const [picture,setPicture]=useState<ChatImage>();
  const [artifact,setArtifact]=useState<SessionArtifact>();
  const apiRef=useRef(api);apiRef.current=api;
  const fileRoot=useRef<RootInfo|null>(null);
  const loadFile=useCallback(async(path:string)=>{
    // Inline images and clicked links resolve against the same executor checkout.
    if(absolute(path)){
      fileRoot.current??=(await apiRef.current<{root:RootInfo}>('sessionFiles',{id:task.id,path:''})).root;
      path=workspacePath(path,fileRoot.current);
    }
    const file=await apiRef.current<FileContent>('sessionFile',{id:task.id,path});
    return {...file,path};
  },[task.id]);
  const openRequest=useRef(0);
  useEffect(()=>()=>{openRequest.current++},[]);
  async function openArtifact(value:SessionArtifact,onError:(message:string)=>void=setError,fromChat=false){
    const trigger=document.activeElement;
    const request=++openRequest.current;
    try{
      if(value.path&&value.kind==='diff'&&!value.files){
        value={...value,files:[await api<FilePatch>('sessionChanges',{id:task.id,path:value.path})]};
      }else if(value.path&&!value.src&&value.text===undefined&&value.kind!=='diff'){
        const file=await loadFile(value.path);value={...value,...file,kind:file.mime.startsWith('image/')?'image':file.mime.includes('markdown')?'markdown':file.mime.includes('application/pdf')?'pdf':'file'};
      }else if(value.kind==='file'&&/\.md$/i.test(value.name))value={...value,kind:'markdown'};
      if(request!==openRequest.current)return;
      if(fromChat&&value.kind==='image'&&value.src){
        setPicture({src:value.src,name:value.name,trigger});
        return;
      }
      resizeSession(()=>{if(request!==openRequest.current)return;setArtifact({...value});setExpanded(true);setToolsOpen(true)});
    }catch(e){if(request===openRequest.current)onError(workspaceError(e))}
  }
  const contentProps={open:openArtifact,loadFile};
  const [toolSplit,setToolSplit]=useState(compact?58:34),[sideSplit,setSideSplit]=useState(56);
  const [dragging,setDragging]=useState(false);
  const split=parallel?sideSplit:toolSplit,setSplit=parallel?setSideSplit:setToolSplit;
  const splitArea=useRef<HTMLDivElement>(null);
  const dragStart=useRef({x:0,split:42});
  const resize=(value:number)=>setSplit(Math.min(65,Math.max(30,value)));
  const [controlAction,setPending]=useState<'run'|'resume'|'stop'|'respond'>(),[error,setError]=useState('');
  const pending=delivery?'send':controlAction;
  const [readError,setReadError]=useState('');
  const busy=!!pending;
  const [savingConfig,setSavingConfig]=useState<ConfigChange>();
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
  const draftKey=scopedKey('cala.session.draft.'+'host.'+(hostId?hostId+'.':'')+task.id);
  const [unconfirmed,setUnconfirmed]=useState(()=>Boolean(localStorage.getItem(deliveryKey)));
  function recordDelivery(pending:boolean){
    if(!samePairing())return;
    if(pending)localStorage.setItem(deliveryKey,'pending');else localStorage.removeItem(deliveryKey);
    setUnconfirmed(pending);
  }
  const [drafts,setDrafts]=useState<Record<string,string>>({});
  const draft=drafts[draftKey] ?? localStorage.getItem(draftKey) ?? '';
  function setDraft(value:string){setDrafts(old=>({...old,[draftKey]:value}));try{if(value)localStorage.setItem(draftKey,value);else localStorage.removeItem(draftKey)}catch{setError(uiText('draftSaveFailed'))}}
  const page=useRef<HTMLElement>(null),scroller=useRef<HTMLDivElement>(null),stick=useRef(true),composer=useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(()=>{
    const node=page.current;
    if(!node||compact||side==='closed')return;
    const measure=()=>setNarrow(node.clientWidth<720);
    measure();
    const observer=new ResizeObserver(measure);
    observer.observe(node);
    return ()=>observer.disconnect();
  },[compact,side==='closed']);
  const lastSendClick=useRef(-Infinity);
  const [hasEarlier,setHasEarlier]=useState(false);
  const detail=useRef<(id:number)=>Promise<void>>(async()=>{});
  const [hasLater,setHasLater]=useState(false);
  const later=useRef<()=>Promise<void>>(async()=>{});
  const earlier=useRef<()=>Promise<void>>(async()=>{});
  const positionKey='reading.'+task.id;
  const desktopPositionKey=JSON.stringify([hostId,task.id]);
  const [position]=useState(()=>attentionVisit?undefined:savedPosition(positionKey)||readingPositions.get(desktopPositionKey));
  const readingAnchor=useRef(position);
  const dimensions=useRef({width:0,height:0});
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!node)return;
    const size=()=>({width:node.clientWidth,height:node.clientHeight});
    dimensions.current=size();
    const observer=new ResizeObserver(()=>{
      const next=size(),previous=dimensions.current;
      if(!next.width||!next.height||(previous.width===next.width&&previous.height===next.height))return;
      dimensions.current=next;
      // A growing composer must keep the latest response above the input, even on desktop.
      if(stick.current)node.scrollTop=node.scrollHeight;
      if(!compact)return;
      if(!stick.current&&readingAnchor.current)restorePosition(node,readingAnchor.current);
      // The keyboard can move the active question out of the lower pane.
      const field=node.querySelector('.session-request input:focus');
      const request=field?.closest('.session-request');
      if(field&&request){
        const target=request.clientHeight<=node.clientHeight?request:field;
        target.scrollIntoView({block:'nearest'});
      }
    });
    observer.observe(node);
    return ()=>observer.disconnect();
  },[compact,positionKey]);
  const restored=useRef(false);
  const historyStart=useRef<string>(undefined);
  const [jumpAnchor,setJumpAnchor]=useState<string>();
  function jumpToTurn(id:string){
    const node=scroller.current!;
    restored.current=true;
    stick.current=false;
    const selector='[data-reading-id="'+CSS.escape(id)+'"] > .chat-user';
    let target=node.querySelector<HTMLElement>(selector);
    if(!target){
      flushSync(()=>setJumpAnchor(id));
      target=node.querySelector<HTMLElement>(selector)!;
    }
    node.scrollTop+=target.getBoundingClientRect().top-node.getBoundingClientRect().top-16;
    stick.current=node.scrollHeight-node.scrollTop-node.clientHeight<=2&&!hasLater;
    if(!matchMedia('(prefers-reduced-motion: reduce)').matches){
      target.animate([{boxShadow:'0 0 0 2px var(--action-focus)'},{boxShadow:'0 0 0 2px transparent'}],{duration:650,easing:'ease-out'});
    }
  }
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(restored.current||!position||!node||(!events.length))return;
    if(!position.bottom&&position.event&&position.id&&!node.querySelector('[data-reading-id="'+CSS.escape(position.id)+'"]'))return;
    stick.current=position.bottom;restorePosition(node,position);restored.current=true;
  },[events,position]);
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!node)return;
    return ()=>{if(node.clientHeight&&(restored.current||!position))readingPositions.set(desktopPositionKey,capturePosition(node,stick.current))};
  },[compact,desktopPositionKey,position,readingPositions]);
  useLayoutEffect(()=>{
    const saved=resizeReading.current;
    resizeReading.current=undefined;
    if(saved&&scroller.current)restorePosition(scroller.current,saved);
  },[expanded,toolsOpen,side]);
  const inactive=task.race_state==='inactive';
  const running=task && ['running','waiting_for_approval','needs_input'].includes(task.status);
  const activeAgent=task.session.agent;
  const action=running?(sendMode==='queue'||!canSteer?'queue':'steer'):'reply';
  const hasMessage=!!draft.trim();
  const showStop=pending==='stop'||(running&&!hasMessage&&pending!=='send');
  const question=sideQuestion(draft);
  const actionLabel=question!==undefined?uiText('sideChat'):showStop?t('chatStop'):action==='steer'?uiText('steerAction'):action==='queue'?uiText('queue'):t('chatSend');
  useLayoutEffect(()=>{
    if(!visible)return;
    page.current?.focus({preventScroll:true});
  },[compact,visible]);
  useLayoutEffect(()=>{if(!visible)return;const board=document.querySelector<HTMLElement>('.board-viewport');if(board)board.inert=Boolean(compact||expanded);return()=>{if(board)board.inert=false}},[compact,expanded,visible]);
  const syncSession=useRef<()=>void>(null);
  useEffect(()=>{
    if(!visible||!task||snapshotOnly)return;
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
    let polling=false,again=false;
    async function poll(){
      if(cancelled||document.hidden)return;
      // A write can finish while the previous cursor is still in flight.
      if(polling){again=true;return}
      clearTimeout(timer);polling=true;
      const reads=await Promise.allSettled([
        history?history.refresh():readTaskEvents(apiRef.current,eventScope,task.id).then(incoming=>{if(!cancelled)setEvents(incoming)}),
        api<{requests:SessionRequestData[]}>('requests',{id:task.id}).then(result=>{if(!cancelled){gotRequests=true;setRequests(result.requests);setVerified(true);
          if(pairing)void saveWorkspace(requestsKey,result.requests.filter(r=>r.interaction?.kind==='question'&&r.interaction.questions.every(q=>!q.secret)),pairing).catch(()=>{});
        }}).catch(e=>{if(!cancelled)setVerified(false);throw e}),
      ]);
      polling=false;if(cancelled)return;
      if(again){again=false;void poll();return}
      const failure=reads.find(read=>read.status==='rejected');
      setReadError(failure?workspaceError(failure.reason):'');
      timer=setTimeout(poll,failure?5000:1500);
    }
    syncSession.current=poll;
    if(history)void history.hydrate().then(poll);else void poll();
    document.addEventListener('visibilitychange',poll);window.addEventListener('online',poll);
    return()=>{cancelled=true;syncSession.current=null;clearTimeout(timer);document.removeEventListener('visibilitychange',poll);window.removeEventListener('online',poll)};

  },[task?.id,hostId,visible,snapshotOnly]);
  // Replacing the initial prompt with Core history can reset WebKit's scroll offset.
  // Restore the bottom before that layout change is read as a user scroll.
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(node&&stick.current&&!hasLater&&(!position||restored.current))node.scrollTop=node.scrollHeight;
  },[events,requests,hasLater,position,appearance.chatFontSize]);

  const canSend=!busy&&!savingConfig&&verified&&hasMessage&&task.status!=='queued'&&
    (question!==undefined?(!question||!chat.pending):!unconfirmed&&!missingAttachments&&(!running||canSteer!==undefined));
  function showSide(){
    resizeSession(()=>{setExpanded(true);setToolsOpen(false);setSide('side')});
  }
  function startSide(prompt=''){
    if(!canSend)return;
    if(attachments.length){setError(uiText('sideAttachments'));return}
    setError('');setDraft('');showSide();
    if(prompt)void chat.ask(prompt,true);
  }
  function returnToMain(clear=false){
    if(clear)chat.clear();
    resizeSession(()=>{
      setSide(clear?'closed':'main');
      if(!compact)requestAnimationFrame(()=>composer.current?.focus({preventScroll:true}));
    });
  }
  function send(){
    if(!canSend)return;
    if(question!==undefined){startSide(question);return}
    setError('');
    if(!compact)composer.current?.focus({preventScroll:true});
    // Render the receipt immediately, but wait for Core's current turn before
    // deciding whether the next Enter should reply, steer or queue.
    const sent=deliver();
    const ready=sent.then(async error=>{
      if(error===undefined&&action!=='queue'&&samePairing())await refresh();
    }).finally(()=>deliveries.delete(deliveryKey));
    const current={sent,ready};
    deliveries.set(deliveryKey,current);
    setDelivery(current);
  }
  useEffect(()=>{
    if(!delivery)return;
    let active=true;
    delivery.sent.then(message=>{
      if(!active||!samePairing())return;
      setUnconfirmed(Boolean(localStorage.getItem(deliveryKey)));
      if(message!==undefined){setError(message);return}
      setAttachments([]);stick.current=true;
      syncSession.current?.();
    });
    delivery.ready.then(()=>{if(active)setDelivery(undefined)});
    return()=>{active=false};
  },[delivery]);
  async function deliver(){
    const prompt=draft.trim();
    try{
      const uploaded=await uploadAttachments(api,hostId||'',attachments);
      if(!samePairing())return;
      if(action==='queue'){queue.add({task:task.id,topic:topic.id,hostId,prompt,attachments:uploaded});}
      else if(action==='steer'){
        const current=await api<SessionTask>('getTask',{id:task.id});
        if(!samePairing())return;
        if(!current.session.active_turn_id){
          // Refresh the action before retry. A steer must never become a reply on its own.
          await refresh();
          return uiText('thisTurnHasEndedSendAgain');
        }
        recordDelivery(true);await api('steer',{id:task.id,topic:topic.id,prompt,attachments:uploaded,expected_turn_id:current.session.active_turn_id});
      }else {recordDelivery(true);await api('reply',{id:task.id,topic:topic.id,prompt,attachments:uploaded,expected_idle:true});}
      if(!samePairing())return;
      recordDelivery(false);
      if((localStorage.getItem(draftKey)??'')===draft)setDraft('');
      if(nativeMobile?.scope)localStorage.removeItem(attachmentKey);
      draftFiles.delete(deliveryKey);
    }catch(e){
      const message=workspaceError(e);
      if(/^HTTP 4/.test(message))recordDelivery(false);
      if(message.startsWith('HTTP 409')&&samePairing())await refresh();
      return message;
    }
  }
  async function control(action:'run'|'resume'|'stop'){
    setPending(action);setError('');
    try{await api(action,{id:task.id});syncSession.current?.();await refresh()}
    catch(e){setError(workspaceError(e))}
    finally{setPending(undefined)}
  }
  const responseFocus=useRef('');
  async function respond(request:SessionRequestData,response:SessionReply){
    setPending('respond');setError('');
    try{
      if(compact){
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
        kind:'receipt',id:'receipt-'+request.id,
        ...responseReceipt(request.interaction,privateAnswer?null:response),
      };
      const active=document.activeElement?.closest('.session-request');
      if(active?.getAttribute('data-request-id')===request.id||document.activeElement===document.body)responseFocus.current=request.id;
      setRequestRows(rows=>rows.map(row=>row.request.id===request.id?{request,pending:false,receipt}:row));
      syncSession.current?.();
      await refresh();
    }catch(e){
      setError(workspaceError(e));
      try{const current=await api<{requests:SessionRequestData[]}>('requests',{id:task.id});setRequests(current.requests);await refresh()}
      catch(refreshError){setError(workspaceError(refreshError))}
    }finally{setPending(undefined)}
  }
  useLayoutEffect(()=>{
    if(!responseFocus.current)return;
    const next=page.current?.querySelector<HTMLElement>('.session-request')??page.current?.querySelector<HTMLElement>('[data-request-id="'+CSS.escape(responseFocus.current)+'"] .session-receipt');
    next?.focus({preventScroll:true});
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
  },[attentionVisit,attentionRequest,requestRows,events,compact,task.status]);
  function leave(){if(compact&&toolsOpen){setToolsOpen(false);return}if(showingSide){returnToMain();return}close()}
  const predictionTurn=useMemo(()=>{
    if(!visible||hasLater||activeAgent!=='codex'||task.status!=='completed'||task.race_state||task.orchestration_id)return;
    for(let i=events.length-1;i>=0;i--){
      const event=events[i];
      if(event.kind==='completed')return event.payload.turn?.id as string|undefined;
      if(['turn.started','session.ready','session.compact'].includes(event.kind))return;
    }
  },[visible,hasLater,activeAgent,task.status,task.race_state,task.orchestration_id,events]);
  const entries=useMemo(()=>transcript(events,task),[events,task.id,task.prompt,appearance.locale]);
  const latestDiff=entries.filter(entry=>entry.kind==='diff').at(-1)?.sourceEvent??0;
  const liveReceipts=new Map(requestRows.filter(row=>!row.pending).map(row=>['receipt-'+row.request.id,row]));
  const receipts=new Map(entries.filter(entry=>liveReceipts.has(entry.id)).map(entry=>[entry.id,entry]));
  const status=task.status==='completed'?uiText('sessionCompleted'):t(['needs_input','waiting_for_approval','failed','interrupted'].includes(task.status)?'boardNeedsYou':task.status==='queued'?'chatReady':'boardWorking');
  const sessionMeta=<div className="session-meta">
    <span className="session-status" data-status={task.status} title={status}><span>{status}</span></span>
    {!task.race_state&&<GitStatus git={topic.git} details/>}
  </div>;
  const runLabel=task.status==='queued'?t('spaceRun'):
    !inactive&&task.status==='interrupted'?uiText('resume'):
    !inactive&&task.status==='failed'&&!task.session.native_session_id?uiText('retry'):undefined;
  return <section style={{display:visible?undefined:'none','--chat-size':appearance.chatFontSize+'px'} as React.CSSProperties} ref={page} tabIndex={-1} className="session-page" data-expanded={expanded} data-tools-open={toolsOpen} data-parallel={parallel} data-compact={compact} aria-label={t('chatSession')} onKeyDown={e=>{if(e.key==='Escape' && !e.defaultPrevented && !(e.target as Element).closest('.base-popup') && !document.querySelector('[popover]:popover-open')&&!document.querySelector('dialog[open]')&&!document.querySelector('.base-dialog,.base-popup[data-open]')){e.stopPropagation();void leave()}}}>
    <header className="session-header">
      {compact?<div className="mobile-session-heading">
        {navigation}
        <button className="session-back" aria-label={uiText('back')} onClick={leave}><ChevronLeft size={23}/></button>
        <h1>{heading}</h1>
        {!snapshotOnly&&<Menu.Root>
          <Menu.Trigger className="session-back" aria-label={uiText('sessionActions')}><Ellipsis size={21}/></Menu.Trigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}>
            <Menu.Popup className="base-popup agent-picker-menu">
              {mobileClient&&side==='closed'&&!inactive&&task.status!=='queued'&&<Menu.Item nativeButton render={<button type="button"/>} onClick={showSide}><GitBranch size={16}/>{uiText('sideChat')}</Menu.Item>}
              {!mobileClient&&<Menu.Item nativeButton render={<button type="button"/>} onClick={showTerminal}><Terminal size={16}/>{uiText('terminal')}</Menu.Item>}
              <Menu.Item nativeButton render={<button type="button"/>} onClick={()=>{setExpanded(true);setToolsOpen(!toolsOpen)}}>{toolsOpen?uiText('backToChat'):uiText('openTools')}</Menu.Item>
              {running&&<Menu.Item nativeButton render={<button type="button"/>} disabled={busy||!verified} onClick={()=>void control('stop')}>{t('chatStop')}</Menu.Item>}
            </Menu.Popup>
          </Menu.Positioner></Menu.Portal>
        </Menu.Root>}
        <div className="mobile-session-context"><Folder size={15}/><span title={context}>{context}</span></div>
        {sessionMeta}
      </div>:<><div className="session-toolbar">
        <button className="session-back" aria-label={t('chatClose')} title={t('chatClose')} onClick={close}><X size={16}/></button>
        <span className="session-context" title={context}>{context}</span>
        <div className="session-view-actions">
          {expanded&&sessionMeta}
          {side!=='closed'&&!showingSide&&!switches&&<button className="session-back" aria-label={uiText('sideChat')} title={uiText('sideChat')} onClick={showSide}><GitBranch size={16}/></button>}
          {!mobileClient&&<button type="button" className="session-back terminal-toggle" title={uiText('terminal')+' (Ctrl+`)'} aria-label={uiText('terminal')} aria-keyshortcuts="Control+`" aria-pressed={expanded&&toolsOpen&&terminalActive} onClick={showTerminal}><Terminal size={16}/></button>}
          {expanded&&<button className="session-back" aria-label={toolsOpen&&expanded?uiText('hideTools'):uiText('showTools')} title={toolsOpen&&expanded?uiText('hideTools'):uiText('showTools')} aria-pressed={toolsOpen&&expanded} onClick={()=>resizeSession(()=>setToolsOpen(value=>!value))}>{toolsOpen&&expanded?<PanelRightClose size={16}/>:<PanelRight size={16}/>}</button>}
        <button className="session-expand session-back" aria-label={t(expanded?'chatCollapse':'chatExpand')} title={t(expanded?'chatCollapse':'chatExpand')} onClick={()=>resizeSession(()=>{if(expanded&&side==='side')setSide('main');setExpanded(value=>!value)})}>{expanded?<Minimize2 size={16}/>:<Maximize2 size={16}/>}</button></div>
      </div>
      <h1 className="session-topic-title">{heading}</h1>
      {!expanded&&sessionMeta}</>}
      {!snapshotOnly&&sources}{delegations}
    </header>
    {switches&&<ChatSwitch side={showingSide} select={value=>setSide(value?'side':'main')} close={()=>returnToMain(true)}/>}
    <div ref={splitArea} className="session-work-area" data-dragging={dragging} style={{'--chat-split':split+'%'} as React.CSSProperties}><div className="session-chat-pane" hidden={switches&&showingSide}>
    {parallel&&<header className="side-heading"><MessageSquare size={16}/><strong>{uiText('mainChat')}</strong></header>}

    <div className="session-reading">
    <div ref={scroller} tabIndex={-1} className="session-scroll" onTouchMove={()=>{restored.current=true}} onWheel={()=>{restored.current=true}} onScroll={e=>{const el=e.currentTarget;if(el.clientWidth!==dimensions.current.width||el.clientHeight!==dimensions.current.height)return;if(el.scrollTop<120)void earlier.current().catch(e=>setError(workspaceError(e)));stick.current=el.scrollHeight-el.scrollTop-el.clientHeight<=2&&!hasLater;
      historyStart.current=stick.current?undefined:el.querySelector<HTMLElement>('.session-entry-anchor')?.dataset.readingId;
      if(compact&&(!position||restored.current))readingAnchor.current=rememberPosition(el,positionKey,stick.current)}}><div className="session-transcript" onClickCapture={e=>{
      const target=e.target as HTMLElement;
      if(!target.closest('summary,button'))return;
      const step=target.closest<HTMLDetailsElement>('details[data-event-entry]');
      const duration=target.closest('.chat-duration');
      if(duration||step){
        // Pause bottom-follow before a refresh can race the disclosure's layout.
        const node=scroller.current!;
        stick.current=false;
        if(step?.open||duration?.getAttribute('aria-expanded')==='true'){
          requestAnimationFrame(()=>{stick.current=node.scrollHeight-node.scrollTop-node.clientHeight<=2&&!hasLater});
          return;
        }
        if(duration)return;
      }
      const id=step?.dataset.eventEntry??target.closest<HTMLElement>('[data-reading-id]')?.dataset.readingId;
      if(!id)return;
      const groupIds=new Set([id]);
      if(!step)target.closest('.activity-group')?.querySelectorAll<HTMLElement>('[data-event-entry]').forEach(n=>groupIds.add(n.dataset.eventEntry!));
      const source=Number(step?.dataset.sourceEvent);
      for(const row of events)if(row.cacheDetail&&(row.id===source||transcript([row],task).some(entry=>groupIds.has(entry.id))))void detail.current(row.id).catch(err=>setError(workspaceError(err)));
    }}>
      {hasEarlier&&<button type="button" className="session-history-sentinel" onClick={()=>void earlier.current().catch(e=>setError(workspaceError(e)))}>{uiText('earlierMessages')}</button>}
      <SessionTranscript anchor={jumpAnchor??position?.id} firstRenderedGroup={historyStart.current} entries={receipts.size?entries.filter(entry=>!receipts.has(entry.id)):entries} agent={activeAgent} loadFile={loadFile} open={(item,onError)=>openArtifact(item,onError,true)}/>
      {!hasLater&&verified&&raceAction}
      {hasLater&&<button type="button" className="session-history-sentinel" onClick={()=>void later.current().catch(e=>setError(workspaceError(e)))}>{uiText('newerMessages')}</button>}
      {snapshotOnly&&<p role="status" className="session-error">{uiText('connectSessionHost')}</p>}
      {!snapshotOnly&&runLabel&&<button className="chat-run" disabled={busy||!verified} aria-busy={pending==='run'||pending==='resume'}
        onClick={()=>void control(task.status==='interrupted'?'resume':'run')}>
        <span>{runLabel}</span>
        {(pending==='run'||pending==='resume')&&<LoaderCircle className="spin" size={16}/>}
      </button>}
      {cachedAttention&&!verified&&!requests.length&&<div className="chat-approval" role="status">{cachedAttention}</div>}
      <div className="session-requests">{requestRows.map(row=>{
        const {request}=row;
        if(row.pending)return <SessionRequest key={request.id+JSON.stringify(request.interaction)} {...{request,respond,busy}} hasMobileStop={Boolean(compact&&running)} verified={verified}/>;
        const id='receipt-'+request.id;
        const receipt=receipts.get(id)||row.receipt||{id,kind:'receipt',text:'',status:'unavailable'};
        return <div key={request.id} data-reading-id={id} data-request-id={request.id}><SessionReceipt entry={receipt} live/></div>;
      })}</div>
    </div></div>
    <TurnNavigator entries={entries} scroller={scroller} jump={jumpToTurn}/>
    </div>
    {!snapshotOnly&&!inactive&&<div className="session-compose-wrap">{unconfirmed&&!busy&&<div role="status" className="session-queue">{uiText('previousDeliveryIsUnconfirmed')}<button type="button" disabled={!verified} onClick={event=>{
      recordDelivery(false);setError('');
      if(!compact||event.detail===0)composer.current?.focus({preventScroll:true});
    }}>{uiText('iCheckedTheConversation')}</button></div>}{queued.length>0&&<div className="session-queue" aria-label={uiText('queue')}>{queued.map(m=><div key={m.id}><ListPlus size={14}/><span>{m.prompt}{m.state==='sending'&&<small role="status">{uiText('sending')}</small>}{m.error&&<small role="alert">{m.error}</small>}</span><button type="button" disabled={m.state==='sending'||busy||attachments.length+(m.attachments?.length||0)>8} aria-label={uiText('restoreQueuedMessage')} onClick={()=>{setDraft([draft,m.prompt].filter(Boolean).join('\n'));setAttachments(list=>[...list,...(m.attachments||[])]);queue.remove(m.id)}}><CornerUpRight size={14}/></button></div>)}</div>}{(error||readError)&&<p className="session-error" role="alert">{error||readError}</p>}<form className="session-compose" onSubmit={e=>{e.preventDefault();void send()}}>
      <input ref={attachmentInput} type="file" multiple hidden onChange={e=>{attach(e.currentTarget.files);e.currentTarget.value=''}}/>
      {attachments.length>0&&<div ref={tray} className="session-attachments">{attachments.map((item,i)=>
        <div className="session-attachment" key={i}>
          {item.file?.type.startsWith('image/')
            ?<span className="attachment-thumbnail"><AttachmentThumbnail file={item.file}/></span>
            :<FileText size={14}/>}
          <AttachmentName name={item.name} files={attachments} notice={needsFile(item)?uiText('selectAgain'):''}/>
          <button type="button" disabled={busy} aria-label={uiText('removePrefix')+item.name} onClick={e=>{
            if(i===attachments.length-1)focusBesideAttachment(e.currentTarget);
            if(error===uiText('upTo8Attachments8MiBEach'))setError('');
            setAttachments(list=>list.filter((_,n)=>n!==i));
          }}><X size={13}/></button>
        </div>)}</div>}
      <ComposerInput key={draftKey+':'+activeAgent} composer={composer} api={api} agent={activeAgent} taskId={task.id}
        draft={draft} setDraft={setDraft} send={()=>void send()} openSide={()=>startSide()} compact={compact} disabled={task.status==='queued'}
        label={t('chatMessage')} paste={event=>{if(!busy)pasteImages(event,attach)}} turn={predictionTurn}/>
      <div className="session-compose-actions">
        <button type="button" className="session-attach" disabled={busy||(!missingAttachments&&attachments.length>=8)} aria-label={uiText('attachFiles')} title={uiText('attachFiles')} onClick={()=>attachmentInput.current?.click()}><Plus size={22}/></button>
        <SessionConfiguration id={task.id} api={api} options={agentOptions} autoSwitch={task.session.auto_switch}
          visible={visible} sending={pending==='send'} saving={savingConfig} setSaving={setSavingConfig}/>
        <ContextWindow compact={compact} key={task.id} usage={contextUsage} id={task.id} api={api} onCompacted={contextCompacted}/>
        <div className="session-send-actions">
          <VoiceInput compact onSetup={openVoiceSettings} deviceId={localStorage.getItem('cala.voice.microphone')||''} key={task.id} disabled={busy||task.status==='queued'} onText={text=>setDraft([draft,text].filter(Boolean).join(' '))}/>
          <button type={showStop?'button':'submit'} className={showStop?'chat-stop':'chat-send'}
            disabled={showStop?busy||!verified:!canSend} aria-busy={pending==='stop'||pending==='send'}
            aria-label={pending==='send'?uiText('sending'):actionLabel} title={actionLabel}
            onClick={e=>{
              if(!showStop){lastSendClick.current=e.timeStamp;return}
              // WebKit reports both taps as single clicks when Queue flips to Stop.
              if(e.detail===0||(e.detail===1&&e.timeStamp-lastSendClick.current>=300))void control('stop');
            }}
            onPointerDown={e=>{if(e.pointerType==='touch'&&document.activeElement===composer.current)e.preventDefault()}}>
            <ArrowUp size={20}/>
            <Square size={13} fill="currentColor"/>
            {(pending==='stop'||pending==='send')&&<LoaderCircle size={18} className="spin"/>}
          </button>
        </div>
      </div>
    </form></div>}
    </div>
    <div className="session-divider" role="separator" aria-orientation="vertical" aria-label={t('toolsResize')} aria-valuemin={30} aria-valuemax={65} aria-valuenow={split} tabIndex={parallel||expanded&&toolsOpen?0:-1}
      onPointerDown={e=>{if(e.button!==0)return;dragStart.current={x:e.clientX,split};e.currentTarget.setPointerCapture(e.pointerId);setDragging(true)}}
      onPointerMove={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId)&&splitArea.current)resize(dragStart.current.split+(e.clientX-dragStart.current.x)/splitArea.current.clientWidth*100)}}
      onPointerUp={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId)}} onLostPointerCapture={()=>setDragging(false)}
      onDoubleClick={()=>resize(parallel?56:compact?58:34)} onKeyDown={e=>{if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();resize(split+(e.key==='ArrowRight'?2:-2))}else if(e.key==='Home'||e.key==='End'){e.preventDefault();resize(e.key==='Home'?30:65)}}}/>
    {side!=='closed'&&<SideChat chat={chat} agent={activeAgent} visible={visible&&showingSide} parallel={parallel}
      collapse={()=>returnToMain()} close={()=>returnToMain(true)} {...contentProps}/>}
    <SessionTools rootCache={fileRoot} terminalRequest={terminalRequest} onTerminalActive={setTerminalActive} api={api} taskId={task.id} artifact={artifact} contentProps={contentProps} appearance={appearance} onEmpty={()=>resizeSession(()=>{setToolsOpen(false);requestAnimationFrame(()=>scroller.current?.focus({preventScroll:true}))})}
      visible={visible&&expanded&&toolsOpen} changeVersion={task.status+':'+latestDiff} compact={compact} onAnnotate={inactive?undefined:feedback=>{
        setDraft([draft,feedback].filter(Boolean).join('\n\n'));
        if(compact)hideTools();
        requestAnimationFrame(()=>{if(!compact)composer.current?.focus({preventScroll:true})});
      }}/>
    </div>
    {visible&&picture&&<SessionImageDialog image={picture} closed={()=>setPicture(undefined)}/>}
  </section>;
}
