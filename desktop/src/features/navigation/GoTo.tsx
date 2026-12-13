import React,{useEffect,useId,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {Search,Folder,Diamond,Layers,ArrowUpRight,Plus,Settings2,X,CornerDownLeft,LoaderCircle} from 'lucide-react';
import {Popover} from '@base-ui/react/popover';
import {scopedKey} from '../../api/mobileCache';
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
  const [query,setQuery]=useState(''),[project,setProject]=useState(initialProject),[kind,setKind]=useState('all'),[activeKey,setActiveKey]=useState('');
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  const starting=useRef(false),compositionEnd=useRef(-Infinity);
  const inputRef=useRef<HTMLInputElement>(null),anchor=useRef<HTMLLabelElement>(null),projectControl=useRef<HTMLDivElement>(null);
  const recentKey=scopedKey('cala.goto.v1.'+'host.'+space.id);
  const [recent,setRecent]=useState<string[]>(()=>{try{return JSON.parse(localStorage.getItem(recentKey)||'[]')}catch{return []}});
  const id=useId(),command=query.startsWith('>'),text=(command?query.slice(1):query).trim(),term=text.toLocaleLowerCase();
  const key=(item:Destination)=>item.kind+':'+item.id;
  const results=useMemo(()=>{
    if(!expanded||command)return [];
    const filtered=items.filter(item=>(kind==='all'||item.kind===kind)&&
      (project==='ALL'||item.projectId===project||Boolean(!compact&&term&&item.title.toLocaleLowerCase()===term)));
    if(!term)return recent.flatMap(k=>filtered.filter(item=>key(item)===k)).slice(0,8);
    const rank=(s:string)=>s.toLocaleLowerCase()===term?0:s.toLocaleLowerCase().startsWith(term)?1:2;
    return filtered.filter(item=>item.title.toLocaleLowerCase().includes(term)).sort((a,b)=>
      rank(a.title)-rank(b.title)||Number(b.projectId===project)-Number(a.projectId===project)||a.title.localeCompare(b.title));
  },[expanded,command,items,project,kind,term,recent,compact]);
  const actions=[{label:zh?'新建 Topic':'New Topic',run:()=>openForm('')},{label:zh?'设置':'Settings',run:openSettings}].filter(a=>!term||a.label.toLocaleLowerCase().includes(term));
  const quick=Boolean(!compact&&start&&!command&&term);
  const quickIndex=results[0]?.title.toLocaleLowerCase()===term?results.length:0;
  const destination=projects.find(p=>p.id===project);
  const quickLabel=busy?(zh?'正在创建 Topic…':'Creating Topic…'):destination
    ?(zh?'创建 Topic':'Create Topic'):(zh?'选择项目以创建 Topic':'Choose a project to create a Topic');
  const quickDetail=destination&&!busy?(quickIndex>0?'“'+text+'”':(zh?'于 ':'in ')+destination.name):'';
  const count=command?actions.length:results.length+Number(quick);
  const optionKeys=command?actions.map(action=>action.label):results.map(key);
  if(quick)optionKeys.splice(quickIndex,0,'quick');
  const active=Math.max(0,optionKeys.indexOf(activeKey));
  useLayoutEffect(()=>{if(expanded&&!compact)inputRef.current?.focus({preventScroll:true})},[expanded,compact]);
  useEffect(()=>{setProject(initialProject);setActiveKey('')},[initialProject]);
  useLayoutEffect(()=>{
    if(!expanded)return;
    if(active===0)document.getElementById(id)?.scrollTo({top:0});
    else document.getElementById(id+'-'+active)?.scrollIntoView({block:'nearest'});
  },[active,id,expanded,term]);

  function updateQuery(value:string){setQuery(value);setActiveKey('');setError('')}
  function dismiss(){
    if(starting.current)return;
    if(!error){updateQuery('');setProject(initialProject);setKind('all')}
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
    if(quick&&active===quickIndex){void startTopic();return}
    choose(results[active-Number(quick&&active>quickIndex)]);
  }
  function onKeyDown(e:React.KeyboardEvent<HTMLInputElement>){
    if(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229||(e.key==='Enter'&&Math.abs(e.timeStamp-compositionEnd.current)<50))return;
    if(!expanded){if(e.key==='ArrowDown'||e.key==='Enter'){e.preventDefault();onExpand?.()}return}
    if(e.key==='Escape'&&!compact){e.preventDefault();e.stopPropagation();dismiss();return}
    if(e.key==='ArrowDown'||e.key==='ArrowUp'){
      e.preventDefault();
      if(!starting.current)setActiveKey(optionKeys[(active+(e.key==='ArrowDown'?1:-1)+count)%Math.max(1,count)]||'');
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
  const quickOption=quick&&<button type="button" tabIndex={-1} role="option" aria-disabled={busy||undefined} aria-selected={active===quickIndex} id={id+'-'+quickIndex} className="goto-result goto-start" onMouseDown={e=>e.preventDefault()} onClick={()=>void startTopic()}>
    {busy?<LoaderCircle className="status-spin" size={17}/>:<Plus size={17}/>}<span className="goto-action-copy"><strong>{quickLabel}</strong>{quickDetail&&<small title={quickDetail}>{quickDetail}</small>}</span><CornerDownLeft size={15} className="goto-enter"/>
  </button>;
  const panel=expanded&&<div className="goto-body">
    <div className="goto-scope"><span><Layers size={14}/><span>{space.name}</span></span>{!compact&&<i aria-hidden="true">/</i>}<div ref={projectControl} className="goto-project-control"><ChoicePicker triggerStyle={compact?'capsule':undefined} label={zh?'项目':'Project'} hideLabel value={project} disabled={busy} finalFocus={compact?undefined:inputRef}
      onChange={value=>{setProject(value);setActiveKey('');setError('')}}
      items={[{value:'ALL',label:zh?'全部项目':'All projects'},...projects.map(p=>({value:p.id,label:p.name}))]}/></div>
      {compact&&<button className="duo-close" aria-label={zh?'关闭':'Close'} onClick={close}><X size={18}/></button>}</div>
    {!compact&&!command&&!quick&&<div className="goto-filters" aria-label={zh?'类型':'Type'}>{Object.entries(names).map(([value,label])=><button key={value} aria-pressed={kind===value} onClick={()=>{setKind(value);setActiveKey('');inputRef.current?.focus()}}>{label}</button>)}</div>}
    <div className="goto-results" id={id} role="listbox" aria-label={zh?'结果':'Results'} aria-busy={busy}>
      {quickIndex===0&&quickOption}
      {(compact||!term)&&(!quick||results.length>0)&&<p role="presentation" className="goto-section">{command?(zh?'操作':'Actions'):term?(zh?'结果':'Results'):(zh?'最近访问':'Recent')}</p>}
      {command?actions.map((a,i)=><button type="button" tabIndex={-1} role="option" aria-selected={active===i} id={id+'-'+i} key={a.label} className="goto-result" onMouseDown={e=>e.preventDefault()} onClick={a.run}><ArrowUpRight size={18}/><strong>{a.label}</strong><CornerDownLeft className="goto-enter" size={15}/></button>):results.map((item,i)=>{
        const Icon=item.kind==='project'?Folder:item.kind==='topic'?(compact?Layers:Diamond):ArrowUpRight;
        const position=i+Number(quick&&i>=quickIndex);
        return <button type="button" tabIndex={-1} role="option" aria-selected={active===position} id={id+'-'+position} key={key(item)} className="goto-result" title={[item.title,item.context,item.status&&status(item.status)].filter(Boolean).join(' · ')} onMouseDown={e=>e.preventDefault()} onClick={()=>{if(!starting.current)choose(item)}}>
          <Icon size={18}/><span className="goto-copy"><strong title={item.title}>{item.title}</strong>{(compact||item.kind!=='project'&&item.projectId!==project)&&<small>{compact&&names[item.kind]+' · '}{item.context}</small>}</span>{!compact&&<small className="goto-type">{item.kind==='project'?(zh?'项目':'Project'):item.kind==='task'?'Task':'Topic'}</small>}{compact&&item.status&&<span className="goto-status" data-state={item.archived?'archived':status(item.status)===(zh?'已完成':'Done')?'done':status(item.status)===(zh?'需要你':'Needs You')?'attention':'working'}>{status(item.archived?'archived':item.status)}</span>}<CornerDownLeft className="goto-enter" size={15}/>
        </button>;
      })}
      {quickIndex>0&&quickOption}
      {!quick&&!(command?actions:results).length&&<p role="presentation" className="goto-empty">{term?(zh?'没有找到结果':'No results'):(zh?'暂无最近访问':'No recent visits')}</p>}
    </div>
    {error&&<p id={id+'-error'} className="goto-error" role="alert">{error}</p>}
    {unavailable&&<p className="goto-cache" role="status">{zh?'部分设备离线 · 搜索缓存内容':'Some devices unavailable · Cached results'}</p>}
    {!command&&<footer className="goto-footer"><button disabled={busy} onMouseDown={e=>e.preventDefault()} onClick={()=>openForm(query)}>{compact&&<Plus size={16}/>} {compact?(zh?'新建 Topic':'New Topic'):(zh?'创建选项…':'Create options…')}{compact&&query.trim()&&<span className="duo-query">「{query.trim()}」</span>}</button>{!compact&&<button disabled={busy} onClick={openSettings} aria-label={zh?'设置':'Settings'} title={zh?'设置':'Settings'}><Settings2 size={16}/></button>}</footer>}
  </div>;

  if(compact)return <Modal className="goto-dialog duo-goto" aria-label={label} onClose={close}>
    <div className="goto-search"><Search size={19}/>{input}{query&&<button aria-label={zh?'清空':'Clear'} onMouseDown={e=>e.preventDefault()} onClick={()=>updateQuery('')}><X size={16}/></button>}</div>
    {panel}
  </Modal>;

  return <Popover.Root open={expanded} onOpenChange={(value,details)=>{
    if(value)return;
    const target=details.event instanceof FocusEvent?details.event.relatedTarget:details.event.target;
    if(starting.current||(target instanceof Node&&anchor.current?.contains(target))){details.cancel();return}
    dismiss();
  }}>
    <label ref={anchor} className="command-trigger goto-command">
      <Search size={15} aria-hidden="true"/>{input}<kbd aria-hidden="true">⌘K</kbd>
    </label>
    {expanded&&<Popover.Portal container={anchor.current?.closest<HTMLElement>('.workspace-app')}>
      <Popover.Positioner anchor={anchor} side="bottom" align="start" sideOffset={4} className="goto-positioner">
        <Popover.Popup className="goto-desktop-panel" aria-label={zh?'工作区命令':'Workspace commands'} initialFocus={false} finalFocus={false}>{panel}</Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>}
  </Popover.Root>;
}
