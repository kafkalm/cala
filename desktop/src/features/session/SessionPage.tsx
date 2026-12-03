import type {SessionReply} from './transcript';
import {useSendMode,useSessionQueue} from './SessionMessaging';
import {SessionConfiguration} from './SessionConfiguration';
import {SessionRequest} from './SessionRequest';
import {PREVIEW_SESSION_ID,previewQuestion,previewSessionEntries} from './previewSession';
import React,{useCallback,useEffect,useMemo,useRef,useState} from 'react';
import {X,ListPlus,CornerUpRight,ArrowUp,ChevronDown,Square,Terminal,Maximize2,Minimize2} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {Topic} from '../topics/topic';
import {SessionTranscript,type FileContent} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionTools} from './SessionTools';
import {sessionMotion} from '../../ui/sessionMotion';
import {transcript,type SessionTask,type SessionEvent,type ChatEntry} from './transcript';

const demoTaskNames = {
  TRIAGE_AGENT:'chatTaskTriage', ARCHITECT_SIM:'chatTaskArchitecture', COST_MODELER:'chatTaskCost',
  PROTO_AGENT:'chatTaskPrototype', API_CORE:'chatTaskApi', DB_MIGRATION:'chatTaskDatabase',
  UNIT_TESTS:'chatTaskTests', INFRA_GUARD:'chatTaskBudget', LOAD_BALANCER:'chatTaskCapacity', CORE_BUILDER:'chatTaskDiff',
} as const;

