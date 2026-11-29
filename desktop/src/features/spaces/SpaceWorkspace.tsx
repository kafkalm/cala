import React,{useEffect,useRef,useState} from 'react';
import {Plus,Settings2} from 'lucide-react';
import {useAppearance} from '../../useAppearance';
import {ProjectNavigation} from '../projects/ProjectNavigation';
import type {NamedProject} from '../projects/useProjects';
import type {Agent} from '../projects/ProjectSetup';

type Named={id:string;name:string};
type Space=Named & {inspiration_id:string; default_provider:string; feishu_account:string};
type Task={id:string;topic_id:string;title:string;status:string;session:{provider:string}};
type Snapshot={projects:Named[];topics:{id:string;project_id:string;title:string}[];tasks:Task[]};
declare global { interface Window {calaSpaces?: <T>(action:string,args?:unknown)=>Promise<T>} }
function host<T>(op:string,args?:unknown){return window.calaSpaces!<T>(op,args);}
const providers=['codex','claude','opencode','gemini'];
const stages=['待开始','进行中','待我处理','待跟进','已完成'];
function stage(tasks:Task[]){
  if(tasks.some(t=>['waiting_for_approval','needs_input'].includes(t.status)))return stages[2];
  if(tasks.some(t=>t.status==='running'))return stages[1];
  if(tasks.some(t=>['interrupted','failed'].includes(t.status)))return stages[3];
  return tasks.length && tasks.every(t=>t.status==='completed')?stages[4]:stages[0];
}

export function SpaceWorkspace(){
  const [spaces,setSpaces]=useState<Space[]>([]);
  const [active,setActive]=useState(()=>localStorage.getItem('cala.activeSpace')||'personal');
  const [error,setError]=useState('');
  async function load(){
    try {const list=await host<Space[]>('spaces');setSpaces(list);setError('');}
    catch(e){setError(String(e));}
  }
  useEffect(()=>{void load()},[]);
  function select(id:string){localStorage.setItem('cala.activeSpace',id);setActive(id);}
  const space=spaces.find(s=>s.id===active)||spaces[0];
  if(!space)return <main className="p-8">{error?<><p role="alert">无法连接 Cala Server · {error}</p><button onClick={load}>重试</button></>:'正在加载 Space…'}</main>;
  return <Board key={space.id} {...{space,spaces,select}} reload={load}/>;
}

