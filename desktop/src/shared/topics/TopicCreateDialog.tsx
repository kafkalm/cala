import {topicAgentChoice,type ProjectSummary} from '../projects/project';
import {ProjectHistory} from './ProjectHistory';
import {createPortal} from 'react-dom';
import {CriteriaPicker,currentCriteria,type Discussion,type DiscussionProps,type Proposal} from './Criteria';
import {BranchPicker} from './BranchPicker';
import {chord,mac,primary} from '../shortcuts';
import {titleFromPrompt} from './topicTitle';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {readCommander} from '../../api/projectExecution';
import {workspaceError} from '../../api/workspace';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {scopedKey,offlineDrafts} from '../../api/offline';
import {meshTarget,entryName,defaultHost} from '../../api/mesh';
import {canManageDevices} from '../../api/host';
import {newId} from '../../ui/newId';
import {ComposerInput} from '../session/ComposerInput';
import {CreationAttachments} from './CreationAttachments';
import {DraftReferences} from '../session/QuotedReferences';
import type {MessageReference} from '../session/references';
import {needsFile,uploadAttachments,type DraftAttachment} from '../../api/attachments';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {ChevronLeft,ChevronRight,Command,CornerDownLeft,FolderOpen,History,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {ExecutionOptions,RaceFields,RaceInfo,raceLabel,type RaceSource} from './RaceFields';
import {selection,entriesFor,type RaceEntry,type RaceKind} from './raceDraft';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,useAgentAccess,type AgentSelection} from './AgentPicker';
import type {ForkSource,SessionTask} from '../session/transcript';
export type TopicProject=ProjectSummary & {card_extensions?:string[];card_extension_zones?:import('./cardExtensionModel').ZoneMap;deviceName?:string};
export type CreatedTopic={race?:string;topic:{id:string;project_id:string;title:string};task:SessionTask};
const createShortcut=primary+'+Enter';
function restoreFiles(key:string):DraftAttachment[]{
  const uploaded:DraftAttachment[]=JSON.parse(offlineDrafts()?.getItem(key+'.uploaded')||'[]');
  const names:string[]=JSON.parse(offlineDrafts()?.getItem(key+'.files')||'[]');
  // Existing drafts store receipts first and repeat their names in the file list.
  for(const file of uploaded){
    const i=names.indexOf(file.name);
    if(i!==-1)names.splice(i,1);
  }
  return [...uploaded,...names.map(name=>({name}))];
}
export function TopicCreateDialog({DiscussionView,voiceSettings,openExisting,branchSheet,foldExecution,multiline,appearance,api,projects,initialProject,initialHost='',initialPrompt='',initialReferences,initialFiles,onBackToForward,source,destination,paused=false,close,created}: {DiscussionView:React.ComponentType<DiscussionProps>;voiceSettings:()=>void;openExisting?:(host:string,topic:string,task:string,project:string)=>void;branchSheet?:boolean;foldExecution?:boolean;multiline?:boolean;paused?:boolean;source?:RaceSource;destination?:{sessions:SessionTask[];fork?:ForkSource;prompt?:string;promptTask?:string;id:string;title:string;racing:boolean;start:(task:SessionTask)=>void};appearance:Appearance;api:WorkspaceApi;projects:TopicProject[];initialProject:string;initialHost?:string;initialPrompt?:string;initialReferences?:MessageReference[];initialFiles?:DraftAttachment[];onBackToForward?:(state:{references:MessageReference[];prompt:string;files:DraftAttachment[]})=>void;close:()=>void;created:(result:CreatedTopic,hostId:string)=>void}){

  if (!initialHost) initialHost=defaultHost();
  const autoPrompt=useRef(false);
  const [history,showHistory]=useState(false);
  const [references,setReferences]=useState<MessageReference[]>(()=>initialReferences??[]);
  const [parent,setParent]=useState(destination?.fork);
  const pinned=destination?.fork?.turn?destination.fork:undefined;
  const candidates:ForkSource[]=destination?.sessions.filter(s=>s.status==='completed'&&s.race_state!=='inactive'&&s.id!==pinned?.id)??[];
  if(pinned)candidates.unshift(pinned);
  if(parent&&!candidates.some(t=>t.id===parent.id))candidates.unshift(parent);
  const promptTask=source?.promptTask??destination?.promptTask;
  const draftKey=scopedKey(destination?'sessionDraft.'+initialHost+'.'+destination.id+(destination.fork?'.'+destination.fork.id+(pinned?.turn?'.'+pinned.turn.event:''):''):'topicDraft.'+initialHost+'.'+(source?.id||initialProject));
  const discussionKey=draftKey+'.discussion';
  const [saved]=useState<{
    discussion:Discussion;prompt:string;kind:RaceKind;entries:RaceEntry[];
    automatic:boolean;branch:string;files:DraftAttachment[];project:string;hostId:string;parent?:string
  }|undefined>(()=>{
    const data=JSON.parse(localStorage.getItem(discussionKey)||'null');
    if(!data||initialPrompt&&initialPrompt!==data.prompt||data.parent!==destination?.fork?.id)return;
    return data;
  });
  const [hostId,setHostId]=useState(saved?.hostId??initialHost),[project,setProject]=useState(saved?.project??initialProject);
  const [text,updatePrompt]=useState(()=>
    initialPrompt||saved?.prompt||offlineDrafts()?.getItem(draftKey)||(source?.promptTask?undefined:'')
  );
  const prompt=text??'',restoring=text===undefined;
  function setPrompt(value:string){
    autoPrompt.current=false;
    updatePrompt(value);
    offlineDrafts()?.setItem(draftKey,value);
  }
  const [agent,setAgent]=useState<AgentSelection>({agent:'codex'}),[commander,setCommander]=useState<AgentSelection>();
  const [kind,setKind]=useState<RaceKind>(saved?.kind??(source?.commander?'worker':source?.orchestrate?'team':'individual'));
  const [racing,setRacing]=useState(!!source||!!saved),[automatic,judge]=useState(saved?.automatic??false);
  const [individuals,setIndividuals]=useState<RaceEntry[]|undefined>(saved?.kind!=='team'?saved?.entries:undefined);
  const [teams,setTeams]=useState<RaceEntry[]|undefined>(saved?.kind==='team'?saved.entries:undefined);
  const [discussion,setDiscussion]=useState<Discussion|undefined>(saved?.discussion);
  const [review,setReview]=useState(false);
  const drafting=useRef('');
  function choosePlanner(agent?:AgentSelection){
    setDiscussion(agent?{agent,history:[],feedback:'',context:''}:undefined);
    localStorage.removeItem(discussionKey);
    setError('');
  }
  const options=useAgentAccess(api,hostId);
  const installed=options.installed.ids;
  const team=kind==='team',multi=team&&!racing;
  const lead=source?.lead??commander;
  const draft=team?teams:individuals;
  const entries=draft??entriesFor(agent,team?lead??null:null,parent?[]:installed??[]);
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  useEffect(()=>{
    if(!restoring||!promptTask)return;
    let current=true;
    // A slow read must never replace edits, even if the user cleared the input.
    api<SessionTask>('getTask',{id:promptTask,hostId:initialHost})
      .then(task=>{if(current)updatePrompt(typed=>typed??task.prompt??'')})
      .catch(e=>{
        if(!current)return;
        setError(workspaceError(e));
        updatePrompt(typed=>typed??'');
      });
    return()=>{current=false};
  },[api,promptTask,initialHost,restoring]);
  const [files,setFiles]=useState<DraftAttachment[]>(()=>initialFiles?.length?initialFiles:saved?.files??restoreFiles(draftKey));
  function selectFiles(next:DraftAttachment[]){
    setError('');
    setFiles(next);
    offlineDrafts()?.setItem(draftKey+'.files',JSON.stringify(next.map(f=>f.name)));
    offlineDrafts()?.setItem(draftKey+'.uploaded',JSON.stringify(next.filter(f=>f.id)));
  }
  const submission=useRef<{body:string;key:string}|undefined>(JSON.parse(offlineDrafts()?.getItem(draftKey+'.submission')||'null'));
  // The board already scopes projects to the active Space and qualifies IDs by host.
  const hosts=new Map<string,string>();
  const available:TopicProject[]=[];
  for(const item of projects){
    const ref=workspaceRef(item.id);
    if(ref.hostId&&(canManageDevices()||meshTarget(ref.hostId)))hosts.set(ref.hostId,item.deviceName||ref.hostId);
    if(ref.hostId===hostId)available.push({...item,id:ref.id});
  }
  const selected=available.find(item=>item.id===project);
  const [branch,setBranch]=useState(saved?.branch??'');
  const canChooseBranch=!!selected&&!parent&&!source;
  const previousProject=useRef({hostId,project});
  useEffect(()=>{
    if(previousProject.current.hostId===hostId&&previousProject.current.project===project)return;
    previousProject.current={hostId,project};
    setBranch('');setTeams(undefined);setIndividuals(undefined);choosePlanner();
  },[hostId,project]);
  const projectAgent=topicAgentChoice(selected);
  function switchHost(next:string){
    if(next===hostId)return;
    const first=projects.find(item=>workspaceRef(item.id).hostId===next);
    setHostId(next);
    setProject(next===initialHost?initialProject:first?workspaceRef(first.id).id:'');
  }
  useEffect(()=>{
    setError('');
    if(!selected)return;
    setAgent(selection(parent?.session)??source?.agent??projectAgent);
  },[project,hostId,Boolean(selected)]);
  useLayoutEffect(()=>{
    setCommander(undefined);
    if(!selected||paused||source?.lead)return;
    let current=true;
    readCommander(api,hostId,project)
      .then(data=>{if(current)setCommander(data?{...data,model:data.model??undefined}:projectAgent)})
      .catch(e=>{if(current){setCommander(projectAgent);setError(workspaceError(e))}});
    return()=>{current=false};
  },[api,project,hostId,Boolean(selected),paused,source?.lead]);
  const loadingRoster=racing&&!draft&&!installed&&!options.installed.error;
  const loadingCommander=team&&!!selected&&!lead&&(!racing||!draft);
  const preparing=restoring||loadingRoster||loadingCommander;
  const fields=useRef<HTMLDivElement>(null),previousHeight=useRef(0),resize=useRef<Animation>(null);
  useLayoutEffect(()=>{
    const panel=fields.current;
    if(!panel||!previousHeight.current)return;
    // Reverse from the visible height, even if the roster arrived during the slide.
    const from=resize.current?.playState==='running'?panel.offsetHeight:previousHeight.current;
    resize.current?.cancel();
    const to=panel.offsetHeight;
    previousHeight.current=preparing?to:0;
    if(from===to||matchMedia('(prefers-reduced-motion:reduce)').matches)return;
    resize.current=panel.animate([{height:from+'px'},{height:to+'px'}],{
      duration:280,easing:'cubic-bezier(.22,1,.36,1)'
    });
  },[kind,racing,preparing]);
  const [uploading,setUploading]=useState(false);
  const missing=(choice:AgentSelection)=>installed&&!installed.includes(choice.agent);
  const missingAgent=racing
    ?entries.some(entry=>missing(entry.agent)||team&&missing(entry.worker))
    :missing(agent)||multi&&lead&&missing(lead);
  const promptOptional=files.length>0||references.length>0||!!parent&&racing&&entries.every(e=>e.prompt?.trim());
  const blocked=busy||preparing||missingAgent||!selected||files.some(needsFile)||(!prompt.trim()&&!promptOptional);
  const planner=racing?discussion?.agent:undefined;
  const ready=discussion&&!!currentCriteria(discussion).length&&!discussion.feedback.trim()&&!!discussion.base;
  function cancelDraft(){
    const id=drafting.current;
    drafting.current='';setBusy(false);setUploading(false);
    if(id)void api('cancelCriteria',{hostId,id}).catch(()=>{});
  }
  useEffect(()=>()=>{
    const id=drafting.current;
    drafting.current='';
    if(id)void api('cancelCriteria',{hostId,id}).catch(()=>{});
  },[hostId]);
  useEffect(()=>{
    if(discussion?.context&&review){
      localStorage.setItem(discussionKey,JSON.stringify({discussion,prompt,kind,entries,automatic,branch,files,project,hostId,parent:parent?.id}));
    }
  },[discussion,review]);
  async function submit(action:'create'|'discuss'|'send'|'confirm',criteriaAgent=planner){
    if(blocked||drafting.current||action==='confirm'&&!ready)return;
    const discuss=action==='discuss'||action==='send';
    if(discuss&&!criteriaAgent)return;
    if(action==='create'&&planner)return;
    setBusy(true);setError('');
    const request_id=discuss?newId():'';
    drafting.current=request_id;
    const title=titleFromPrompt(prompt||references[0]?.text||'')||files[0]?.name;
    try{setUploading(files.some(item=>item.file));const uploaded=await uploadAttachments(api,hostId,files);
    if(request_id!==drafting.current)return;
    setUploading(false);offlineDrafts()?.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const fork=parent?{fork_from:workspaceRef(parent.id).id,fork_at:parent.turn?.event??parent.completed_event}:undefined;
    const base_branch=canChooseBranch&&branch||undefined;
    const topicId=source?.id??destination?.id;
    const branches=parent?entries.map(e=>e.prompt??''):[];
    const context=JSON.stringify([hostId,project,topicId,base_branch,fork,prompt,branches,uploaded]);
    if(discuss&&criteriaAgent){
      const current:Discussion=discussion?.context===context?discussion:{context,agent:criteriaAgent,history:[],feedback:''};
      setFiles(uploaded);setDiscussion(current);setReview(true);
      if(action==='discuss'&&current.history.length&&current.base)return;
      const user=current.feedback.trim();
      const answer=await api<Proposal>('draftCriteria',{hostId,request_id,project_id:project,topic_id:topicId,
        base_branch,commander:source?.commander,...fork,prompt,agent:criteriaAgent,
        branches,attachments:uploaded,history:current.history,feedback:user});
      if(drafting.current===request_id){
        const {base,criteria,message}=answer;
        setDiscussion({...current,base,feedback:'',history:[...current.history,{user,message,criteria}]});
      }
      return;
    }
    const acceptance=action==='confirm'&&discussion&&discussion.context===context&&ready?
      {base:discussion.base,criteria:currentCriteria(discussion),agent:discussion.agent}:undefined;
    if(action==='confirm'&&!acceptance)throw Error(uiText('criteriaRefresh'));
    const race={kind,...(acceptance&&{acceptance}),base_branch,...fork,contestants:entries.map(({agent,worker,prompt})=>({agent,worker:team?worker:undefined,prompt:parent?prompt:undefined})),commander:source?.commander,automatic};
    const payload={base_branch:racing?undefined:base_branch,attachments:uploaded,...(references.length?{references}:{}),prompt,
      commander:multi?lead:undefined,
      ...(topicId?(racing?{id:topicId}:{topic_id:topicId,title}):{project_id:project,title,auto_title:true}),
      ...(racing?{race}:destination?{...agent,...fork,collaborate:multi}:{...agent,orchestrate:multi})};
    const encoded=JSON.stringify({hostId,...payload});
    if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    offlineDrafts()?.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const args={...payload,hostId,idempotencyKey:submission.current.key};
    if(destination&&!racing)destination.start(await api<SessionTask>('task',args));
    else created(await api<CreatedTopic>(topicId?'startRace':'startTopic',args),hostId);
    for(const suffix of ['','.files','.uploaded','.submission'])offlineDrafts()?.removeItem(draftKey+suffix);
    localStorage.removeItem(discussionKey);
    close();
    }catch(e){if(drafting.current===request_id){
      setUploading(false);
      const message=workspaceError(e);
      if(action==='confirm'&&message.includes('starting files changed')){
        setDiscussion(value=>value&&{...value,base:undefined});
        setError(uiText('criteriaRefresh'));
      }else setError(message);
    }}
    finally{if(drafting.current===request_id){drafting.current='';setBusy(false)} }
  }
  const composer=useRef<HTMLTextAreaElement>(null);
  const recipient:AgentSelection=(racing?entries[0]?.agent:multi?lead:agent)??agent;
  const picker={openAbove:true,options,api,hostId,disabled:busy};
  const startLabel=uiText('startRace');
  if(paused)return null;
  if(review&&discussion){
    return createPortal(<DiscussionView discussion={discussion} objective={prompt}
      title={destination?.title||source?.title||titleFromPrompt(prompt)||uiText('race')}
      project={selected?.name||''} fontSize={appearance.chatFontSize} entries={entries} team={team}
      error={error} busy={busy} thinking={!!drafting.current} blocked={blocked||!ready}
      close={close} voiceSettings={voiceSettings} change={feedback=>setDiscussion({...discussion,feedback})}
      edit={()=>{setReview(false);setError('')}} cancel={cancelDraft}
      send={()=>void submit('send')} confirm={()=>void submit('confirm')}/>,
      document.querySelector('.workspace-body')!);
  }
  const execution=<ExecutionOptions {...{kind,racing,busy}} existing={!!source||!!destination?.racing} change={(next,enabled)=>{
    if(kind!==next||racing!==enabled)previousHeight.current=fields.current!.offsetHeight;
    if(destination&&!parent&&enabled&&!racing){
      if(!prompt.trim()){
        autoPrompt.current=true;
        updatePrompt(promptTask?undefined:destination.prompt??'');
      }
    }
    if(!enabled&&autoPrompt.current){updatePrompt('');autoPrompt.current=false}
    if(!enabled&&racing)choosePlanner();
    setKind(next);setRacing(enabled);setError('');
  }}/>;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={()=>{if(!busy)close()}}>
    {history&&selected&&openExisting?<ProjectHistory key={hostId+project} api={api} hostId={hostId} project={project}
       back={()=>showHistory(false)} close={close} setBusy={setBusy} busy={busy}
       open={item=>{openExisting(hostId,item.topic!,item.task!,project);close()}}
       created={result=>{created(result,hostId);close()}}/>:<form data-racing={racing||undefined} onSubmit={event=>{event.preventDefault();void submit(planner?'discuss':'create')}} onKeyDown={event=>{
      if(event.defaultPrevented||event.nativeEvent.isComposing||chord(event)!==createShortcut)return;
      event.preventDefault();
      if(!blocked&&!event.repeat)event.currentTarget.requestSubmit();
    }}>
      <header className="project-sheet-heading">
        {onBackToForward&&<button type="button" className="forward-back-button" disabled={busy} onClick={()=>onBackToForward({references,prompt,files})} aria-label={uiText('backToSessions')} title={uiText('backToSessions')}><ChevronLeft size={18}/></button>}
        <h1 id="topic-create-title">{source?(source.commander?appearance.t('workerRace'):startLabel):uiText(destination?'addTask':'newTopic')}</h1>{source&&<RaceInfo kind={kind}/>}<button type="button" className="sheet-dismiss" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={18}/></button>
      </header>
      <div className="topic-create-fields" ref={fields}>
        {destination?<div className="task-destination" title={selected?.name+' / '+destination.title}>
          <FolderOpen size={15} aria-hidden="true"/>
          <span>{selected?.name}</span><span aria-hidden="true">/</span><span>{destination.title}</span>
        </div>:source?<div className="race-source">{source.title}{source.commander&&source.lead&&<span>{appearance.t('commanderRole')} <AgentIcon agent={source.lead.agent} size={16}/>{agentNames[source.lead.agent]}</span>}</div>:<div className="topic-destination">{(canManageDevices()||hosts.size>0)&&<ChoicePicker label={uiText('device')} value={hostId} onChange={switchHost} disabled={busy} items={[...(defaultHost()?[]:[{value:'',label:canManageDevices()?uiText('thisMac'):entryName()||uiText('device'),icon:<Laptop size={19}/>}]),...Array.from(hosts,([value,label])=>({value,label,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label={uiText('project')} value={project} onChange={setProject} disabled={busy||!available.length} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>}
      {!!candidates.length&&<div className="topic-destination fork-source">
        <ChoicePicker label={uiText('forkFrom')} disabled={busy} value={parent?.id??''}
          items={[{value:'',label:uiText('blankSession'),triggerLabel:''},...candidates.map(t=>({value:t.id,label:t.turn?.preview||t.title,icon:<AgentIcon agent={t.session.agent} size={16}/>}))]}
          onChange={id=>{
            const next=candidates.find(t=>t.id===id);
            setParent(next);
            if(autoPrompt.current){updatePrompt('');autoPrompt.current=false}
            setAgent(selection(next?.session)??projectAgent);
            setError('');
          }}/>
      </div>}
      {references.length>0&&<DraftReferences references={references} disabled={busy} onRemove={i=>setReferences(list=>list.filter((_,n)=>n!==i))}/>}
      <CreationAttachments history={!destination&&!source&&openExisting&&<button type="button" className="topic-attach-button"
        disabled={busy||!selected} onPointerDown={e=>{if(e.pointerType==='touch')e.preventDefault()}}
        aria-label={uiText('existingSessions')} title={uiText('existingSessions')} onClick={()=>showHistory(true)}><History size={16}/></button>} files={files} onChange={selectFiles} onError={setError} disabled={busy}>
        {pasteImages=><ComposerInput multiline={multiline} composer={composer} api={api} agent={recipient.agent}
          project={{optional:promptOptional,id:selected?.id??'',hostId,providerId:recipient.provider_id}}
          label={uiText('whatWouldYouLikeToDo')} placeholder={uiText(references.length?'forwardNotePlaceholder':parent&&racing?'sharedTask':'topicPromptPlaceholder')}
          draft={prompt} setDraft={setPrompt} paste={pasteImages} disabled={busy}/>}
      </CreationAttachments>
      <div className="topic-execution">
        {foldExecution&&!source?<details className="mobile-disclosure">
          <summary>{uiText('executionMode')}<span>{racing?raceLabel(kind):uiText(multi?'collaborate':'solo')}</span><ChevronRight size={16}/></summary>
          {execution}
        </details>:execution}
        {preparing?<div className="race-loading" role="status"><LoaderCircle className="spin" size={16}/>{uiText('loading')}</div>:
          racing?<RaceFields fork={!!parent}
            acceptance={<CriteriaPicker {...{api,options,hostId,busy,blocked}} agent={planner} choose={choosePlanner}
              begin={choice=>void submit('discuss',projectAgent.agent===choice.agent?projectAgent:choice)}/>} {...{kind,entries,busy,api,hostId,automatic,judge,options}} update={team?setTeams:setIndividuals}/>:
          <div className={multi?'race-entry is-team':'solo-agent'}>
            {multi&&<AgentPicker {...picker} label={appearance.t('commanderRole')} value={lead??projectAgent} onChange={setCommander}/>}
            <AgentPicker {...picker} label={multi?appearance.t('workerRole'):uiText('agentLabel')} value={agent} onChange={setAgent}/>
          </div>}
      </div>
      </div>
      <footer>
        {canChooseBranch&&<BranchPicker sheet={branchSheet} key={hostId+'/'+project} api={api} hostId={hostId} id={project} session={!!destination} disabled={busy} value={branch} choose={setBranch}/>}
        {error&&<p role="alert">{error}</p>}
        <SubmitButton disabled={blocked} busy={busy} uploading={uploading}
          progress={drafting.current?uiText('criteriaThinking'):racing?uiText('startingRace'):uiText('creating')}>
          {planner?uiText(discussion?.history.length?'criteriaContinue':'draftCriteria'):racing?startLabel:uiText('create')}
          <kbd aria-hidden="true">
            {mac?<Command size={11}/>:'Ctrl'}
            <CornerDownLeft size={14}/>
          </kbd>
        </SubmitButton>
      </footer>
    </form>}
  </Modal>;
}
