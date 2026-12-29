import {createPatch} from 'diff';
import {uiText,currentLocale} from '../../i18n/catalog.cjs';
import type {Interaction} from './SessionRequest';
export interface MessageReference {
  source_task_id: string;
  source_topic_id?: string;
  source_host_id?: string;
  source_event_id?: number;
  source_title: string;
  source_topic_title?: string;
  source_role?: 'user' | 'assistant';
  excerpt?: boolean;
  text: string;
}
export function parseReferences(raw: unknown): MessageReference[] {
  if (!Array.isArray(raw)) return [];
  const items: MessageReference[] = [];
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const record = item as Record<string, unknown>;
    if (typeof record.source_task_id !== 'string' || typeof record.text !== 'string') continue;
    if (!record.source_task_id.trim() || !record.text.trim()) continue;
    items.push({
      source_task_id: record.source_task_id,
      source_topic_id: typeof record.source_topic_id === 'string' ? record.source_topic_id : undefined,
      source_host_id: typeof record.source_host_id === 'string' ? record.source_host_id : undefined,
      source_event_id: typeof record.source_event_id === 'number' ? record.source_event_id : undefined,
      source_title: typeof record.source_title === 'string' ? record.source_title : '',
      source_topic_title: typeof record.source_topic_title === 'string' ? record.source_topic_title : undefined,
      source_role: record.source_role === 'user' || record.source_role === 'assistant' ? record.source_role : undefined,
      excerpt: Boolean(record.excerpt),
      text: record.text,
    });
  }
  return items;
}
export type SessionChoice={agent:string;model?:string|null;reasoning_effort?:string|null;service_tier?:string|null;context_window?:number|null;permission_mode?:string;provider_id?:string|null};
export type TaskAttention = {
  kind?:string;
  title?:string;
  request_id?:string;
  since?:number;
  id?:string;
  turn?:string;
  manual?:boolean;
  dismissed?:boolean;
};
export type ForkSource = SessionTask & {turn?:{event:number;preview:string}};
export interface SessionTask {schedule_count?:number;unread_event?:number;attention?:TaskAttention|null;race_state?:'candidate'|'inactive';worker_config?:SessionChoice;parent_task_id?:string;fork_from?:string;fork_at?:number;completed_event?:number;orchestration_id?:string|null;orchestrate?:boolean;id:string;topic_id:string;title:string;prompt?:string;prompt_heading?:string;status:string;session:SessionChoice&{auto_switch?:boolean;context_usage?:{used_tokens:number;limit_tokens:number|null;remaining_percent:number|null}|null;id?:string;native_session_id?:string|null;model?:string;active_turn_id?:string;active_schedule?:string;effective_config?:SessionChoice|null}}
export interface SessionEvent {cacheDetail?:boolean;id:number;task_id:string;kind:string;payload:any;created_at?:string}
export interface FilePatch {path:string;diff:string}
export interface NativeAgentTurn {
  round:number;
  prompt?:string;
  message?:string;
  status:NativeAgent['status'];
  startedAt?:string;
  finishedAt?:string;
  durationMs?:number;
}
export interface NativeAgent {
  id:string;
  agent:string;
  name?:string;
  role?:string;
  model?:string;
  prompt?:string;
  liveNote?:string;
  message?:string;
  status:'running'|'completed'|'failed'|'interrupted'|'unknown';
  startedAt?:string;
  finishedAt?:string;
  durationMs?:number;
  continued?:boolean;
  round?:number;
  previous?:NativeAgentTurn[];
  sourceEvents?:number[];
}
export interface ChatEntry {
  scheduleName?:string;
  subagents?:NativeAgent[];
  subagentsSettled?:boolean;
  agent?:string;
  workingSince?:number;
  generated?:boolean;
  automationTitles?:ReadonlyMap<string,string>;
  children?:string[];
  interruptedMs?:number;
  pendingReply?:boolean;
  finalAnswer?:boolean;
  question?:{turn:string;interaction:Extract<Interaction,{kind:'question'}>};
  change?:{from:SessionChoice;to:SessionChoice};
  action?:string;
  command?:string;
  sentAt?:string;
  execution?:{steps:ChatEntry[];workedMs?:number;startedAt?:string;finishedAt?:string};
  attachments?:{path:string;name:string}[];
  references?:MessageReference[];
  imageEvent?:number|null;
  completionEvent?:number;sourceEvent?:number;id:string;kind:'subagents'|'children'|'user'|'assistant'|'change'|'context'|'activity'|'image'|'file'|'diff'|'plan'|'receipt'|'browser';text:string;title?:string;
  status?:string;src?:string;path?:string;files?:FilePatch[];steps?:{step:string;status:string}[];
}

// Completed turns fold tool events into the reply. Keep the same revision across that fold.
export function workspaceRevision(entries:ChatEntry[]){
  let edit=0,command=0;
  function visit(row:ChatEntry){
    if(row.kind==='diff')edit=Math.max(edit,row.sourceEvent??0);
    if(row.command&&row.status==='completed'&&row.action!=='read'&&row.action!=='search')command=Math.max(command,row.sourceEvent??0);
  }
  for(const row of entries){
    visit(row);
    row.execution?.steps.forEach(visit);
  }
  return {edit,command};
}