function Board({space,spaces,select,reload}:{space:Space;spaces:Space[];select:(id:string)=>void;reload:()=>Promise<void>}){
  const appearance=useAppearance();
  const [scope,setScope]=useState('ALL'),[view,setView]=useState('KANBAN'),[expanded,setExpanded]=useState(()=>!window.matchMedia('(max-width:62rem)').matches);
  const [snapshot,setSnapshot]=useState<Snapshot>(),[error,setError]=useState('');
  const [editor,setEditor]=useState(''),[input,setInput]=useState(''),[busy,setBusy]=useState(false);
  const [accounts,setAccounts]=useState<Named[]>([]);
  const [topic,setTopic]=useState(''),[lane,setLane]=useState(stages[0]);
  const [defaults,setDefaults]=useState<Record<string,Agent>>(()=>JSON.parse(localStorage.getItem('cala.projectAgents.'+space.id)||'{}'));
  const dialog=useRef<HTMLDialogElement>(null),nav=useRef<HTMLButtonElement>(null),revision=useRef(0);
  async function refresh(){
    const version=++revision.current;
    const snap=await host<Snapshot>('snapshot',{id:space.id});
    if(version===revision.current)setSnapshot(snap);
  }
  useEffect(()=>{
    const poll=()=>refresh().catch(e=>setError(String(e)));
    void poll();const timer=setInterval(poll,3500);
    return ()=>{revision.current++;clearInterval(timer)};
  },[]);
  useEffect(()=>{if(editor){dialog.current?.showModal();dialog.current?.querySelector('input')?.focus();}},[editor]);
  function edit(mode:string,value=''){setInput(value);setError('');setEditor(mode);}
  async function settings(){
    try{setAccounts(await host<Named[]>('accounts'));edit('settings',space.name);}
    catch(e){setError(String(e));}
  }
  async function submit(e:React.FormEvent<HTMLFormElement>){
    e.preventDefault();if(busy)return;
    const data=new FormData(e.currentTarget),name=input.trim();
    setBusy(true);setError('');
    try{
      if(editor==='space'){
        const created=await host<Space>('createSpace',{name});await reload();select(created.id);
      }else if(editor==='settings'){
        let account=data.get('account');
        if(account==='new')account=(await host<Named>('createAccount',{name:data.get('accountName')})).id;
        await host('updateSpace',{id:space.id,name,default_provider:data.get('provider'),feishu_account:account});await reload();
        if(newAccount)void connect(String(account));
      }else if(editor==='topic'){
        const project_id=data.get('project');
        const result=await host<{id:string}>('topic',{project_id,title:name});
        setTopic(result.id);setScope(project_id===space.inspiration_id?'INSPIRATION':String(project_id));await refresh();
      }else if(editor==='task'){
        const provider=defaults[scope];
        await host('task',{topic_id:topic,title:name,prompt:name,provider:provider==='Claude Code'?'claude':provider?'codex':undefined});
        await refresh();
      }
      setEditor('');
    }catch(e){setError(String(e));}finally{setBusy(false);}
  }
  const [newAccount,setNewAccount]=useState(false);
  const projects=snapshot?.projects||[],topics=snapshot?.topics||[],tasks=snapshot?.tasks||[];
  const selected=topics.find(t=>t.id===topic);
  const projectId=scope==='INSPIRATION'?space.inspiration_id:scope;
  function showProject(id:string){setScope(id);setTopic('');setView('KANBAN');}
  async function addProject(p:NamedProject){
    const saved=await host<Named>('project',{space_id:space.id,name:p.name,workdir:p.workdir});await refresh();return saved.id;
  }
  const title=editor==='space'?'新建 Space':editor==='settings'?'Space 设置':editor==='task'?'添加 Task':'新建 Topic';
  const connect=(account=space.feishu_account)=> (window as unknown as {calaFeishu:{connect:(id:string)=>Promise<void>}}).calaFeishu.connect(account).catch(e=>setError(String(e)));
  useEffect(()=>{
    const open=()=>{void connect()};
    window.addEventListener('cala-connect-current',open);
    return ()=>window.removeEventListener('cala-connect-current',open);
  },[space.feishu_account]);
  return <div data-theme={appearance.darkMode?'dark':'light'} className={'workspace-app relative flex flex-col overflow-hidden '+appearance.textMain}>
    <div className="workspace-layout" data-expanded={expanded}>
      <ProjectNavigation spaceId={space.id} appearance={appearance} cards={topics.map(t=>({project:t.project_id===space.inspiration_id?'INSPIRATION':t.project_id}))}
        activeScope={scope} setActiveScope={showProject} activeView={view} setActiveView={setView} navigationOpen={expanded} iconRail={!expanded && !window.matchMedia('(max-width:62rem)').matches}
        collapseButton={nav} onCollapse={()=>setExpanded(!expanded)} onNavigate={()=>{if(window.matchMedia('(max-width:62rem)').matches)setExpanded(false)}} defaults={defaults} saveDefault={(id,agent)=>{
          const next={...defaults};if(agent)next[id]=agent;else delete next[id];setDefaults(next);localStorage.setItem('cala.projectAgents.'+space.id,JSON.stringify(next));
        }} projects={projects.filter(p=>p.id!==space.inspiration_id).map(p=>({...p,icon:'📁'}))} addProject={addProject} enabledCount={accounts.length}/>
      <div className="workspace-toolbar"><header className="liquid-pane workspace-header h-12 px-4 flex items-center gap-3">
        {!expanded&&<button className="space-mobile-menu" onClick={()=>setExpanded(true)}>项目</button>}
        <label className="flex items-center gap-2 text-sm">Space <select name="space" value={space.id} onChange={e=>e.target.value==='new'?edit('space'):select(e.target.value)}>
          {spaces.map(s=><option key={s.id} value={s.id}>{s.name}</option>)}<option value="new">＋ 新建 Space…</option></select></label>
        <button aria-label="Space 设置" title="Space 设置" onClick={()=>{setNewAccount(false);void settings()}}><Settings2 size={16}/></button>
        <button className="ml-auto inline-flex items-center gap-1 text-sm" onClick={()=>edit('topic')}><Plus size={16}/>Topic</button>
      </header></div>
      <div className="workspace-body flex overflow-auto p-3">
        {error&&!editor&&<p role="alert">{error}</p>}
        {view!=='KANBAN'?<section className="liquid-pane p-5"><h2>飞书</h2><button className="mt-3" onClick={()=>void connect()}>连接当前 Space 的飞书账号</button></section>:
         !snapshot?<p>正在加载…</p>:scope==='ALL'?<main className="w-full p-3"><h1 className="mb-4 font-semibold">{space.name} / Projects</h1>
           <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">{projects.map(p=>{
             const ids=new Set(topics.filter(t=>t.project_id===p.id).map(t=>t.id));const items=tasks.filter(t=>ids.has(t.topic_id));
             return <button key={p.id} className="liquid-pane rounded-xl p-4 text-left" onClick={()=>showProject(p.id===space.inspiration_id?'INSPIRATION':p.id)}>
              <strong>{p.name}</strong><div className="mt-2 text-xs opacity-70">{ids.size} Topic · {items.filter(t=>t.status==='completed').length}/{items.length} Task 已完成</div></button>})}</div></main>:
          <main className="board-viewport"><label className="stage-picker">阶段 <select value={lane} onChange={e=>setLane(e.target.value)}>{stages.map(s=><option key={s}>{s}</option>)}</select></label>
          <div className="stage-grid">{stages.map(s=><section key={s} data-current={s===lane} className="stage-column p-3"><h2 className="mb-3 text-sm font-semibold">{s}</h2>
          {topics.filter(t=>t.project_id===projectId && stage(tasks.filter(k=>k.topic_id===t.id))===s).map(t=>
            <button key={t.id} className="liquid-pane rounded-xl p-3 mb-2 block w-full text-left text-sm" onClick={()=>setTopic(t.id)}>{t.title}</button>)}</section>)}</div></main>}
        {selected&&view==='KANBAN'&&<aside className="liquid-pane rounded-xl p-4 min-w-52"><button className="float-right" aria-label="关闭 Topic" onClick={()=>setTopic('')}>×</button><h2>{selected.title}</h2>
          {tasks.filter(k=>k.topic_id===topic).map(k=><div className="my-3 text-sm" key={k.id}>{k.title}<small className="block">{k.session.provider} · {k.status}</small>
            {k.status==='queued'&&<button onClick={async()=>{try{await host('run',{id:k.id});await refresh()}catch(e){setError(String(e))}}}>运行</button>}</div>)}
          <button className="mt-3" onClick={()=>edit('task')}>＋ Task</button></aside>}
      </div>
    </div>
    {editor&&<dialog ref={dialog} className="project-editor project-setup" onClose={()=>setEditor('')} aria-labelledby="space-editor">
      <form onSubmit={submit}><h1 id="space-editor">{title}</h1>
        <label>{editor==='task'?'任务说明':editor==='topic'?'标题':'名称'}<input required autoFocus value={input} onChange={e=>setInput(e.target.value)}/></label>
        {editor==='settings'&&<><label>默认 Agent<select name="provider" defaultValue={space.default_provider}>{providers.map(p=><option key={p}>{p}</option>)}</select></label>
          <label>飞书账号<select name="account" defaultValue={space.feishu_account} onChange={e=>setNewAccount(e.target.value==='new')}>{accounts.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}<option value="new">＋ 新账号…</option></select></label>
          {newAccount&&<label>账号名称<input required name="accountName"/></label>}</>}
        {editor==='topic'&&<label>Project<select name="project" defaultValue={scope==='ALL'?space.inspiration_id:projectId}>{projects.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label>}
        {error&&<p role="alert">{error}</p>}<footer><button type="button" onClick={()=>setEditor('')}>取消</button><button disabled={busy||!input.trim()}>{editor==='settings'?'保存':'创建'}</button></footer>
      </form></dialog>}
  </div>;
}