export function sessionTasks(topic:{id:string;presentation?:Topic},tasks:SessionTask[],t:Appearance['t']):SessionTask[]{
  return topic.presentation?[...topic.presentation.sessions.map(s=>({id:topic.id+'-'+s.id,topic_id:topic.id,title:s.name in demoTaskNames?t(demoTaskNames[s.name as keyof typeof demoTaskNames]):s.name.replaceAll('_',' '),status:s.status==='BLOCKED'?'needs_input':s.status==='DONE'?'completed':'running',timing:s.timing,usage:s.usage,attention:s.attention,session:{agent:s.agent||'codex',model:s.model,reasoning_effort:s.reasoning_effort}})),...tasks]:tasks;
}
interface Props {compact:boolean;hostId?:string;attentionVisit?:number; appearance:Appearance; topic:{id:string;title:string;presentation?:Topic}; project:string; task:SessionTask; api:<T>(op:string,args?:unknown)=>Promise<T>; refresh:()=>Promise<void>; close:()=>void}
export function SessionPage({compact,appearance,topic,project,task,api,refresh,close,attentionVisit=0,hostId=''}:Props){
  const {t}=appearance, demo=topic.presentation;
  const [sendMode]=useSendMode(),queue=useSessionQueue();
  const queued=queue.messages.filter(m=>m.task===task.id&&m.hostId===hostId);
  const [canSteer,setCanSteer]=useState<boolean>();
  useEffect(()=>{let active=true;setCanSteer(undefined);api<{agents:{id:string;capabilities:{steer:boolean}}[]}>('agents').then(r=>{if(active)setCanSteer(r.agents.find(p=>p.id===task.session.agent)?.capabilities.steer===true)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[task.session.agent]);
  const walkthrough=!window.calaSpaces&&topic.id===PREVIEW_SESSION_ID;
  const topicName=demo?.titleKey?t(demo.titleKey):topic.title;
  const [expanded,setExpanded]=useState(false);
  const [artifact,setArtifact]=useState<SessionArtifact>();
  const apiRef=useRef(api);apiRef.current=api;
  const loadFile=useCallback((path:string)=>apiRef.current<FileContent>('sessionFile',{id:task.id,path}),[task.id]);
  async function openArtifact(value:SessionArtifact){
    try{
      if(value.path&&!value.src&&value.text===undefined&&value.kind!=='diff'){
        const file=await loadFile(value.path);value={...value,...file,kind:file.mime.startsWith('image/')?'image':file.mime.includes('markdown')?'markdown':'file'};
      }else if(value.kind==='file'&&/\.md$/i.test(value.name))value={...value,kind:'markdown'};
      sessionMotion(()=>{setArtifact(value);setExpanded(true)},'resize');
    }catch(e){setError(String(e))}
  }
  const contentProps={zh:appearance.locale==='zh-CN',open:openArtifact,loadFile};
  const [split,setSplit]=useState(42),[dragging,setDragging]=useState(false);
  const splitArea=useRef<HTMLDivElement>(null);
  const dragStart=useRef({x:0,split:42});
  const resize=(value:number)=>setSplit(Math.min(65,Math.max(30,value)));
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  const [events,setEvents]=useState<SessionEvent[]>([]),[requests,setRequests]=useState<any[]>([]);
  const [local,setLocal]=useState<Record<string,ChatEntry[]>>(()=>window.calaSpaces?{}:JSON.parse(localStorage.getItem('cala.preview.chat.'+topic.id)||'{}'));
  const [decisions,setDecisions]=useState<Record<string,SessionReply|null>>(()=>window.calaSpaces?{}:JSON.parse(localStorage.getItem('cala.preview.replies.'+topic.id)||'{}'));
  async function decide(reply:SessionReply|null){setBusy(true);try{await api('reviewDemoTask',{topic:topic.id,id:task.id,reply});const next={...decisions,[task.id]:reply};setDecisions(next);localStorage.setItem('cala.preview.replies.'+topic.id,JSON.stringify(next));await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  const draftKey='cala.session.draft.'+(window.calaSpaces?'host.':'preview.')+(task?.id||topic.id);
  const [drafts,setDrafts]=useState<Record<string,string>>({});
  const draft=drafts[draftKey] ?? localStorage.getItem(draftKey) ?? '';
  function setDraft(value:string){setDrafts(old=>({...old,[draftKey]:value}));if(value)localStorage.setItem(draftKey,value);else localStorage.removeItem(draftKey)}
  const page=useRef<HTMLElement>(null),scroller=useRef<HTMLDivElement>(null),stick=useRef(true),composer=useRef<HTMLTextAreaElement>(null);
  const running=task && ['running','waiting_for_approval','needs_input'].includes(task.status);
  const activeAgent=task.session.agent;
  const action=running?(sendMode==='queue'||!canSteer?'queue':'steer'):'reply';
  const sendLabel=action==='steer'?'Steer':action==='queue'?'Queue':t('chatSend');
  useEffect(()=>{const previous=document.activeElement as HTMLElement;page.current?.focus();return()=>{previous?.focus()}},[]);
  useEffect(()=>{const board=document.querySelector<HTMLElement>('.board-viewport');if(board)board.inert=expanded;return()=>{if(board)board.inert=false}},[expanded]);
  useEffect(()=>{
    if(demo||!task||!window.calaSpaces)return;
    let cancelled=false,cursor=0,timer:ReturnType<typeof setTimeout>;
    setEvents([]);setRequests([]);
    async function poll(){try{
      let batch:{events:SessionEvent[];next_cursor:number};
      do{batch=await api('events',{after:cursor});if(cancelled)return;cursor=batch.next_cursor;const incoming=batch.events.filter(e=>e.task_id===task!.id);setEvents(old=>[...old,...incoming]);}while(batch.events.length===500);
      const result=await api<{requests:any[]}>('requests',{id:task!.id});if(!cancelled){setRequests(result.requests)}
    }catch(e){if(!cancelled)setError(String(e))}finally{if(!cancelled)timer=setTimeout(poll,1500)}}
    void poll();return()=>{cancelled=true;clearTimeout(timer)};
  },[task?.id]);
  useEffect(()=>{if(stick.current && scroller.current && !walkthrough)scroller.current.scrollTop=scroller.current.scrollHeight;},[events,local,requests]);

  useEffect(()=>{if(window.calaSpaces)return;const sync=()=>setLocal(JSON.parse(localStorage.getItem('cala.preview.chat.'+topic.id)||'{}'));window.addEventListener('cala:preview-message',sync);return()=>window.removeEventListener('cala:preview-message',sync)},[topic.id]);
  async function send(){
    const prompt=draft.trim();if(!prompt||busy||(running&&canSteer===undefined))return;setBusy(true);setError('');
    try{
      if(action==='queue'){queue.add({task:task.id,topic:topic.id,hostId,prompt});}
      else if(action==='steer'){
        const current=await api<SessionTask>('getTask',{id:task.id});
        if(!current.session.active_turn_id)throw Error(appearance.locale==='zh-CN'?'当前轮已结束，请再次发送。':'This turn has ended. Send again.');
        await api('steer',{id:task.id,topic:topic.id,prompt,expected_turn_id:current.session.active_turn_id});
      }else {await api('reply',{id:task.id,topic:topic.id,prompt,expected_idle:true});}
      setDraft('');stick.current=true;await refresh();
    }catch(e){setError(String(e))}finally{setBusy(false);composer.current?.focus()}
  }
  async function run(){setBusy(true);setError('');try{await api('run',{id:task!.id});await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  async function stop(){setBusy(true);try{await api('stop',{id:task!.id});await refresh()}catch(e){setError(String(e))}finally{setBusy(false)}}
  async function respond(request:any,response:unknown){setBusy(true);setError('');try{await api('respond',{id:task!.id,request:request.id,response});setRequests(old=>old.filter(r=>r.id!==request.id));await refresh()}catch(e){setError(String(e));try{const current=await api<{requests:any[]}>('requests',{id:task.id});setRequests(current.requests);await refresh()}catch(refreshError){setError(String(refreshError))}}finally{setBusy(false)}}
  useEffect(()=>{
    if(!attentionVisit)return;
    const activity=['failed','interrupted'].includes(task.status)?Array.from(page.current?.querySelectorAll<HTMLDetailsElement>('.chat-activity')||[]).at(-1):undefined;
    if(activity){activity.open=true;activity.tabIndex=-1}
    const target=page.current?.querySelector<HTMLElement>('.chat-approval')||activity||composer.current;
    if(target){stick.current=false;target.scrollIntoView({block:'center'});target.focus({preventScroll:true})}
  },[attentionVisit,requests.length]);
  function leave(){if(compact&&expanded){setExpanded(false);return}sessionMotion(close,'close')}
  const index=demo?.sessions.findIndex(s=>topic.id+'-'+s.id===task.id)??-1;
  const demoSession=demo?.sessions[index];
  const entries=useMemo(()=>demo?[]:transcript(events,task),[demo,events,task]);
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
  return <section ref={page} tabIndex={-1} className="session-page" data-expanded={expanded} data-compact={compact} aria-label={t('chatSession')} onKeyDown={e=>{if(e.key==='Escape' && !e.defaultPrevented && !(e.target as Element).closest('.base-popup') && !document.querySelector('[popover]:popover-open')&&!document.querySelector('dialog[open]')&&!document.querySelector('.base-dialog')){e.stopPropagation();void leave()}}}>
    <header className="session-header">
      <div className="session-toolbar">
        <button className="session-back" aria-label={t('chatClose')} title={t('chatClose')} onClick={()=>void leave()}><X size={16}/></button>
        <span className="session-context" title={topicName}>{topicName}</span>
        <button className="session-expand session-back" aria-label={t(expanded?'chatCollapse':'chatExpand')} title={t(expanded?'chatCollapse':'chatExpand')} onClick={()=>sessionMotion(()=>setExpanded(value=>!value),'resize')}>{expanded?<Minimize2 size={16}/>:<Maximize2 size={16}/>}</button>
      </div>
      <h1 className="session-topic-title">{task.title}</h1>
      <div className="session-meta"><span className="session-status" data-status={task.status}>{status}</span></div>
    </header>
    <div ref={splitArea} className="session-work-area" data-dragging={dragging} style={{'--chat-split':split+'%'} as React.CSSProperties}><div className="session-chat-pane">

    <div ref={scroller} className="session-scroll" onScroll={e=>{const el=e.currentTarget;stick.current=el.scrollHeight-el.scrollTop-el.clientHeight<80}}><div className="session-transcript">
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
      <SessionTranscript entries={entries} agent={activeAgent} {...contentProps}/>
      {window.calaSpaces&&task?.status==='queued'&&<button className="chat-run" disabled={busy} onClick={()=>void run()}>{t('spaceRun')}</button>}
      <SessionTranscript entries={local[task.id]||[]} agent={activeAgent} {...contentProps}/>
      {requests.map(request=><SessionRequest key={request.id} {...{request,respond,busy}} zh={contentProps.zh}/>)}
    </div></div>
    <div className="session-compose-wrap">{queued.length>0&&<div className="session-queue" aria-label="Queue">{queued.map(m=><div key={m.id}><ListPlus size={14}/><span>{m.prompt}{m.state==='paused'&&<small role="alert">{m.error}</small>}</span><button type="button" disabled={m.state==='sending'} aria-label={appearance.locale==='zh-CN'?'撤回排队消息':'Restore queued message'} onClick={()=>{setDraft([draft,m.prompt].filter(Boolean).join('\n'));queue.remove(m.id)}}><CornerUpRight size={14}/></button></div>)}</div>}{error&&<p className="session-error" role="alert">{error}</p>}<form className="session-compose" onSubmit={e=>{e.preventDefault();void send()}}>
      <textarea ref={composer} disabled={Boolean(window.calaSpaces&&task?.status==='queued')} rows={2} aria-label={t('chatMessage')} placeholder={t('chatMessage')} value={draft} onChange={e=>setDraft(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();if(!e.nativeEvent.isComposing&&e.nativeEvent.keyCode!==229)void send()}}}/>
      <div className="session-compose-actions"><SessionConfiguration id={task.id} api={api} locale={appearance.locale}/><div>{window.calaSpaces&&running&&<button type="button" className="chat-stop" disabled={busy} aria-label={t('chatStop')} title={t('chatStop')} onClick={()=>void stop()}><Square size={14}/></button>}<button className="chat-send" disabled={busy||!draft.trim()||(running&&canSteer===undefined)||Boolean(window.calaSpaces&&task?.status==='queued')} aria-label={sendLabel} title={sendLabel}>{action==='steer'?<CornerUpRight size={18}/>:action==='queue'?<ListPlus size={18}/>:<ArrowUp size={18}/>}</button></div></div>
    </form></div>
    </div>
    <div className="session-divider" role="separator" aria-orientation="vertical" aria-label={t('toolsResize')} aria-valuemin={30} aria-valuemax={65} aria-valuenow={split} tabIndex={expanded?0:-1}
      onPointerDown={e=>{if(e.button!==0)return;dragStart.current={x:e.clientX,split};e.currentTarget.setPointerCapture(e.pointerId);setDragging(true)}}
      onPointerMove={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId)&&splitArea.current)resize(dragStart.current.split+(e.clientX-dragStart.current.x)/splitArea.current.clientWidth*100)}}
      onPointerUp={e=>{if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId)}} onLostPointerCapture={()=>setDragging(false)}
      onDoubleClick={()=>resize(42)} onKeyDown={e=>{if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();resize(split+(e.key==='ArrowRight'?2:-2))}else if(e.key==='Home'||e.key==='End'){e.preventDefault();resize(e.key==='Home'?30:65)}}}/>
    <SessionTools artifact={artifact} contentProps={contentProps} appearance={appearance} title={task.title} summary={demo?t(demo.summaryKey,{project}):''} logs={demoSession?.logs||[]} demo={Boolean(demo)} expanded={expanded} compact={compact} onAnnotate={feedback=>{
      setDraft([draft,feedback].filter(Boolean).join('\n\n'));
      if(compact)setExpanded(false);
      else requestAnimationFrame(()=>composer.current?.focus({preventScroll:true}));
    }}/>
    </div>
  </section>;
}