export function conversationTurns(entries:ChatEntry[]){
  const turns:{id:string;question:string;answer:string}[]=[];
  for(const entry of entries){
    if(entry.kind==='user'){
      const question=entry.text.trim()||entry.attachments?.map(file=>file.name).join(', ')||'';
      turns.push({id:entry.id,question,answer:''});
    }else if(entry.kind==='assistant'&&entry.text.trim()&&turns.length){
      // Prefer the final response over progress messages and tool output.
      turns.at(-1)!.answer=entry.text;
    }
  }
  return turns;
}
export type SessionArtifact = {imageEvent?:number;kind:'image'|'diff'|'markdown'|'file'|'pdf'|'browser';name:string;location?:{line:number;endLine?:number};src?:string;text?:string;path?:string;files?:FilePatch[]};

export type SessionReply =
  | {kind:'approval';action_id:string}
  | {kind:'question';answers:{question_id:string;option_ids?:string[];text?:string}[]};

function approvalLabel(label:string){
  // Translate the standard choices without losing a provider's rule or command scope.
  const [name]=label.split(' · ',1);
  const keys={
    'Allow once':'approvalOnce','Allow for this turn':'approvalTurn',
    'Allow for session':'approvalSession','Decline':'approvalDecline','Deny':'approvalDecline',
    'Always allow':'approvalAlways','Always deny':'approvalNever','Cancel':'cancelEdit',
  } as const;
  const key=Object.hasOwn(keys,name)?keys[name as keyof typeof keys]:undefined;
  return key?uiText(key)+label.slice(name.length):label;
}

// ACP option IDs are opaque. Use the provider's option kind for presentation only.
export function approvalActions(request:Extract<Interaction,{kind:'approval'}>,separateStop:boolean){
  const detail=request.detail as {options?:{optionId:string;kind:string}[];availableDecisions?:unknown[]}|null;
  const actions=request.actions.map(action=>{
    const kind=action.id.startsWith('option:')&&Array.isArray(detail?.options)
      ?detail.options.find(option=>'option:'+option.optionId===action.id)?.kind:undefined;
    const decision=kind==='allow_once'?'accept':kind==='reject_once'?'decline':kind||action.effect||action.id;
    return {...action,decision,label:approvalLabel(action.label)};
  });
  // Only the adapter's extra Cancel duplicates Stop. Respect an explicit provider decision list.
  return separateStop&&!Array.isArray(detail?.availableDecisions)&&actions.some(action=>action.decision==='decline')
    ?actions.filter(action=>action.id!=='cancel'):actions;
}

export function responseReceipt(interaction:Interaction|undefined,reply:SessionReply|null){
  if(reply?.kind==='approval' && interaction?.kind==='approval'){
    const choice=approvalActions(interaction,false).find(action=>action.id===reply.action_id);
    const status=choice?.decision==='cancel'?'cancelled':
      choice?.decision==='decline'||choice?.decision==='reject_always'||choice?.decision==='deny'?'declined':
      choice?.decision==='accept'||choice?.decision==='acceptForSession'||choice?.decision==='allow_always'||choice?.decision==='allow'?'allowed':'answered';
    return {status,text:choice?.label||''};
  }
  if(reply?.kind==='question' && interaction?.kind==='question'){
    const text=reply.answers.map(answer=>{
      const question=interaction.questions.find(q=>q.id===answer.question_id);
      const labels=answer.option_ids?.map(id=>question?.options.find(option=>option.id===id)?.label);
      return [...(labels||[]),answer.text].filter(Boolean).join(', ');
    }).filter(Boolean).join(' · ');
    return {status:'answered',text};
  }
  return {status:'answered',text:''};
}

// Core appends one executor path per attachment. Only format the trailing
// references so quoted examples and Agent output remain ordinary Markdown.
function userMessage(id:string,text:string,references?:MessageReference[]):ChatEntry{
  const entry:ChatEntry={id,kind:'user',text,...(references?.length?{references}:{})};
  if(!text.includes('\nCala attachment: '))return entry;
  const lines=text.split('\n');
  const files=[];
  while(lines.length>1){
    const match=lines.at(-1)!.match(/^Cala attachment: (.*[/\\]attachments[/\\][a-f0-9]{64}[/\\]([^/\\]+))$/i);
    if(!match)break;
    files.push({path:match[1],name:match[2]});
    lines.pop();
  }
  if(!files.length)return entry;
  const caption=lines.join('\n');
  return {...entry,text:caption.trim()?caption:'',attachments:files.reverse()};
}

