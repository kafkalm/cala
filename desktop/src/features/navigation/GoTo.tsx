import React,{useEffect,useId,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {Search,Folder,Layers,ArrowUpRight,Plus,Settings2,X,CornerDownLeft,LoaderCircle} from 'lucide-react';
import {Popover} from '@base-ui/react/popover';
import {Modal} from '../../ui/Modal';
import {ChoicePicker} from '../../ui/ChoicePicker';

export type Destination={id:string;kind:'project'|'topic'|'task';title:string;projectId:string;context:string;topicId?:string;status?:string;archived?:boolean};
type Props={
  compact?:boolean; expanded?:boolean; initialProject?:string; onExpand?:()=>void;
  space:{id:string;name:string}; projects:{id:string;name:string}[]; items:Destination[];
  zh:boolean; close:()=>void; open:(item:Destination)=>void; create:(query:string,project:string)=>void;
  start?:(query:string,project:string)=>Promise<void>; settings:()=>void; unavailable:boolean;
};

export function GoTo({compact=false,expanded=compact,initialProject='ALL',onExpand,space,projects,items,zh,close,open,create,start,settings,unavailable}:Props){
  const [query,setQuery]=useState(''),[project,setProject]=useState(initialProject),[kind,setKind]=useState('all'),[index,setIndex]=useState(0);
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  const starting=useRef(false),compositionEnd=useRef(-Infinity);
  const inputRef=useRef<HTMLInputElement>(null),anchor=useRef<HTMLDivElement>(null),projectControl=useRef<HTMLDivElement>(null);
  const recentKey='cala.goto.v1.'+(window.calaSpaces?'host.':'preview.')+space.id;
  const [recent,setRecent]=useState<string[]>(()=>{try{return JSON.parse(localStorage.getItem(recentKey)||'[]')}catch{return []}});
  const id=useId(),command=query.startsWith('>'),text=(command?query.slice(1):query).trim(),term=text.toLocaleLowerCase();
  const key=(item:Destination)=>item.kind+':'+item.id;
  const results=useMemo(()=>{
    if(!expanded||command)return [];
    const filtered=items.filter(item=>(project==='ALL'||item.projectId===project)&&(kind==='all'||item.kind===kind));
    if(!term)return recent.flatMap(k=>filtered.filter(item=>key(item)===k)).slice(0,8);
    const rank=(s:string)=>s.toLocaleLowerCase()===term?0:s.toLocaleLowerCase().startsWith(term)?1:2;
    return filtered.filter(item=>item.title.toLocaleLowerCase().includes(term)).sort((a,b)=>rank(a.title)-rank(b.title)||a.title.localeCompare(b.title));
  },[expanded,command,items,project,kind,term,recent]);
  const actions=[{label:zh?'新建 Topic':'New Topic',run:()=>openForm('')},{label:zh?'设置':'Settings',run:openSettings}].filter(a=>!term||a.label.toLocaleLowerCase().includes(term));
  const quick=Boolean(!compact&&start&&!command&&term);
  const destination=projects.find(p=>p.id===project);
  const quickLabel=busy?(zh?'正在创建 Topic…':'Creating Topic…'):destination
    ?(zh?'在 '+destination.name+' 创建 Topic':'Create Topic in '+destination.name)
    :(zh?'选择项目以创建 Topic':'Choose a project to create a Topic');
  const count=command?actions.length:results.length+Number(quick);
  const active=Math.min(index,Math.max(0,count-1));
  useLayoutEffect(()=>{if(expanded&&!compact)inputRef.current?.focus({preventScroll:true})},[expanded,compact]);
  useEffect(()=>{setProject(initialProject);setIndex(0)},[initialProject]);
  useEffect(()=>{if(expanded&&active>0)document.getElementById(id+'-'+active)?.scrollIntoView({block:'nearest'})},[active,id,expanded]);

  function updateQuery(value:string){setQuery(value);setIndex(0);setError('')}
  function dismiss(){
    if(starting.current)return;
    if(!error)updateQuery('');
    close();
  }
  function choose(item:Destination){
    const next=[key(item),...recent.filter(k=>k!==key(item))].slice(0,16);
    setRecent(next);localStorage.setItem(recentKey,JSON.stringify(next));
    updateQuery('');open(item);
  }
  function openForm(value:string){updateQuery('');create(value,project)}
  function openSettings(){updateQuery('');settings()}
  async function startTopic(){
    if(starting.current||!start)return;
    if(!destination){projectControl.current?.querySelector('button')?.click();return}
    starting.current=true;setBusy(true);setError('');
    try{await start(text,destination.id);updateQuery('');close()}
    catch(e){setError(e instanceof Error?e.message:String(e))}
    finally{starting.current=false;setBusy(false)}
  }
  function activate(){
    if(!count||starting.current)return;
    if(command){actions[active].run();return}
    if(quick&&active===0){void startTopic();return}
    choose(results[active-Number(quick)]);
  }
  function onKeyDown(e:React.KeyboardEvent<HTMLInputElement>){
    if(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229||(e.key==='Enter'&&Math.abs(e.timeStamp-compositionEnd.current)<50))return;
    if(!expanded){if(e.key==='ArrowDown'||e.key==='Enter'){e.preventDefault();onExpand?.()}return}
    if(e.key==='Escape'&&!compact){e.preventDefault();e.stopPropagation();dismiss();return}
    if(e.key==='ArrowDown'||e.key==='ArrowUp'){
      e.preventDefault();
      if(!starting.current)setIndex((active+(e.key==='ArrowDown'?1:-1)+count)%Math.max(1,count));
    }else if(e.key==='Enter'){e.preventDefault();if(!e.repeat)activate()}
  }

  const names=zh?{all:'全部',project:'项目',topic:'Topic',task:'Task'}:{all:'All',project:'Projects',topic:'Topics',task:'Tasks'};
  const status=(s?:string)=>s==='archived'?(zh?'已归档':'Archived'):s==='queued'?(zh?'待运行':'Ready'):['completed','done'].includes(s||'')?(zh?'已完成':'Done'):['needs_you','needs_input','waiting_for_approval','failed','interrupted'].includes(s||'')?(zh?'需要你':'Needs You'):(zh?'工作中':'Working');
  const label=compact?(zh?'前往…':'Go to…'):(zh?'前往或开始任务…':'Go to or start work…');
  const input=<input ref={inputRef} onCompositionEnd={e=>{compositionEnd.current=e.timeStamp}} autoFocus={compact} role="combobox"
    aria-label={label} aria-expanded={expanded} aria-controls={expanded?id:undefined} aria-autocomplete="list"
    aria-activedescendant={expanded&&count?id+'-'+active:undefined} aria-describedby={expanded&&error?id+'-error':undefined}
    readOnly={busy} value={query} placeholder={label} onClick={onExpand} onFocus={onExpand}
    onChange={e=>{updateQuery(e.target.value);onExpand?.()}} onKeyDown={onKeyDown}/>;
  const panel=expanded&&<div className="goto-body">
    <div className="goto-scope"><span><Layers size={14}/>{space.name}</span><div ref={projectControl} className="goto-project-control"><ChoicePicker label={zh?'项目':'Project'} hideLabel value={project} disabled={busy}
      onChange={value=>{setProject(value);setIndex(0);setError('');if(!compact)inputRef.current?.focus({preventScroll:true})}}
      items={[{value:'ALL',label:zh?'全部项目':'All projects'},...projects.map(p=>({value:p.id,label:p.name}))]}/></div>
      {compact&&<button className="duo-close" aria-label={zh?'关闭':'Close'} onClick={close}><X size={18}/></button>}</div>
    {!compact&&!command&&!quick&&<div className="goto-filters" aria-label={zh?'类型':'Type'}>{Object.entries(names).map(([value,label])=><button key={value} aria-pressed={kind===value} onClick={()=>{setKind(value);setIndex(0);inputRef.current?.focus()}}>{label}</button>)}</div>}
    <div className="goto-results" id={id} role="listbox" aria-label={zh?'结果':'Results'} aria-busy={busy}>
      {quick&&<button type="button" tabIndex={-1} role="option" aria-disabled={busy||undefined} aria-selected={active===0} id={id+'-0'} className="goto-result goto-start" onMouseDown={e=>e.preventDefault()} onClick={()=>void startTopic()}>
        {busy?<LoaderCircle className="status-spin" size={17}/>:<Plus size={17}/>}<strong>{quickLabel}</strong><CornerDownLeft size={15} className="goto-enter"/></button>}
      <p role="presentation" className="goto-section">{command?(zh?'操作':'Actions'):term?(zh?'结果':'Results'):(zh?'最近访问':'Recent')}</p>
      {command?actions.map((a,i)=><button type="button" tabIndex={-1} role="option" aria-selected={active===i} id={id+'-'+i} key={a.label} className="goto-result" onMouseDown={e=>e.preventDefault()} onClick={a.run}><ArrowUpRight size={18}/><strong>{a.label}</strong><CornerDownLeft size={15}/></button>):results.map((item,i)=>{
        const Icon=item.kind==='project'?Folder:item.kind==='topic'?Layers:ArrowUpRight;
        const position=i+Number(quick);
        return <button type="button" tabIndex={-1} role="option" aria-selected={active===position} id={id+'-'+position} key={key(item)} className="goto-result" onMouseDown={e=>e.preventDefault()} onClick={()=>{if(!starting.current)choose(item)}}>
          <Icon size={18}/><span className="goto-copy"><strong title={item.title}>{item.title}</strong><small>{names[item.kind]} · {item.context}</small></span>{item.status&&<span className="goto-status" data-state={item.archived?'archived':status(item.status)===(zh?'已完成':'Done')?'done':status(item.status)===(zh?'需要你':'Needs You')?'attention':'working'}>{status(item.archived?'archived':item.status)}</span>}<CornerDownLeft className="goto-enter" size={15}/>
        </button>;
      })}
      {!(command?actions:results).length&&<p role="presentation" className="goto-empty">{term?(zh?'没有找到结果':'No results'):(zh?'暂无最近访问':'No recent visits')}</p>}
    </div>
    {error&&<p id={id+'-error'} className="goto-error" role="alert">{error}</p>}
    {unavailable&&<p className="goto-cache" role="status">{zh?'部分设备离线 · 搜索缓存内容':'Some devices unavailable · Cached results'}</p>}
    {!command&&<footer className="goto-footer"><button disabled={busy} onClick={()=>openForm(query)}><Plus size={16}/>{compact||!quick?(zh?'新建 Topic':'New Topic'):(zh?'创建选项…':'Creation options…')}{compact&&query.trim()&&<span className="duo-query">「{query.trim()}」</span>}</button>{!compact&&<button disabled={busy} onClick={openSettings}><Settings2 size={16}/>{zh?'设置':'Settings'}</button>}</footer>}
  </div>;

  if(compact)return <Modal className="goto-dialog duo-goto" aria-label={label} onClose={close}>
    <div className="goto-search"><Search size={19}/>{input}{query&&<button aria-label={zh?'清空':'Clear'} onClick={()=>updateQuery('')}><X size={16}/></button>}</div>
    {panel}
  </Modal>;

  return <Popover.Root open={expanded} onOpenChange={(value,details)=>{
    if(value)return;
    const target=details.event.target;
    if(starting.current||(target instanceof Node&&anchor.current?.contains(target))){details.cancel();return}
    dismiss();
  }}>
    <div ref={anchor} className="command-trigger goto-command">
      <Search size={15}/>{input}<kbd aria-hidden="true">⌘K</kbd>
    </div>
    {expanded&&<Popover.Portal container={anchor.current?.closest<HTMLElement>('.workspace-app')}>
      <Popover.Positioner anchor={anchor} side="bottom" align="start" sideOffset={7} className="goto-positioner">
        <Popover.Popup className="goto-desktop-panel" aria-label={zh?'工作区命令':'Workspace commands'} initialFocus={false} finalFocus={false}>{panel}</Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>}
  </Popover.Root>;
}
