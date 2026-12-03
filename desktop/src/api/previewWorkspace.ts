import {newId} from '../ui/newId';
import {previewCardMetrics} from './previewCardMetrics';
import {previewSession,PREVIEW_SESSION_ID} from '../features/session/previewSession';
import {INITIAL_CARDS} from '../features/topics/initialTopics';
import type {Topic as BoardCard} from '../features/topics/topic';
// Local data adapter for the browser preview. It never contacts a Host.
import type {Account} from './accounts';
type Named = {id:string; name:string};
type Space = Named & {icon?:string;inspiration_id:string; feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Project = Named & {space_id:string; workdir?:string | null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Topic = {archived?:boolean;archived_at?:number|null;id:string; project_id:string; title:string; presentation?:BoardCard};
type Task = {id:string; topic_id:string; title:string; status:string; session:{agent:string;provider_id?:string;model?:string;permission_mode?:string}};
type PreviewData = {pairing?:{local_url:string;remote_url:string|null};spaces:Space[]; projects:Project[]; topics:Topic[]; tasks:Task[]; accounts:Named[]; bindings?:{account:string;project_id:string;target:string;platform:string;kind:string}[];codex?:Account[];slack?:Account[];orchestrators?:Record<string,{agent:string;model?:string|null}|null>;sessionConfigs?:Record<string,any>};
const storageKey = 'cala.preview.workspace.v4';
function initialData():PreviewData {
  const space_id='personal';
  const projects=[['inspiration','Inspiration'],['cala','Cala'],['PRJ_TITAN','PRJ_TITAN'],['PRJ_HYDRA','PRJ_HYDRA']].map(([id,name])=>({id,name,space_id}));
  const samples:Topic[]=[...INITIAL_CARDS,previewSession].map(card=>({
    id:card.id,project_id:card.project==='INSPIRATION'?'inspiration':card.project,
    title:card.title,presentation:structuredClone(card),
  }));
  return {
    spaces:[{id:space_id, name:'Personal', inspiration_id:'inspiration', feishu_account:'preview'}],
    projects,
    topics:[{id:'topic-design',project_id:'cala',title:'Cala UI'},...samples],
    tasks:[],
    accounts:[{id:'preview', name:'Demo'}]
  };
}
function readData():PreviewData {
  try {return JSON.parse(localStorage.getItem(storageKey) || 'null') || initialData();}
  catch {return initialData();}
}
let data = readData();
const previewCompactions=new Map<string,{id:string;started:number}>();
const previewTurns=new Map<string,number>();
export async function previewWorkspace<T>(action:string, raw?:unknown):Promise<T> {
  const args = (raw || {}) as Record<string,any>;
  let result:unknown;
  switch (action) {
    case 'pairingEndpoints': return (data.pairing||{local_url:'http://192.168.1.10:4318',remote_url:null}) as T;
    case 'savePairingEndpoints': data.pairing={local_url:args.local_url,remote_url:args.remote_url};break;
    case 'pairingInvite': return {expires_at:Math.floor(Date.now()/1000)+300,qr_payload:{version:1,host_id:'preview-only',...data.pairing,code:'DEMO-NOT-A-REAL-INVITATION'}} as T;
    case 'uploadAttachment': return {id:newId(),name:args.name} as T;
    case 'archiveTopic': {const topic=data.topics.find(t=>t.id===args.id);if(!topic)throw Error('Topic not found');topic.archived=args.archived;topic.archived_at=args.archived?(topic.archived_at||Date.now()):null;break;}
    case 'renameTopic': {const topic=data.topics.find(t=>t.id===args.id);if(!topic||topic.title!==args.previous)throw Error('Topic changed; refresh before renaming');topic.title=args.title;if(topic.presentation)topic.presentation.title=args.title;break;}
    case 'runTopic': {
      const topic=data.topics.find(t=>t.id===args.id);if(!topic)throw Error('Topic not found');
      const tasks=data.tasks.filter(t=>t.topic_id===args.id);
      if(!tasks.length&&!topic.presentation?.sessions.length){const task={id:newId(),topic_id:topic.id,title:topic.title,status:'running',session:{agent:'codex'}};data.tasks.push(task);previewTurns.set(task.id,Date.now());}
      for(const task of tasks)if(task.status==='queued'){task.status='running';previewTurns.set(task.id,Date.now());}
      break;
    }
    case 'devices': return {devices:[]} as T;
    case 'revokeDevice': case 'removePeer': throw Error('Open the desktop app to manage paired devices.');
    case 'compactStatus': {
      const op=previewCompactions.get(args.id);
      const running=Boolean(op&&Date.now()-op.started<2200);
      const task=await previewWorkspace<any>('getTask',{id:args.id});
      const reason=running?'compacting':task.status==='needs_input'?'waiting_for_user':task.status==='running'?'running':null;
      return {supported:true,can_compact:!reason,reason,operation:op?{id:op.id,status:running?'running':'succeeded',error:null}:null} as T;
    }
    case 'compactSession': {
      const prev=previewCompactions.get(args.id);
      if(prev?.id!==args.idempotencyKey)previewCompactions.set(args.id,{id:args.idempotencyKey,started:Date.now()});
      return {id:args.idempotencyKey,status:'running',error:null} as T;
    }
    case 'getTask': {
      const card=data.topics.find(t=>t.presentation?.sessions.some(s=>t.id+'-'+s.id===args.id));
      const session=card?.presentation?.sessions.find(s=>card.id+'-'+s.id===args.id);
      const task=data.tasks.find(t=>t.id===args.id);
      let status=task?.status||(session?.status==='DONE'?'completed':session?.status==='BLOCKED'?'needs_input':'running');
      if(status==='running'){
        const start=previewTurns.get(args.id)??Date.now();previewTurns.set(args.id,start);
        if(Date.now()-start>1800){status='completed';if(task)task.status=status;if(session)session.status='DONE';}
      }
      result={...task,id:args.id,status,session:{context_usage:previewCompactions.has(args.id)?null:{used_tokens:32000,limit_tokens:200000,remaining_percent:84},agent:task?.session.agent||'codex',active_turn_id:status==='running'?'preview-turn':null}};break;
    }
    case 'steer': case 'reply': {
      const topic=args.topic||data.tasks.find(t=>t.id===args.id)?.topic_id;
      const key='cala.preview.chat.'+topic,chat=JSON.parse(localStorage.getItem(key)||'{}');
      chat[args.id]=[...(chat[args.id]||[]),{id:newId(),kind:'user',text:[args.prompt,...(args.attachments||[]).map((item:{name:string})=>'📎 '+item.name)].filter(Boolean).join('\n')}];
      localStorage.setItem(key,JSON.stringify(chat));window.dispatchEvent(new Event('cala:preview-message'));
      const task=data.tasks.find(t=>t.id===args.id);if(task)task.status='completed';
      break;
    }
    case 'reviewDemoTask': {
      const card=data.topics.find(topic=>topic.id===args.topic)?.presentation;
      const session=card?.sessions.find(session=>args.topic+'-'+session.id===args.id);
      if(!card||!session)throw Error('Preview task not found');
      session.status=args.reply===null?'BLOCKED':args.topic===PREVIEW_SESSION_ID?'DONE':'RUNNING';
      card.column=card.sessions.some(session=>session.status==='BLOCKED')?'HITL':card.sessions.every(s=>s.status==='DONE')?'SHIPPED':'EXECUTING';
      break;
    }
    case 'codexAccounts': return structuredClone(data.codex??=[{id:'default',name:'Codex CLI',ready:true}]) as T;
    case 'connectionCatalog': return {feishu:data.accounts,slack:data.slack||[]} as T;
    case 'externalChannels': return [] as T;
    case 'feishuBindings': case 'slackBindings':return {bindings:(data.bindings||[]).filter(b=>b.platform===(action==='slackBindings'?'slack':'feishu'))} as T;
    case 'channelDestination': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.project||b.platform!==args.platform);
      if(args.target)data.bindings.push({project_id:args.project,platform:args.platform,target:args.target,account:args.account,kind:'chat'});break;
    case 'slackAccounts': return structuredClone(data.slack??=[]) as T;
    case 'peers': return {peers:[]} as T;
    case 'providers': return {providers:[{id:'native-'+args.agent,name:'Default login',kind:'subscription',builtin:true},...(args.agent==='codex'||args.agent==='claude'?[{id:'preview-openrouter',name:'OpenRouter',kind:'api',source:'openrouter'}]:[])]} as T;
    case 'agents': return {agents:['codex','claude','agy','opencode'].map(id=>({id,defaults:{permission_mode:'ask_for_approval'},capabilities:{steer:id==='codex',permission_modes:['codex','claude'].includes(id)?['ask_for_approval','approve_for_me','full_access']:['ask_for_approval','full_access'],model_catalog:false}}))} as T;
    case 'sessionConfig': {
      const topic=data.topics.find(t=>t.presentation?.sessions.some(s=>t.id+'-'+s.id===args.id));
      const session=topic?.presentation?previewCardMetrics(topic.presentation).presentation.sessions.find(s=>topic.id+'-'+s.id===args.id):undefined;
      const saved=data.tasks.find(t=>t.id===args.id)?.session;
      const agent=session?.agent||saved?.agent||'codex';
      return structuredClone({selected:data.sessionConfigs?.[args.id]||{agent,provider_id:saved?.provider_id||'native-'+agent,model:session?.model||saved?.model||null,permission_mode:saved?.permission_mode||'ask_for_approval'},effective:null,pending:false,can_update:true}) as T;
    }
    case 'updateSessionConfig': {const {id,hostId,...config}=args;config.provider_id??='native-'+config.agent;(data.sessionConfigs??={})[id]=config;result={selected:config,effective:null,pending:false,can_update:true};break;}
    case 'models': return {agent:args.agent,status:'unsupported',models:[]} as T;
    case 'orchestrator': return structuredClone(data.orchestrators&&args.id in data.orchestrators?data.orchestrators[args.id]:{agent:'agy'}) as T;
    case 'setOrchestrator': (data.orchestrators??={})[args.id]=args.config;break;
    case 'projectSettings': {const project=data.projects.find(p=>p.id===args.id);if(!project)throw Error('Project not found');const {id,hostId,...patch}=args;Object.assign(project,patch);result=project;break;}
    case 'feishuStatus': return {phase:'idle'} as T;
    case 'addCodexAccount': {const account={id:newId(),name:args.name,ready:false};(data.codex??=[]).push(account);result=account;break;}
    case 'loginCodexAccount': case 'configureSlack': case 'startSlack': case 'stopSlack': case 'pairPeer': throw Error('Open the desktop app to connect accounts or devices.');
    case 'saveFeishuBinding': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.project_id||b.platform!=='feishu');data.bindings.push({project_id:args.project_id,account:args.account,target:args.target,platform:'feishu',kind:'chat'});break;
    case 'removeFeishuBinding': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.id||b.platform!=='feishu');break;
    case 'deviceSnapshot': return structuredClone({projects:data.projects,topics:data.topics,tasks:data.tasks}) as T;
    case 'spaces': return structuredClone(data.spaces) as T;
    case 'accounts': return structuredClone(data.accounts) as T;
    case 'snapshot': {
      const projects = data.projects.filter(p => p.space_id === args.id);
      const topics = data.topics.filter(t => projects.some(p => p.id === t.project_id));
      const tasks = data.tasks.filter(t => topics.some(topic => topic.id === t.topic_id));
      return structuredClone({projects,topics:topics.map(topic=>{
        if(topic.presentation)return {...topic,...previewCardMetrics(topic.presentation),...(topic.archived?{status:'archived'}:{})};
        const runs=tasks.filter(task=>task.topic_id===topic.id);
        return {...topic,status:topic.archived?'archived':runs.some(task=>['waiting_for_approval','needs_input','interrupted','failed'].includes(task.status))?'needs_you':runs.length&&runs.every(task=>task.status==='completed')?'done':'working'};
      }),tasks}) as T;
    }
    case 'createSpace': {
      const id = newId();
      const space = {id,name:args.name,icon:args.icon,inspiration_id:newId(),feishu_account:'preview'};
      data.spaces.push(space);
      data.projects.push({id:space.inspiration_id,name:'Inspiration',space_id:id});
      result = space;
      break;
    }
    case 'updateSpace': {
      const space = data.spaces.find(s => s.id === args.id);
      if (!space) throw Error('Space not found');
      space.name = args.name ?? space.name;
      space.icon = args.icon ?? space.icon;
      space.feishu_account = args.feishu_account ?? space.feishu_account;
      if(args.connections){space.feishu_connections=args.connections.feishu;space.slack_connections=args.connections.slack;}
      result = space;
      break;
    }
    case 'createAccount': {
      const account = {id:newId(),name:args.name};
      data.accounts.push(account);
      result = account;
      break;
    }
    case 'project': {
      const project = {id:newId(),name:args.name,space_id:args.space_id,workdir:args.workdir,default_agent:args.default_agent,default_provider_id:args.default_provider_id,default_model:args.default_model,default_worktree:args.default_worktree};
      data.projects.push(project);
      result = project;
      break;
    }
    case 'startTopic': {
      const topic={id:newId(),title:args.title,project_id:args.project_id,prompt:args.prompt,worktree:args.worktree,orchestrate:args.orchestrate};
      const task={id:newId(),title:args.title,topic_id:topic.id,status:'queued',prompt:args.prompt,session:{agent:args.orchestrate?'agy':args.agent||'codex',provider_id:args.provider_id,model:args.model,permission_mode:args.orchestrate?'ask_for_approval':args.permission_mode||'ask_for_approval'},preview:true};
      data.topics.push(topic);data.tasks.push(task);result={topic,task};break;
    }
    case 'topic': {
      const topic = {id:newId(),title:args.title,project_id:args.project_id};
      data.topics.push(topic);
      result = topic;
      break;
    }
    case 'presentation': {
      const topic=data.topics.find(t=>t.id===args.id);
      if (topic?.presentation) {
        if (args.branch) topic.presentation.selectedBranch=args.branch;
        if (args.column) topic.presentation.column=args.column;
        result=topic;
      }
      break;
    }
    case 'task': {
      const task = {id:newId(),title:args.title,topic_id:args.topic_id,status:'queued',session:{agent:args.agent || 'codex',provider_id:args.provider_id,model:args.model,permission_mode:args.permission_mode||'ask_for_approval'}};
      data.tasks.push(task);
      result = task;
      break;
    }
    default: throw Error('Unsupported preview action: ' + action);
  }
  try {localStorage.setItem(storageKey,JSON.stringify(data));} catch { /* Keep this preview usable in memory. */ }
  return structuredClone(result) as T;
}