// The collapsed line describes the action. Keep the original command for inspection.
export function toolTitle(command:string, action?:{type:string;name?:string;path?:string;query?:string}){
  if(action?.type==='read'&&(action.name||action.path))
    return uiText('toolRead')+' '+(action.name||action.path!.split(/[/\\]/).at(-1));
  if(action?.type==='search'&&action.query)return uiText('search')+' '+action.query;
  if(action?.type==='listFiles'&&action.path)return uiText('toolList')+' '+action.path;
  const line=command.replace(/^(?:\S*\/)?(?:ba|z|fi)?sh\s+-[il]*c\s+(['"])([\s\S]*)\1$/,'$2').trim();
  const first=line.split(/[\n;]|&&|\|\|/,1)[0].trim();
  const name=first.match(/^(?:\S*\/)?([\w.-]+)/)?.[1];
  if(!name)return uiText('toolCall');
  const short=first.length<=60&&!/[<>{}]/.test(first)?first:name;
  return uiText('toolRun')+' '+short;
}

const browserPrefix='::browser-complete{';
function browserCompletion(text:string){
  const match=text.match(/^::browser-complete\{title="((?:[^"\\\r\n]|\\.)+)"\}[ \t]*(?:\r?\n|$)/);
  if(!match)return;
  return {title:match[1].replace(/\\(["\\])/g,'$1'),body:text.slice(match[0].length).trimStart()};
}

export function activitySummary(entries:ChatEntry[]){
  if(entries.length<2)return;
  const count=entries.length;
  if(entries.every(e=>e.action==='read'))return uiText('readFiles',{count});
  if(entries.every(e=>e.action==='search'))return uiText('ranSearches',{count});
  if(entries.every(e=>e.command&&(!e.action||e.action==='unknown')))return uiText('ranCommands',{count});
}

// A steer can cut off a Codex message without an item/completed snapshot.
// If the page begins mid-message, fetch its opening before rendering Markdown.
export function needsReplyStart(events:SessionEvent[]){
  const first=events.find(({kind,payload:p})=>kind==='started'||kind==='turn.started'||
    (kind==='agent.frame'&&(p.method==='item/agentMessage/delta'||p.params?.item?.type==='agentMessage')));
  if(first?.payload?.method!=='item/agentMessage/delta')return false;
  const {turnId,itemId}=first.payload.params;
  for(const {kind,payload:p} of events){
    if(kind==='message.steered'&&p.turn_id===turnId)return true;
    if(kind!=='agent.frame'||p.params?.turnId!==turnId)continue;
    const item=p.params.item;
    if(item?.id===itemId&&p.method==='item/completed')return false;
    if(item?.type==='userMessage')return true;
  }
  return false;
}

function claudeStepNote(block:any){
  if(block.type==='tool_use'){
    const input=block.input||{};
    if(input.command)return toolTitle(input.command);
    if(input.file_path){
      const file=String(input.file_path).split(/[/\\]/).at(-1)||input.file_path;
      const prefix=['Edit','Write','MultiEdit'].includes(block.name)?uiText('changes'):uiText('toolRead');
      return prefix+' '+file;
    }
    if(input.pattern||input.query)return uiText('search')+' '+(input.pattern||input.query);
    return block.name;
  }
  if(block.type==='text'&&typeof block.text==='string'){
    return block.text.split(/\r?\n/).map((line:string)=>line.trim()).find(Boolean);
  }
}

// Provider events update stable entries rather than appending every streaming chunk.
export function transcript(events:SessionEvent[], task:SessionTask, hasEarlier=false):ChatEntry[]{
  // Updating an existing key preserves the row's position during streaming.
  const entries=new Map<string,ChatEntry>(),requests=new Map<string,any>();
  const blocking=(request:any)=>request.blocking!==0&&request.interaction?.blocking!==false;
  let source:SessionEvent;
  // A page can start mid-turn, before the first visible handoff.
  const firstSwitch=events.find(e=>e.task_id===task.id&&e.kind==='session.agent_switched');
  let agent:string=firstSwitch?.payload.from??task.session.agent;
  let partialTurn=hasEarlier;
  let pendingPrompt:string|undefined;
  const steers:{id:string;turn:string;prompt:string}[]=[];
  let startedAt:string|undefined,waitingSince:number|undefined,waitedMs=0;
  const turnRows=new Map<string,ChatEntry>();
  let lastEdit:{id:string;path:string;oldText:string;newText:string}|undefined;
  let lastReply:ChatEntry|undefined;
  let question:ChatEntry|undefined;
  let piTool:string|undefined,legacySummary:string|undefined;
  let applied:SessionChoice|undefined;
  const nativeAgents=new Map<string,NativeAgent>();
  const backgroundAgents=new Map<string,NativeAgent>();
  const claudeAgentIds=new Map<string,string>();
  let nativeGroup:NativeAgent[]|undefined;
  let nativeEntry:ChatEntry|undefined;
  function touchAgent(row:NativeAgent){
    row.startedAt??=source.created_at;
    if(!row.sourceEvents)row.sourceEvents=[source.id];
    else if(row.sourceEvents.at(-1)!==source.id)row.sourceEvents.push(source.id);
  }
  function settleAgent(row:NativeAgent,status:NativeAgent['status'],durationMs?:number){
    row.status=status;
    if(status!=='running'){
      delete row.liveNote;
      row.finishedAt??=source.created_at;
      if(durationMs!==undefined&&Number.isFinite(durationMs))row.durationMs=durationMs;
      backgroundAgents.delete(row.id);
    }else{
      delete row.finishedAt;
      delete row.durationMs;
    }
  }
  function subagent(id:string,options?:{resume?:string;backgroundUpdate?:boolean}){
    const bg=options?.backgroundUpdate?backgroundAgents.get(id):undefined;
    if(bg&&!nativeGroup?.includes(bg)){
      touchAgent(bg);
      return bg;
    }
    const resumeId=options?.resume?claudeAgentIds.get(options.resume)??options.resume:undefined;
    const previous=nativeAgents.get(id)??(resumeId?nativeAgents.get(resumeId):undefined);
    if(previous&&nativeGroup?.includes(previous)){
      touchAgent(previous);
      return previous;
    }
    // A follow-up reuses identity and model without inheriting the previous turn's prompt or reply.
    const priorHistory:NativeAgentTurn[]|undefined=previous?[
      ...(previous.previous??[]),
      {
        round:previous.round??1,
        prompt:previous.prompt,
        message:previous.message,
        status:previous.status,
        startedAt:previous.startedAt,
        finishedAt:previous.finishedAt,
        durationMs:previous.durationMs,
      },
    ]:undefined;
    const row:NativeAgent=previous
      ?{id,agent,name:previous.name,role:previous.role,model:previous.model,status:'unknown',continued:true,round:(previous.round??1)+1,previous:priorHistory}
      :{id,agent,status:'unknown',round:1};
    touchAgent(row);
    nativeAgents.set(id,row);
    if(options?.resume)claudeAgentIds.set(options.resume,id);
    if(!nativeGroup){
      nativeGroup=[];
      put({id:'subagents-'+source.id,kind:'subagents',text:'',subagents:nativeGroup});
      nativeEntry=entries.get('subagents-'+source.id);
    }
    nativeGroup.push(row);
    return row;
  }
  const automationTitles=new Map<string,string>();
  const browserDeltas=new Map<string,string>();
  let browserMessage='';
  function put(entry:ChatEntry,streaming=false){
    if(entry.kind==='assistant'&&entry.text.startsWith(browserPrefix)){
      const completion=browserCompletion(entry.text);
      if(completion){
        browserMessage=entry.text;
        entry=completion.body?{...entry,text:completion.body}:
          {id:entry.id,kind:'activity',title:completion.title,text:'',status:'completed'};
      }
    }
    if(entry.kind==='assistant'){
      entry.agent=agent;
      if(entry.text.includes('\uE200genui'))entry.automationTitles=new Map(automationTitles);
      entry.imageEvent=streaming?null:source.id;
    }
    if(entry.kind==='user'||entry.kind==='assistant')entry.sentAt=source.created_at;
    const row={...entries.get(entry.id),...entry,sourceEvent:source.id};
    entries.set(entry.id,row);
    if(entry.kind!=='user')turnRows.set(entry.id,row);
    if(entry.kind==='assistant'&&entry.text)lastReply=row;
  }
  function append(id:string,text:string,kind:'assistant'|'activity'='assistant'){const old=entries.get(id);put({id,kind,text:(old?.text||'')+text},true)}
  function content(blocks:any[],key:string){for(const [i,b] of (blocks||[]).entries()){
    if(b.type==='image'||b.type==='image_url'){const src=b.source?.data?`data:${b.source.media_type};base64,${b.source.data}`:b.data?`data:${b.mimeType||'image/png'};base64,${b.data}`:b.url||b.image_url?.url||b.source?.url;put({id:key+'-image-'+i,kind:'image',text:b.alt||'',src,title:b.name||'image',path:b.path})}
    if(b.type==='resource'&&b.resource){const r=b.resource;put({id:key+'-file-'+i,kind:r.mimeType?.startsWith('image/')?'image':'file',text:r.text||'',title:r.uri?.split('/').at(-1),src:r.blob?`data:${r.mimeType};base64,${r.blob}`:undefined,path:r.uri?.replace(/^file:\/\//,'')})}
  }}
  for(const event of events){
    if(event.task_id!==task.id)continue;
    source=event;
    const p=event.payload||{},id=String(event.id);
    if(event.kind==='session.agent_switched')agent=p.to;
    if(event.kind==='session.ready')agent=p.configuration?.agent??p.agent??agent;
    if(event.kind==='started'||event.kind==='turn.started'||event.kind==='session.agent_switched'){
      // Core starts the clock before provider startup. Steering stays in the same turn.
      partialTurn=false;
      startedAt??=event.created_at;
    }
    if(event.kind==='session.cleared'){
      entries.set(id,{id,kind:'context',text:uiText('contextCleared'),sourceEvent:event.id});
    }else if(event.kind==='session.compact'){
      const key='compact-'+p.id;
      const text=p.status==='running'?uiText('compacting'):p.status==='succeeded'?uiText('compacted'):p.status==='cancelled'?uiText('cancelled'):p.error||uiText('compactionFailed');
      entries.set(key,{id:key,kind:'context',text,sourceEvent:event.id});
    }else if(event.kind==='session.ready'&&p.configuration){
      const from:SessionChoice|undefined=p.previous_configuration??applied;
      const to:SessionChoice=p.configuration;
      applied=to;
      if(from&&(
        from.agent!==to.agent||from.model!==to.model||
        from.reasoning_effort!==to.reasoning_effort||from.service_tier!==to.service_tier||(from.context_window??null)!==(to.context_window??null)||from.permission_mode!==to.permission_mode
      ))entries.set(id,{id,kind:'change',change:{from,to},text:'',sourceEvent:event.id});
    }else if(event.kind==='started'||event.kind==='message.steered'||(event.kind==='session.agent_switched'&&p.prompt)){
      if(question)delete question.question;
      question=undefined;
      const references=parseReferences(p.references);
      if(p.prompt||references.length)put({...userMessage(id,p.prompt||'',references),scheduleName:p.schedule_name});
      if(event.kind==='started')pendingPrompt=id;
      if(event.kind==='message.steered'&&p.turn_id&&(p.prompt||references.length))steers.push({id,turn:p.turn_id,prompt:p.prompt||''});
    }else if(event.kind==='session.external'){
      // Resume finishes after Core has recorded the new prompt.
      const prompt=pendingPrompt&&entries.get(pendingPrompt);
      if(prompt)entries.delete(prompt.id);
      entries.set(id,{id,kind:p.role,text:p.text,agent:p.role==='assistant'?agent:undefined,sourceEvent:event.id,
        imageEvent:p.role==='assistant'?event.id:undefined,sentAt:p.at?new Date(p.at).toISOString():undefined});
      if(prompt)entries.set(prompt.id,prompt);
    }else if(event.kind==='session.child'){
      const group=Array.from(turnRows.values()).find(row=>row.children);
      if(group)group.children!.push(p.task_id);
      else put({id,kind:'children',text:'',children:[p.task_id]});
    }else if(event.kind==='request.pending'){
      requests.set(p.id,p);
      if(blocking(p))waitingSince??=Date.parse(event.created_at||'');
    }else if(event.kind==='request.answered'||event.kind==='request.expired'){
      if(event.kind==='request.answered')put({id:'receipt-'+p.id,kind:'receipt',...responseReceipt(requests.get(p.id)?.interaction,p.reply)});
      requests.delete(p.id);
      if(waitingSince!==undefined&&![...requests.values()].some(blocking)){
        waitedMs+=Date.parse(event.created_at||'')-waitingSince;
        waitingSince=undefined;
      }
    }else if(event.kind==='browser.opened'){
      put({id,kind:'browser',text:p.url,title:p.title||p.url});
    }else if(event.kind==='file.opened'){
      put({id,kind:p.mime_type?.startsWith('image/')?'image':'file',text:'',path:p.path,title:p.path?.split('/').at(-1)});
    }else if(event.kind==='agent.frame'){
      const params=p.params||{},item=params.item,method=p.method||'',turn=params.turnId||'turn';
      const stream='acp-message-'+turn+(piTool?'-'+piTool:'');
      const key=turn+'-'+(item?.id||params.itemId||id);
      if(method==='item/agentMessage/delta'){
        // A page can begin inside a fenced block. Wait for its start on backfill
        // or the full item/completed snapshot before interpreting its Markdown.
        const messageId='message-'+key;
        if(!hasEarlier||startedAt||entries.has(messageId)){
          const delta=(browserDeltas.get(messageId)||'')+(params.delta||'');
          // Keep a split directive out of Markdown until the full item arrives.
          if(!entries.get(messageId)?.text&&(browserPrefix.startsWith(delta)||delta.startsWith(browserPrefix))&&!delta.includes('\n')){
            browserDeltas.set(messageId,delta);
            // item/started may already have reserved an empty assistant bubble.
            entries.delete(messageId);
            turnRows.delete(messageId);
          }else{
            browserDeltas.delete(messageId);
            append(messageId,delta);
          }
        }
      }
      else if(method==='item/commandExecution/outputDelta')append('tool-'+key,params.delta||'','activity');
      else if(method==='turn/plan/updated')put({id:'plan-'+turn,kind:'plan',text:params.explanation||'',steps:params.plan||[]});
      else if(method==='turn/diff/updated'){
        for(const row of turnRows.values()){
          if(row.kind==='diff'&&row.id.startsWith('tool-'+turn+'-'))entries.delete(row.id);
        }
        put({id:'diff-'+turn,kind:'diff',text:'',files:splitPatch(params.diff||'')});
      }
      else if((method==='item/started'||method==='item/completed')&&item){
        const done=method==='item/completed';
        if(item.type==='userMessage'&&!done&&steers.length){
          // The RPC acknowledgement can overtake queued output. Position the
          // existing bubble at Codex's echo, retaining its send time and ID.
          const index=steers.findIndex(s=>s.turn===turn&&s.prompt===item.content?.[0]?.text);
          if(index>=0){
            const [steer]=steers.splice(index,1);
            const row=entries.get(steer.id)!;
            entries.delete(row.id);
            entries.set(row.id,row);
          }
        }
        else if(item.type==='agentMessage'){
          // ACP ends with the whole message, even when only its last chunks
          // are in this page. Preserve its row and replace the fragment.
          const streamed=entries.get(stream);
          let text=item.text||'';
          // Older Pi sessions repeated all progress and retry notices in the final frame.
          if(piTool&&streamed?.text&&text!==streamed.text&&text.endsWith(streamed.text)){
            legacySummary=text;
            text=streamed.text;
          }
          const messageId=streamed?stream:'message-'+key;
          browserDeltas.delete(messageId);
          if(text||!piTool)put({id:messageId,kind:'assistant',text,...(item.phase==='final_answer'&&{finalAnswer:true})});
          // Codex sends non-blocking questions as messages, without a Core request ID.
          if(item.delivery==='async'&&params.turnId&&item.questions?.length){
            if(question)delete question.question;
            question=entries.get(messageId)!;
            question.question={turn,interaction:{kind:'question',blocking:false,
              questions:item.questions.map((q:{title:string;options?:string[]},i:number)=>({
                id:String(i),text:q.title,mode:q.options?.length?'single':'text',allow_text:true,secret:false,
                options:(q.options||[]).map((label,j)=>({id:String(j),label})),
              }))}};
          }
        }
        else if(item.type==='subAgentActivity'){
          if(item.agentPath==='/root'||!item.agentThreadId)continue;
          const backgroundUpdate=item.kind==='completed'||item.kind==='interrupted';
          const row=subagent(item.agentThreadId,{backgroundUpdate});
          const cleanName=item.agentPath?.replace(/^\/root\//,'');
          if(cleanName)row.name=cleanName;
          if(item.model)row.model=[item.model,item.reasoningEffort].filter(Boolean).join(' · ');
          if(item.kind==='started'||item.kind==='interacted'){
            if(row.status!=='running')delete row.message;
            settleAgent(row,'running');
          }
          else if(item.kind==='completed'||item.kind==='interrupted')settleAgent(row,item.kind);
        }
        else if(item.type==='collabAgentToolCall'){
          // A completed spawn or wait is not a completed child. Only its own state settles it.
          const states=item.agentsStates??{};
          const targets=new Set<string>([...(item.receiverThreadIds??[]),...Object.keys(states)]);
          if(!targets.size&&item.tool==='spawnAgent'&&item.status==='failed'){
            put({id:'tool-'+key,kind:'activity',title:uiText('subagent'),text:item.prompt||'',status:'failed'});
          }
          const startsWork=item.tool==='spawnAgent'||item.tool==='followupTask'||item.tool==='sendInput';
          for(const target of targets){
            if(target===params.threadId)continue;
            const row=subagent(target,{backgroundUpdate:!startsWork}),state=states[target];
            if(item.model)row.model=[item.model,item.reasoningEffort].filter(Boolean).join(' · ');
            if(startsWork){
              if(item.prompt)row.prompt=item.prompt;
              delete row.message;
              settleAgent(row,item.status==='failed'?'failed':item.status==='interrupted'?'interrupted':'running');
            }
            if(state?.message)row.message=state.message;
            switch(state?.status){
              case 'running':case 'pendingInit':settleAgent(row,'running');break;
              case 'completed':settleAgent(row,'completed');break;
              case 'errored':case 'notFound':settleAgent(row,'failed');break;
              case 'shutdown':case 'interrupted':if(row.status!=='completed')settleAgent(row,'interrupted');break;
            }
            if(item.tool==='closeAgent'&&item.status==='completed'&&row.status==='running')settleAgent(row,'interrupted');
          }
        }
        else if(item.type==='fileChange'&&!entries.has('diff-'+turn))put({id:'tool-'+key,kind:'diff',text:'',files:(item.changes||[]).map((c:any)=>({path:c.path,diff:c.diff||''}))});
        else if(item.type==='imageGeneration'){
          const id='image-'+key,path=item.path||item.outputPath;
          const src=item.result?`data:image/png;base64,${item.result}`:undefined;
          put({id,kind:'image',generated:true,text:'',path,src,title:path?.split('/').at(-1)||'image.png',
            status:!done?'running':item.status==='failed'||(!src&&!path)?'failed':'completed',
            sentAt:entries.get(id)?.sentAt??event.created_at});
        }
        else if(!['userMessage','fileChange'].includes(item.type)){
          if(item.type==='mcpToolCall'&&item.tool?.startsWith('automations.')){
            const result=item.result?.structuredContent;
            const data=result?.structuredContent??result;
            for(const card of data?.automations??[data?.automation]){
              if(card?.id&&typeof card.title==='string')automationTitles.set(card.id,card.title);
            }
          }
          const previous=entries.get('tool-'+key);
          put({id:'tool-'+key,kind:'activity',title:item.command?toolTitle(item.command,item.commandActions?.[0]):item.tool||item.query||previous?.title||item.type,
            action:item.commandActions?.[0]?.type??previous?.action,command:item.command||previous?.command,text:item.aggregatedOutput??item.result?.content?.filter((b:any)=>b.type==='text').map((b:any)=>b.text).join('\n')??previous?.text??'',status:item.status==='failed'||item.exitCode>0?'failed':done?'completed':'running'});
          content(item.result?.content,'tool-'+key);
        }
      }else if(method==='claude/event'){
        const frame=params.event||{},blocks=frame.message?.content||[],message='claude-'+turn+'-'+(frame.message?.id||'message');
        // Nested messages belong to Claude's Agent tool, never to the parent reply.
        if(frame.parent_tool_use_id){
          const row=subagent(frame.parent_tool_use_id,{backgroundUpdate:true});
          if(frame.type==='assistant'){
            const part=blocks.findLast((b:any)=>b.type==='tool_use'||b.type==='text');
            const note=part&&claudeStepNote(part);
            if(note)row.liveNote=note;
          }
          if(row.status==='unknown')settleAgent(row,'running');
          continue;
        }
        if(frame.type==='system'&&frame.tool_use_id&&(nativeAgents.has(frame.tool_use_id)||backgroundAgents.has(frame.tool_use_id)||frame.task_type==='local_agent')&&['task_started','task_progress','task_notification'].includes(frame.subtype)){
          const row=subagent(frame.tool_use_id,{backgroundUpdate:true});
          if(frame.description&&!row.name)row.name=frame.description;
          if(frame.subtype!=='task_notification'){
            const note=frame.summary||frame.last_tool_name;
            if(note)row.liveNote=note;
            settleAgent(row,'running');
          }else{
            if(frame.summary)row.message=frame.summary;
            settleAgent(row,frame.status==='completed'?'completed':frame.status==='failed'?'failed':'interrupted',frame.usage?.duration_ms);
          }
        }else if(frame.type==='stream_event'){
          const e=frame.event||{};if(e.delta?.type==='text_delta')append('claude-stream-'+turn,e.delta.text);
        }else if(frame.type==='assistant'){
          const stream='claude-stream-'+turn;
          entries.delete(stream);
          if(lastReply?.id===stream)lastReply=undefined;
          const text=blocks.filter((b:any)=>b.type==='text').map((b:any)=>b.text).join('\n');if(text)put({id:message,kind:'assistant',text});
          content(blocks,message);
          for(const b of blocks.filter((b:any)=>b.type==='tool_use')){
            const input=b.input||{};
            if(b.name==='Agent'||b.name==='Task'){
              const row=subagent(b.id,{resume:input.resume});
              if(input.description)row.name=input.description;
              else if(input.subagent_type&&!row.name)row.name=input.subagent_type;
              if(input.subagent_type&&input.subagent_type!==row.name)row.role=input.subagent_type;
              if(input.prompt)row.prompt=input.prompt;
              if(input.model)row.model=input.model;
              settleAgent(row,'running');
            }else if(b.name==='TodoWrite')put({id:'plan-'+turn,kind:'plan',text:'',steps:(input.todos||[]).map((s:any)=>({step:s.content,status:s.status}))});
            else if(['Edit','Write','MultiEdit'].includes(b.name)){
              const edits=input.edits||[input];put({id:b.id,kind:'diff',text:'',files:[{path:input.file_path||'',diff:edits.map((e:any)=>(e.old_string?e.old_string.split('\n').map((l:string)=>'-'+l).join('\n')+'\n':'')+(e.new_string??e.content??'').split('\n').map((l:string)=>'+'+l).join('\n')).join('\n')}]});
            }else put({id:b.id,kind:'activity',action:b.name==='Read'?'read':undefined,title:input.command?toolTitle(input.command):input.file_path?uiText('toolRead')+' '+input.file_path.split('/').at(-1):input.query||b.name,command:input.command,text:'',status:'running'});
          }
        }else if(frame.type==='user')for(const b of blocks.filter((b:any)=>b.type==='tool_result')){
          const text=typeof b.content==='string'?b.content:(b.content||[]).filter((c:any)=>c.type==='text').map((c:any)=>c.text).join('\n');
          if(nativeAgents.has(b.tool_use_id)||backgroundAgents.has(b.tool_use_id)){
            const child=subagent(b.tool_use_id,{backgroundUpdate:true});
            const agentId=frame.tool_use_result?.agentId??frame.tool_use_result?.agent_id;
            if(agentId)claudeAgentIds.set(agentId,child.id);
            if(frame.tool_use_result?.status!=='async_launched'){
              if(text)child.message=text;
              settleAgent(child,b.is_error?'failed':'completed',frame.tool_use_result?.totalDurationMs);
            }else{
              backgroundAgents.set(child.id,child);
            }
            continue;
          }
          const old=entries.get(b.tool_use_id);if(old?.kind==='activity')put({...old,text,status:b.is_error?'failed':'completed'});
          if(Array.isArray(b.content))content(b.content,b.tool_use_id);
        }
      }else if(method==='acp/event'){
        const u=params.event?.params?.update||{};
        const pi=u._meta?.pi;
        if(pi?.event==='auto_retry'){
          const retry='pi-retry-'+turn;
          if(pi.phase==='start')put({id:retry,kind:'activity',title:uiText('retry')+' '+pi.attempt+'/'+pi.maxAttempts,status:'running',text:pi.error});
          else if(pi.success){entries.delete(retry);turnRows.delete(retry)}
          else if(entries.has(retry))put({...entries.get(retry)!,status:'failed'});
        }else if(u.sessionUpdate==='agent_message_chunk'){
          if(pi?.notice==='auto_retry')continue;
          if(!params.turnId&&agent==='pi'&&u.content?.text?.startsWith('**pi v'))continue;
          if(u.content?.text)append(stream,u.content.text);
          content([u.content].filter(Boolean),'acp-'+id);
        }
        else if(u.sessionUpdate==='plan')put({id:'plan-'+turn,kind:'plan',text:'',steps:(u.entries||[]).map((s:any)=>({step:s.content,status:s.status}))});
        else if(['tool_call','tool_call_update'].includes(u.sessionUpdate)){
          if(u.sessionUpdate==='tool_call'&&agent==='pi')piTool=u.toolCallId;
          const old=entries.get(u.toolCallId);put({id:u.toolCallId,kind:'activity',title:u.title||old?.title,text:(u.content||[]).filter((b:any)=>b.type==='content'&&b.content?.text).map((b:any)=>b.content.text).join('\n')||old?.text||'',status:['pending','in_progress'].includes(u.status)?'running':u.status||old?.status||'running'});
          content((u.content||[]).filter((b:any)=>b.type==='content').map((b:any)=>b.content),u.toolCallId);
          const diffs=(u.content||[]).filter((b:any)=>b.type==='diff');
          if(diffs.length){
            let key=u.toolCallId+'-diff';
            const pureEdit=u.status==='completed'&&diffs.length===u.content.length&&!entries.get(u.toolCallId)?.text;
            if(pureEdit){
              entries.delete(u.toolCallId);
              turnRows.delete(u.toolCallId);
            }
            const files=diffs.map(({path,oldText,newText}: {path:string;oldText?:string|null;newText:string})=>{
              if(pureEdit&&diffs.length===1){
                // Only chain adjacent snapshots when no other edit intervened.
                if(lastEdit&&lastEdit.path===path&&lastEdit.newText===oldText&&Array.from(turnRows.keys()).at(-1)===lastEdit.id){
                  key=lastEdit.id;
                  oldText=lastEdit.oldText;
                }
                lastEdit={id:key,path,oldText:oldText??'',newText};
              }
              return {path,diff:createPatch(path,oldText??'',newText??'')};
            });
            put({id:key,kind:'diff',text:'',files});
          }
        }
      }
    }else if(event.kind==='provider.account_switched'){
      put({id,kind:'activity',title:'ChatGPT',status:'completed',text:uiText('accountSwitched',{name:p.account_name||p.account})});
    }else if(event.kind==='provider.quota_wait'){
      put({id:'provider-quota-wait',kind:'activity',title:'ChatGPT',status:'running',text:uiText('quotaWait',{time:new Date(p.retry_at*1000).toLocaleString(currentLocale())})});
    }else if(event.kind==='provider.quota_resumed'){
      const previous=entries.get('provider-quota-wait');if(previous)put({...previous,status:'completed'});
    }else if(['completed','failed','interrupted'].includes(event.kind)){
      for(const entry of turnRows.values())if(entry.status==='running')entry.status=event.kind;
      const workedMs=startedAt&&event.created_at
        ?(waitingSince??Date.parse(event.created_at))-Date.parse(startedAt)-waitedMs
        :NaN;
      if(event.kind==='completed'){
        if(p.summary&&p.summary!==browserMessage&&p.summary!==legacySummary&&p.summary!==lastReply?.text)put({id,kind:'assistant',text:p.summary});
        if(lastReply){
          // A page may contain only the summary. Keep its identity when the
          // matching provider message arrives from an earlier page.
          lastReply.id=id;
          // Chunk-only providers have no complete message frame for local files.
          if(lastReply.imageEvent===null&&lastReply.text===p.summary)lastReply.imageEvent=event.id;
          lastReply.completionEvent=event.id;
          // Completion is enough to fold a cross-page turn, even before its clock arrives.
          const steps=[...turnRows.values()].filter(row=>row!==lastReply&&!row.finalAnswer&&entries.has(row.id));
          if(startedAt&&event.created_at&&workedMs>=0){
            lastReply.execution={workedMs,startedAt,finishedAt:event.created_at,steps};
          }else if(partialTurn){
            lastReply.execution={steps};
          }
          for(const step of steps){
            if(step.kind==='diff'){
              if(step.files?.length)(lastReply.files??=[]).push(...step.files);
              entries.delete(step.id);
            }else if(lastReply.execution&&(step.kind==='activity'||step.kind==='assistant')){
              entries.delete(step.id);
            }
          }
        }
      }else put({
        id,kind:'activity',status:event.kind,text:p.error||p.reason||'',
        title:event.kind==='interrupted'?uiText('interrupted'):event.kind,
        interruptedMs:event.kind==='interrupted'&&workedMs>=0?workedMs:undefined,
      });
      if(question)delete question.question;
      question=undefined;
      partialTurn=false;
      turnRows.clear();
      if(nativeEntry)nativeEntry.subagentsSettled=true;
      if(event.kind==='completed'){
        for(const child of nativeGroup??[])if(child.status==='running')backgroundAgents.set(child.id,child);
      }else{
        for(const child of nativeGroup??[])if(child.status==='running')settleAgent(child,event.kind==='interrupted'?'interrupted':'unknown');
      }
      nativeGroup=undefined;
      nativeEntry=undefined;
      steers.length=0;
      pendingPrompt=undefined;
      startedAt=undefined;
      waitingSince=undefined;
      browserDeltas.clear();
      browserMessage='';
      lastReply=undefined;
      piTool=legacySummary=undefined;
      waitedMs=0;
      requests.clear();
    }
  }
  // Partial messages have no footer until the turn settles, including during approval waits.
  if(!['completed','failed','interrupted'].includes(task.status)){
    for(const row of turnRows.values())if(row.kind==='assistant')row.pendingReply=true;
  }
  if(startedAt&&task.status==='running'){
    const latest=Array.from(turnRows.values()).findLast(row=>row.kind==='activity'||row.kind==='diff');
    if(latest)latest.workingSince=Date.parse(startedAt)+waitedMs;
  }
  const rows=Array.from(entries.values());
  if(!hasEarlier&&task.prompt&&!rows.some(e=>e.kind==='user'))rows.unshift(userMessage('prompt',task.prompt));
  return rows;
}
export function splitPatch(patch:string):FilePatch[]{
  const sections=patch.split(/(?=^diff --git )/m).filter(Boolean);
  return sections.map(diff=>({path:diff.match(/^\+\+\+ b\/(.+)$/m)?.[1]||diff.match(/^diff --git a\/.* b\/(.+)$/m)?.[1]||uiText('changes'),diff}));
}
