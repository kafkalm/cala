import {previewCardMetrics} from './previewCardMetrics';
import {previewSession,PREVIEW_SESSION_ID} from '../features/session/previewSession';
import {INITIAL_CARDS} from '../features/topics/initialTopics';
import type {Topic as BoardCard} from '../features/topics/topic';
// Local data adapter for the browser preview. It never contacts a Host.
import type {Account} from './accounts';
type Named = {id:string; name:string};
type Space = Named & {icon?:string;inspiration_id:string; feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Project = Named & {space_id:string; workdir?:string | null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Topic = {id:string; project_id:string; title:string; presentation?:BoardCard};
type Task = {id:string; topic_id:string; title:string; status:string; session:{agent:string;provider_id?:string;model?:string;permission_mode?:string}};
type PreviewData = {spaces:Space[]; projects:Project[]; topics:Topic[]; tasks:Task[]; accounts:Named[]; bindings?:{account:string;project_id:string;target:string;platform:string;kind:string}[];codex?:Account[];slack?:Account[];orchestrators?:Record<string,{agent:string;model?:string|null}|null>;sessionConfigs?:Record<string,any>;designFixtures?:boolean};
const storageKey = 'cala.preview.workspace.v3';
function initialData():PreviewData {
  return {
    spaces:[{id:'personal', name:'Personal', inspiration_id:'inspiration', feishu_account:'preview'}],
    projects:[{id:'inspiration', name:'Inspiration', space_id:'personal'}, {id:'cala', name:'Cala', space_id:'personal'}],
    topics:[{id:'topic-design', project_id:'cala', title:'Cala UI'}],
    tasks:[],
    accounts:[{id:'preview', name:'Demo'}]
  };
}
function readData():PreviewData {
  try {return JSON.parse(localStorage.getItem(storageKey) || 'null') || initialData();}
  catch {return initialData();}
}
let data = readData();
const previewTurns=new Map<string,number>();
// Restore the approved design examples only in the browser's Personal Space.
if (!window.calaSpaces && !data.designFixtures) {
  for (const id of ['PRJ_TITAN','PRJ_HYDRA']) if (!data.projects.some(p=>p.id===id)) data.projects.push({id,name:id,space_id:'personal'});
  for (const card of INITIAL_CARDS) if (!data.topics.some(t=>t.id===card.id)) {
    data.topics.push({id:card.id,project_id:card.project==='INSPIRATION'?'inspiration':card.project,title:card.title,presentation:structuredClone(card)});
  }
  data.designFixtures=true;
  localStorage.setItem(storageKey,JSON.stringify(data));
}

if(!window.calaSpaces&&!data.topics.some(t=>t.id===PREVIEW_SESSION_ID)){data.topics.push({id:PREVIEW_SESSION_ID,project_id:'cala',title:previewSession.title,presentation:structuredClone(previewSession)});localStorage.setItem(storageKey,JSON.stringify(data));}

export async function previewWorkspace<T>(action:string, raw?:unknown):Promise<T> {
  const args = (raw || {}) as Record<string,any>;
  let result:unknown;
  switch (action) {
    case 'getTask': {
      const card=data.topics.find(t=>t.presentation?.sessions.some(s=>t.id+'-'+s.id===args.id));
      const session=card?.presentation?.sessions.find(s=>card.id+'-'+s.id===args.id);
      const task=data.tasks.find(t=>t.id===args.id);
      let status=task?.status||(session?.status==='DONE'?'completed':session?.status==='BLOCKED'?'needs_input':'running');
      if(status==='running'){
        const start=previewTurns.get(args.id)??Date.now();previewTurns.set(args.id,start);
        if(Date.now()-start>1800){status='completed';if(task)task.status=status;if(session)session.status='DONE';}
      }
      result={...task,id:args.id,status,session:{agent:task?.session.agent||'codex',active_turn_id:status==='running'?'preview-turn':null}};break;
    }
    case 'steer': case 'reply': {
      const topic=args.topic||data.tasks.find(t=>t.id===args.id)?.topic_id;
      const key='cala.preview.chat.'+topic,chat=JSON.parse(localStorage.getItem(key)||'{}');
      chat[args.id]=[...(chat[args.id]||[]),{id:crypto.randomUUID(),kind:'user',text:args.prompt}];
      localStorage.setItem(key,JSON.stringify(chat));window.dispatchEvent(new Event('cala:preview-message'));
      const task=data.tasks.find(t=>t.id===args.id);if(task)task.status='completed';
      break;
    }
    case 'reviewDemoTask': {
      const card=data.topics.find(topic=>topic.id===args.topic)?.presentation;
      const session=card?.sessions.find(session=>args.topic+'-'+session.id===args.id);
      if(!card||!session)throw Error('Preview task not found');
      session.status=args.decision==='reset'?'BLOCKED':args.topic===PREVIEW_SESSION_ID?'DONE':'RUNNING';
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
    case 'agents': return {agents:['codex','claude','gemini','opencode'].map(id=>({id,defaults:{permission_mode:'ask_for_approval'},capabilities:{steer:id==='codex',permission_modes:['codex','claude'].includes(id)?['ask_for_approval','approve_for_me','full_access']:['ask_for_approval','full_access'],model_catalog:false}}))} as T;
    case 'sessionConfig': {
      const topic=data.topics.find(t=>t.presentation?.sessions.some(s=>t.id+'-'+s.id===args.id));
      const session=topic?.presentation?previewCardMetrics(topic.presentation).presentation.sessions.find(s=>topic.id+'-'+s.id===args.id):undefined;
      const saved=data.tasks.find(t=>t.id===args.id)?.session;
      const agent=session?.agent||saved?.agent||'codex';
      return structuredClone({selected:data.sessionConfigs?.[args.id]||{agent,provider_id:saved?.provider_id||'native-'+agent,model:session?.model||saved?.model||null,permission_mode:saved?.permission_mode||'ask_for_approval'},effective:null,pending:false,can_update:true}) as T;
    }
    case 'updateSessionConfig': {const {id,hostId,...config}=args;config.provider_id??='native-'+config.agent;(data.sessionConfigs??={})[id]=config;result={selected:config,effective:null,pending:false,can_update:true};break;}
    case 'models': return {agent:args.agent,status:'unsupported',models:[]} as T;
    case 'orchestrator': return structuredClone(data.orchestrators&&args.id in data.orchestrators?data.orchestrators[args.id]:{agent:'gemini'}) as T;
    case 'setOrchestrator': (data.orchestrators??={})[args.id]=args.config;break;
    case 'projectSettings': {const project=data.projects.find(p=>p.id===args.id);if(!project)throw Error('Project not found');const {id,hostId,...patch}=args;Object.assign(project,patch);result=project;break;}
    case 'feishuStatus': return {phase:'idle'} as T;
    case 'addCodexAccount': {const account={id:crypto.randomUUID(),name:args.name,ready:false};(data.codex??=[]).push(account);result=account;break;}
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
        if(topic.presentation)return {...topic,...previewCardMetrics(topic.presentation)};
        const runs=tasks.filter(task=>task.topic_id===topic.id);
        return {...topic,status:runs.some(task=>['waiting_for_approval','needs_input','interrupted','failed'].includes(task.status))?'needs_you':runs.length&&runs.every(task=>task.status==='completed')?'done':'working'};
      }),tasks}) as T;
    }
    case 'createSpace': {
      const id = crypto.randomUUID();
      const space = {id,name:args.name,icon:args.icon,inspiration_id:crypto.randomUUID(),feishu_account:'preview'};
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
      const account = {id:crypto.randomUUID(),name:args.name};
      data.accounts.push(account);
      result = account;
      break;
    }
    case 'project': {
      const project = {id:crypto.randomUUID(),name:args.name,space_id:args.space_id,workdir:args.workdir,default_agent:args.default_agent,default_provider_id:args.default_provider_id,default_model:args.default_model,default_worktree:args.default_worktree};
      data.projects.push(project);
      result = project;
      break;
    }
    case 'startTopic': {
      const topic={id:crypto.randomUUID(),title:args.title,project_id:args.project_id,prompt:args.prompt,worktree:args.worktree,orchestrate:args.orchestrate};
      const task={id:crypto.randomUUID(),title:args.title,topic_id:topic.id,status:'queued',prompt:args.prompt,session:{agent:args.orchestrate?'gemini':args.agent||'codex',provider_id:args.provider_id,model:args.model,permission_mode:args.orchestrate?'ask_for_approval':args.permission_mode||'ask_for_approval'},preview:true};
      data.topics.push(topic);data.tasks.push(task);result={topic,task};break;
    }
    case 'topic': {
      const topic = {id:crypto.randomUUID(),title:args.title,project_id:args.project_id};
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
      const task = {id:crypto.randomUUID(),title:args.title,topic_id:args.topic_id,status:'queued',session:{agent:args.agent || 'codex',provider_id:args.provider_id,model:args.model,permission_mode:args.permission_mode||'ask_for_approval'}};
      data.tasks.push(task);
      result = task;
      break;
    }
    default: throw Error('Unsupported preview action: ' + action);
  }
  try {localStorage.setItem(storageKey,JSON.stringify(data));} catch { /* Keep this preview usable in memory. */ }
  return structuredClone(result) as T;
}
