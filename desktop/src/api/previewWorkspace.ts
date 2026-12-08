import {previewSources,sourceSummary} from './previewTopicSources';
import type {TopicSource} from '../features/topics/TopicSources';
import {newId} from '../ui/newId';
import {ensureRadar,demoEvidence,previewRadarPage,previewFindings} from './previewRadar';
import {previewCardMetrics} from './previewCardMetrics';
import {previewSession,PREVIEW_SESSION_ID} from '../features/session/previewSession';
import {INITIAL_CARDS} from '../features/topics/initialTopics';
import type {Topic as BoardCard} from '../features/topics/topic';
// Local data adapter for the browser preview. It never contacts a Host.
import type {Account} from './accounts';
type Named = {id:string; name:string};
type Space = Named & {icon?:string;inspiration_id:string; feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Project = Named & {space_id:string; workdir?:string | null;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Topic = {archived_at?:number|null;archived?:boolean;id:string; project_id:string; title:string; presentation?:BoardCard};
type Task = {id:string; topic_id:string; title:string; status:string; session:{agent:string;provider_id?:string;model?:string;reasoning_effort?:string|null;permission_mode?:string}};
type PreviewData = {agentDefaults?:Record<string,any>;subscriptionPolicies?:Record<string,boolean>;subscriptionAccounts?:Record<string,any[]>;topicSources?:Record<string,TopicSource[]>;pairing?:{local_url:string;remote_url:string|null};scannerSettings?:{channel:string;concurrency:number}[];accountPolicies?:Record<string,{account:string|null;auto_switch:boolean}>;providers?:any[];radars?:Record<string,any>;spaces:Space[]; projects:Project[]; topics:Topic[]; tasks:Task[]; accounts:Named[]; bindings?:{account:string;project_id:string;target:string;platform:string;kind:string}[];codex?:Account[];slack?:Account[];orchestrators?:Record<string,{agent:string;model?:string|null}|null>;sessionConfigs?:Record<string,any>};
const previewPools=[
  {id:'chatgpt-pool',name:'ChatGPT',kind:'subscription',source:'chatgpt',native_agent:'codex',gateway_authorization:true,agents:['codex','pi','dsh','claude','opencode'],actions:[]},
  {id:'claude-pool',name:'Claude',kind:'subscription',source:'claude',native_agent:'claude',agents:['claude'],actions:[]}
];
function previewConfig(selected:Record<string,any>){
  return {selected,effective:null,pending:false,can_update:true,account_fallback:previewPools.some(p=>p.id===selected.provider_id)||(selected.agent==='codex'&&selected.provider_id==='native-codex')};
}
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
data.topicSources??={'topic-design':previewSources()};
const previewCompactions=new Map<string,{id:string;started:number}>();
const previewTurns=new Map<string,number>();
export async function previewWorkspace<T>(action:string, raw?:unknown):Promise<T> {
  const args = (raw || {}) as Record<string,any>;
  let result:unknown;
  switch (action) {
    case 'pairingEndpoints': return (data.pairing||{local_url:'http://192.168.1.10:4318',remote_url:null}) as T;
    case 'savePairingEndpoints': data.pairing={local_url:args.local_url,remote_url:args.remote_url};break;
    case 'pairingInvite': return {expires_at:Math.floor(Date.now()/1000)+300,qr_payload:{version:1,host_id:'preview-only',...data.pairing,code:'DEMO-NOT-A-REAL-INVITATION'}} as T;
    case 'gitStatus': return {installed:false,platform:'macos',demo:true} as T;
    case 'radarScanners': return {scanners:data.scannerSettings||[{channel:'github',concurrency:2},{channel:'gmail',concurrency:1},{channel:'reddit',concurrency:2}]} as T;
    case 'updateRadarScanner': {data.scannerSettings??=[{channel:'github',concurrency:2},{channel:'gmail',concurrency:1},{channel:'reddit',concurrency:2}];const row=data.scannerSettings.find(s=>s.channel===args.channel)!;row.concurrency=args.concurrency;result=row;break;}
    case 'reorderAccounts': {const rows=await previewWorkspace<any[]>('codexAccounts');data.codex=args.ids.map((id:string)=>rows.find(a=>a.id===id));break;}
    case 'projectAccount': return (data.accountPolicies?.[args.id]||{account:null,auto_switch:false}) as T;
    case 'setProjectAccount': case 'setTaskAccount': (data.accountPolicies??={})[args.id]={account:args.account,auto_switch:args.auto_switch};break;
    case 'archiveTopic': {const topic=data.topics.find(t=>t.id===args.id);if(!topic)throw Error('Topic not found');topic.archived=args.archived;topic.archived_at=args.archived?(topic.archived_at||Date.now()):null;break;}
    case 'renameTopic': {const topic=data.topics.find(t=>t.id===args.id);if(!topic||topic.title!==args.previous)throw Error('Topic changed; refresh before renaming');topic.title=args.title;if(topic.presentation)topic.presentation.title=args.title;break;}
    case 'runTopic': {
      const topic=data.topics.find(t=>t.id===args.id);if(!topic)throw Error('Topic not found');
      const tasks=data.tasks.filter(t=>t.topic_id===args.id);
      if(!tasks.length&&!topic.presentation?.sessions.length){const task={id:newId(),topic_id:topic.id,title:topic.title,status:'running',session:{agent:'codex'}};data.tasks.push(task);previewTurns.set(task.id,Date.now());}
      for(const task of tasks)if(task.status==='queued'){task.status='running';previewTurns.set(task.id,Date.now());}
      break;
    }
    case 'portPreview': case 'closePortPreview': throw Error('Open the desktop app to preview an execution device.');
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
      result={...task,id:args.id,status,session:{auto_switch:data.accountPolicies?.[args.id]?.auto_switch||false,context_usage:previewCompactions.has(args.id)?null:{used_tokens:32000,limit_tokens:200000,remaining_percent:89},agent:task?.session.agent||'codex',active_turn_id:status==='running'?'preview-turn':null}};break;
    }
    case 'uploadAttachment': return {id:newId(),name:args.name} as T;
    case 'steer': case 'reply': {
      const topic=args.topic||data.tasks.find(t=>t.id===args.id)?.topic_id;
      const key='cala.preview.chat.'+topic,chat=JSON.parse(localStorage.getItem(key)||'{}');
      chat[args.id]=[...(chat[args.id]||[]),{id:newId(),kind:'user',text:[args.prompt,...(args.attachments||[]).map((a:any)=>'📎 '+a.name)].join('\n')}];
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
    case 'workspaceCatalog': return {feishu:data.accounts.map(row=>({...row,key:row.id,hostId:''})),slack:(data.slack||[]).map(row=>({...row,key:row.id,hostId:''})),devices:[]} as T;
    case 'connectionCatalog': return {feishu:data.accounts,slack:data.slack||[]} as T;
    case 'externalChannels': return [] as T;
    case 'feishuBindings': case 'slackBindings':return {bindings:(data.bindings||[]).filter(b=>b.platform===(action==='slackBindings'?'slack':'feishu'))} as T;
    case 'channelDestination': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.project||b.platform!==args.platform);
      if(args.target)data.bindings.push({project_id:args.project,platform:args.platform,target:args.target,account:args.account,kind:'chat'});break;
    case 'slackAccounts': return structuredClone(data.slack??=[]) as T;
    case 'peers': return {peers:[]} as T;
    case 'radar': {const {findings,...meta}=ensureRadar(data.radars??={},args.project);return structuredClone(meta) as T;}
    case 'radarFindings': return previewFindings(ensureRadar(data.radars??={},args.project),args) as T;
    case 'radarPolicy': data.radars![args.project].auto_start=args.auto_start;break;
    case 'radarRun': data.radars![args.project].running=args.running;break;
    case 'radarSource': data.radars![args.project].sources.push({id:newId(),kind:args.kind,target:args.target||'Project group',account:args.account||'',enabled:true});break;
    case 'radarToggle': data.radars![args.project].sources.find((s:any)=>s.id===args.id).enabled=args.enabled;break;
    case 'radarRemove': data.radars![args.project].sources=data.radars![args.project].sources.filter((s:any)=>s.id!==args.id);break;
    case 'radarEvidence': {const f=ensureRadar(data.radars??={},args.project).findings.find((f:any)=>f.id===args.id);return previewRadarPage(demoEvidence(f).filter(e=>!args.q||e.text.toLowerCase().includes(args.q.toLowerCase())),args,'evidence') as T;}
    case 'radarFinding': {const f=data.radars![args.project].findings.find((f:any)=>f.id===args.id);if(args.action==='start'){if(!f.topic_id){f.topic_id=newId();data.topics.push({id:f.topic_id,project_id:args.project,title:f.title});data.tasks.push({id:newId(),topic_id:f.topic_id,title:f.title,status:'queued',session:{agent:'codex'}})}f.status='working';result={topic_id:f.topic_id}}else f.status=args.action==='archive'?'archived':'pending';break;}
    case 'emailAccounts': return {accounts:['feedback@example.test']} as T;
    case 'gmailAccounts': return {accounts:['cala.demo@gmail.com']} as T;
    case 'gmailLabels': return {labels:[{id:'INBOX',name:'Inbox'},{id:'demo-feedback',name:'Product feedback'},{id:'demo-support',name:'Support'}]} as T;
    case 'emailFolders': return {folders:['INBOX','Feedback','Support']} as T;
    case 'gmailPreview': return {sample_url:null} as T;
    case 'connectGmail': case 'emailConnect': case 'emailDiscover': throw Error('请在桌面 App 连接真实邮箱。');
    case 'topicSources': {const all=data.topicSources?.[args.id]||[];let items=all;if(args.target){const source=all.find(s=>s.id===args.target);items=source?Array.from({length:source.evidence_count},(_,i)=>({...source,item_id:source.item_id+'-'+i,evidence_count:1,excerpt:i===0?source.excerpt:['在另一台设备上也能复现。','导出后才出现，预览没有问题。'][i%2]})):[];}const offset=args.offset||0;return {items:items.slice(offset,offset+20),next_offset:items.length>offset+20?offset+20:null,target_count:all.length,evidence_count:sourceSummary(all).evidence_count} as T;}
    case 'addTopicSource': {const url=new URL(args.url);if(!['http:','https:'].includes(url.protocol))throw Error('Use an http or https source link');const items=(data.topicSources??={})[args.id]??=[];if(!items.some(s=>s.open_url===url.href)){const id=newId();items.push({id,item_id:id,manual_id:id,platform:url.hostname==='github.com'?'github':'link',label:args.label||url.hostname,open_url:url.href,evidence_count:1});}break;}
    case 'removeTopicSource': {data.topicSources![args.id]=(data.topicSources?.[args.id]||[]).filter(s=>s.manual_id!==args.source);break;}
    case 'tokenActivity': {
      const seed=Array.from(String(args.project_id||'all')).reduce((sum,c)=>sum+c.charCodeAt(0),0);
      const days=args.boundaries_ms.slice(0,-1).map((from_ms:number,i:number)=>{
        const date=new Date(from_ms),active=date.getDay()!==0&&(i+seed)%7>1&&from_ms<=Date.now();
        const total=active?Math.round((Math.sin(i*.37+seed)+1.1)*42000+(i%11)*2100):0;
        return {from_ms,to_ms:args.boundaries_ms[i+1],total_tokens:total,complete:true,turns:total?Math.ceil(total/8500):0};
      });
      const labels=args.group_by==='agent'?['codex','claude']:['gpt-6.2','claude-sonnet'];
      const groups=args.group_by==='none'?[]:labels.map((label,index)=>({id:label,label,days:days.map((day:any,i:number)=>({...day,total_tokens:i%2===index?day.total_tokens:0,turns:i%2===index?day.turns:0}))}));
      return {days,groups,devices:[{id:'preview',name:'Demo',report:{days}}]} as T;
    }
    case 'workspaceMonitor': case 'monitor': return {total_tokens:24800,complete:false,output_tokens_per_second:null} as T;
    case 'devices': return {devices:[]} as T;
    case 'orchestrations': return [] as T;
    case 'agentInstallations': return {agents:['codex','claude','opencode','agy','pi','dsh'].map(id=>({id,installed:true,installable:false}))} as T;
    case 'agentDefault': return {selection:data.agentDefaults?.[args.agent]??null} as T;
    case 'saveAgentDefault': {
      const {agent,hostId,...selection}=args;
      (data.agentDefaults??={})[agent]=selection;
      result={selection};break;
    }
    case 'resetAgentDefault': delete data.agentDefaults?.[args.agent];result={selection:null};break;
    case 'providerPresets': return [{id:'openai',name:'OpenAI API'},{id:'openrouter',name:'OpenRouter'}] as T;
    case 'subscriptionPolicy': return {auto_switch:data.subscriptionPolicies?.[args.source]??false} as T;
    case 'saveSubscriptionPolicy': (data.subscriptionPolicies??={})[args.source]=args.auto_switch;break;
    case 'subscriptionAccounts':
    case 'addSubscriptionAccount':
    case 'reorderSubscriptionAccounts': {
      const chatgpt=args.source==='chatgpt',account=chatgpt?'default':'claude-default';
      const rows=(data.subscriptionAccounts??={})[args.source]??=[{id:account,name:'Default',connection_id:chatgpt?'native-codex':'native-claude',is_default:true,native:{ready:false},gateway:{}}];
      if(action==='subscriptionAccounts')return {accounts:structuredClone(rows)} as T;
      if(action==='addSubscriptionAccount'){
        const id=newId();rows.push({id,name:args.name,is_default:false,connection_id:(chatgpt?'account-':'claude-account-')+id,native:{ready:false},gateway:{}});
      }else data.subscriptionAccounts[args.source]=args.ids.map((id:string)=>rows.find(a=>a.id===id));
      break;
    }
    case 'loginSubscriptionAccount':case 'authorizeSubscription':case 'agentExecutable':case 'installAgent':throw Error('请在桌面 App 操作执行设备。');
    case 'providerUsage': return {host_id:'preview',providers:[{id:'native-codex',quota:{status:'available',observed_at_ms:Date.now(),windows:[{id:'primary',label:'5h',used_percent:23,resets_at_ms:Date.now()+3600000},{id:'weekly',label:'Weekly',used_percent:61,resets_at_ms:Date.now()+86400000}]}},{id:'native-claude',quota:{status:'unavailable',windows:[]}}]} as T;
    case 'providers': {
      const native=['codex','claude','opencode','agy'].map(agent=>({id:'native-'+agent,name:agent+' · Default login',kind:'subscription',builtin:true,agents:[agent],actions:[]}));
      const providers=[...native,...previewPools,...(data.providers||[])];return {providers:providers.filter(p=>!args.agent||p.agents.includes(args.agent))} as T;
    }
    case 'createProvider': {
      if(args.api_key)throw Error('请在桌面 App 保存真实 API Key。');
      const account={id:newId(),name:args.name,ready:false};(data.codex??=[]).push(account);result={id:'account-'+account.id,name:args.name,kind:'subscription',agents:['codex'],actions:['login']};(data.providers??=[]).push(result);break;
    }
    case 'updateProvider': {if(args.api_key)throw Error('请在桌面 App 更新真实 API Key。');const item=data.providers?.find(p=>p.id===args.id);if(item)item.name=args.name;result=item;break;}
    case 'deleteProvider': data.providers=(data.providers||[]).filter(p=>p.id!==args.id);break;
    case 'loginProvider': case 'removePeer': case 'revokeDevice': throw Error('请在桌面 App 操作真实设备或登录。');
    case 'agents': return {agents:['codex','claude','opencode','agy'].map(id=>({id,defaults:{permission_mode:'ask_for_approval'},capabilities:{steer:id==='codex',permission_modes:['codex','claude'].includes(id)?['ask_for_approval','approve_for_me','full_access']:['ask_for_approval','full_access'],model_catalog:['codex','claude','agy'].includes(id)}}))} as T;
    case 'sessionConfig': {
      const topic=data.topics.find(t=>t.presentation?.sessions.some(s=>t.id+'-'+s.id===args.id));
      const session=topic?.presentation?previewCardMetrics(topic.presentation).presentation.sessions.find(s=>topic.id+'-'+s.id===args.id):undefined;
      const saved=data.tasks.find(t=>t.id===args.id)?.session;
      const agent=session?.agent||saved?.agent||'codex';
      return structuredClone(previewConfig(data.sessionConfigs?.[args.id]||{agent,provider_id:saved?.provider_id||'native-'+agent,model:session?.model||saved?.model||null,reasoning_effort:session?.reasoning_effort||saved?.reasoning_effort||null,permission_mode:saved?.permission_mode||'ask_for_approval'})) as T;
    }
    case 'updateSessionConfig': {const {id,hostId,...config}=args;config.provider_id??='native-'+config.agent;(data.sessionConfigs??={})[id]=config;result=previewConfig(config);break;}
    case 'models': if(args.agent==='agy')return {agent:'agy',status:'available',models:[{"id": "gemini-4-neon", "name": "Gemini 4 Neon", "is_default": true, "reasoning_efforts": ["low", "medium", "high", "xhigh"], "default_reasoning_effort": "high"}, {"id": "gemini-4-carbon", "name": "Gemini 4 Carbon", "is_default": false, "reasoning_efforts": ["low", "medium", "high"], "default_reasoning_effort": "high"}, {"id": "gemini-4-hydrogen", "name": "Gemini 4 Hydrogen", "is_default": false, "reasoning_efforts": ["low", "medium", "high", "xhigh"], "default_reasoning_effort": "high"}, {"id": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)", "is_default": false, "reasoning_efforts": [], "default_reasoning_effort": null}, {"id": "gemini-pro-orchestrator", "name": "Orchestrator (Carbon)", "is_default": false, "reasoning_efforts": [], "default_reasoning_effort": null}, {"id": "gemini-pro-orchestrator-argon", "name": "Orchestrator (Argon)", "is_default": false, "reasoning_efforts": [], "default_reasoning_effort": null}, {"id": "claude-opus-5-5", "name": "Claude Opus 5.5", "is_default": false, "reasoning_efforts": ["low", "medium", "high"], "default_reasoning_effort": "medium"}, {"id": "claude-sonnet-5-5", "name": "Claude Sonnet 5.5", "is_default": false, "reasoning_efforts": ["low", "medium", "high"], "default_reasoning_effort": "medium"}]} as T;return {agent:args.agent,status:['codex','claude','agy'].includes(args.agent)?'available':'unsupported',models:args.agent==='codex'?[{id:'GPT-6.2',name:'GPT-6.2',reasoning_efforts:['low','medium','high','xhigh'],is_default:true}]:args.agent==='claude'?[{id:'Claude Sonnet',name:'Claude Sonnet',reasoning_efforts:['low','medium','high']}]:[]} as T;
    case 'orchestrator': return structuredClone(data.orchestrators&&args.id in data.orchestrators?data.orchestrators[args.id]:{agent:'agy'}) as T;
    case 'setOrchestrator': (data.orchestrators??={})[args.id]=args.config;break;
    case 'projectSettings': {const project=data.projects.find(p=>p.id===args.id);if(!project)throw Error('Project not found');const {id,hostId,...patch}=args;Object.assign(project,patch);result=project;break;}
    case 'feishuStatus': return {phase:'idle'} as T;
    case 'addCodexAccount': {const account={id:newId(),name:args.name,ready:false};(data.codex??=[]).push(account);result=account;break;}
    case 'loginCodexAccount': case 'configureSlack': case 'startSlack': case 'stopSlack': case 'pairSshPeer': case 'pairPeer': throw Error('Open the desktop app to connect accounts or devices.');
    case 'saveFeishuBinding': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.project_id||b.platform!=='feishu');data.bindings.push({project_id:args.project_id,account:args.account,target:args.target,platform:'feishu',kind:'chat'});break;
    case 'removeFeishuBinding': data.bindings=(data.bindings||[]).filter(b=>b.project_id!==args.id||b.platform!=='feishu');break;
    case 'deviceSnapshot': return structuredClone({projects:data.projects,topics:data.topics,tasks:data.tasks}) as T;
    case 'spaces': return structuredClone(data.spaces) as T;
    case 'accounts': return structuredClone(data.accounts) as T;
    case 'snapshot': {
      const projects = data.projects.filter(p => p.space_id === args.id);
      const topics = data.topics.filter(t => projects.some(p => p.id === t.project_id));
      const tasks = data.tasks.filter(t => topics.some(topic => topic.id === t.topic_id));
      return structuredClone({projects,topics:topics.map(original=>{
        const topic={...original,source_summary:sourceSummary(data.topicSources?.[original.id]||[])};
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
      const project = {id:newId(),name:args.name,space_id:args.space_id,workdir:args.workdir,default_agent:args.default_agent,default_provider_id:args.default_provider_id,default_model:args.default_model,default_worktree:true};
      data.projects.push(project);
      result = project;
      break;
    }
    case 'startTopic': {
      const topic={id:newId(),title:args.title,project_id:args.project_id,prompt:args.prompt,worktree:true,orchestrate:args.orchestrate};
      const task={id:newId(),title:args.title,topic_id:topic.id,status:'queued',prompt:[args.prompt,...(args.attachments||[]).map((a:any)=>'📎 '+a.name)].filter(Boolean).join('\n'),session:{agent:args.orchestrate?'agy':args.agent||'codex',provider_id:args.provider_id,model:args.model,reasoning_effort:args.reasoning_effort,permission_mode:args.orchestrate?'ask_for_approval':args.permission_mode||'ask_for_approval'},preview:true};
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
      const task = {id:newId(),title:args.title,topic_id:args.topic_id,status:'queued',prompt:[args.prompt,...(args.attachments||[]).map((a:any)=>'📎 '+a.name)].filter(Boolean).join('\n'),session:{agent:args.agent || 'codex',provider_id:args.provider_id,model:args.model,reasoning_effort:args.reasoning_effort,permission_mode:args.permission_mode||'ask_for_approval'}};
      data.tasks.push(task);
      result = task;
      break;
    }
    default: throw Error('Unsupported preview action: ' + action);
  }
  try {localStorage.setItem(storageKey,JSON.stringify(data));} catch { /* Keep this preview usable in memory. */ }
  return structuredClone(result) as T;
}
