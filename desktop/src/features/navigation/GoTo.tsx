import React,{useEffect,useId,useMemo,useRef,useState} from 'react';
import {Search,Folder,Layers,ArrowUpRight,Plus,X,CornerDownLeft} from 'lucide-react';
import {scopedKey} from '../../api/mobileCache';
import {Modal} from '../../ui/Modal';
import {ChoicePicker} from '../../ui/ChoicePicker';

export type Destination={id:string;kind:'project'|'topic'|'task';title:string;projectId:string;context:string;topicId?:string;status?:string;archived?:boolean};
type Props={
  space:{id:string;name:string}; projects:{id:string;name:string}[]; items:Destination[];
  zh:boolean; close:()=>void; open:(item:Destination)=>void; create:(query:string,project:string)=>void;
  settings:()=>void; unavailable:boolean;
};

export function GoTo({space,projects,items,zh,close,open,create,settings,unavailable}:Props){
  const [query,setQuery]=useState(''),[project,setProject]=useState('ALL'),[index,setIndex]=useState(0);
  const compositionEnd=useRef(-Infinity);
  const recentKey=scopedKey('cala.goto.v1.'+(window.calaSpaces?'host.':'preview.')+space.id);
  const [recent,setRecent]=useState<string[]>(()=>{try{return JSON.parse(localStorage.getItem(recentKey)||'[]')}catch{return []}});
  const id=useId(),command=query.startsWith('>'),text=(command?query.slice(1):query).trim(),term=text.toLocaleLowerCase();
  const key=(item:Destination)=>item.kind+':'+item.id;
  const results=useMemo(()=>{
    if(command)return [];
    const filtered=items.filter(item=>(project==='ALL'||item.projectId===project));
    if(!term)return recent.flatMap(k=>filtered.filter(item=>key(item)===k)).slice(0,8);
    const rank=(s:string)=>s.toLocaleLowerCase()===term?0:s.toLocaleLowerCase().startsWith(term)?1:2;
    return filtered.filter(item=>item.title.toLocaleLowerCase().includes(term)).sort((a,b)=>rank(a.title)-rank(b.title)||a.title.localeCompare(b.title));
  },[command,items,project,term,recent]);
  const actions=[{label:zh?'新建 Topic':'New Topic',run:()=>openForm('')},{label:zh?'设置':'Settings',run:openSettings}].filter(a=>!term||a.label.toLocaleLowerCase().includes(term));
  const count=command?actions.length:results.length;
  const active=Math.min(index,Math.max(0,count-1));
  useEffect(()=>{if(count)document.getElementById(id+'-'+active)?.scrollIntoView({block:'nearest'})},[active,count,id]);
  function updateQuery(value:string){setQuery(value);setIndex(0)}
  function choose(item:Destination){
    const next=[key(item),...recent.filter(k=>k!==key(item))].slice(0,16);
    setRecent(next);localStorage.setItem(recentKey,JSON.stringify(next));
    updateQuery('');open(item);
  }
  function openForm(value:string){updateQuery('');create(value,project)}
  function openSettings(){updateQuery('');settings()}
  function activate(){
    if(!count)return;
    if(command)actions[active].run();else choose(results[active]);
  }
  function onKeyDown(e:React.KeyboardEvent<HTMLInputElement>){
    if(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229||(e.key==='Enter'&&Math.abs(e.timeStamp-compositionEnd.current)<50))return;
    if(e.key==='ArrowDown'||e.key==='ArrowUp'){
      e.preventDefault();
      setIndex((active+(e.key==='ArrowDown'?1:-1)+count)%Math.max(1,count));
    }else if(e.key==='Enter'){e.preventDefault();if(!e.repeat)activate()}
  }

  const names=zh?{all:'全部',project:'项目',topic:'Topic',task:'Task'}:{all:'All',project:'Projects',topic:'Topics',task:'Tasks'};
  const status=(s?:string)=>s==='archived'?(zh?'已归档':'Archived'):s==='queued'?(zh?'待运行':'Ready'):['completed','done'].includes(s||'')?(zh?'已完成':'Done'):['needs_you','needs_input','waiting_for_approval','failed','interrupted'].includes(s||'')?(zh?'需要你':'Needs You'):(zh?'工作中':'Working');
  const label=zh?'前往…':'Go to…';
  const input=<input onCompositionEnd={e=>{compositionEnd.current=e.timeStamp}} autoFocus role="combobox"
    aria-label={label} aria-expanded="true" aria-controls={id} aria-autocomplete="list"
    aria-activedescendant={count?id+'-'+active:undefined} value={query} placeholder={label}
    onChange={e=>updateQuery(e.target.value)} onKeyDown={onKeyDown}/>;
  const panel=<div className="goto-body">
    <div className="goto-scope"><span><Layers size={14}/>{space.name}</span><div className="goto-project-control"><ChoicePicker label={zh?'项目':'Project'} hideLabel value={project}
      onChange={value=>{setProject(value);setIndex(0)}}
      items={[{value:'ALL',label:zh?'全部项目':'All projects'},...projects.map(p=>({value:p.id,label:p.name}))]}/></div>
      <button className="duo-close" aria-label={zh?'关闭':'Close'} onClick={close}><X size={18}/></button></div>
    <div className="goto-results" id={id} role="listbox" aria-label={zh?'结果':'Results'}>
      <p role="presentation" className="goto-section">{command?(zh?'操作':'Actions'):term?(zh?'结果':'Results'):(zh?'最近访问':'Recent')}</p>
      {command?actions.map((a,i)=><button type="button" tabIndex={-1} role="option" aria-selected={active===i} id={id+'-'+i} key={a.label} className="goto-result" onMouseDown={e=>e.preventDefault()} onClick={a.run}><ArrowUpRight size={18}/><strong>{a.label}</strong><CornerDownLeft size={15}/></button>):results.map((item,i)=>{
        const Icon=item.kind==='project'?Folder:item.kind==='topic'?Layers:ArrowUpRight;
        const position=i;
        return <button type="button" tabIndex={-1} role="option" aria-selected={active===position} id={id+'-'+position} key={key(item)} className="goto-result" onMouseDown={e=>e.preventDefault()} onClick={()=>choose(item)}>
          <Icon size={18}/><span className="goto-copy"><strong title={item.title}>{item.title}</strong><small>{names[item.kind]} · {item.context}</small></span>{item.status&&<span className="goto-status" data-state={item.archived?'archived':status(item.status)===(zh?'已完成':'Done')?'done':status(item.status)===(zh?'需要你':'Needs You')?'attention':'working'}>{status(item.archived?'archived':item.status)}</span>}<CornerDownLeft className="goto-enter" size={15}/>
        </button>;
      })}
      {!(command?actions:results).length&&<p role="presentation" className="goto-empty">{term?(zh?'没有找到结果':'No results'):(zh?'暂无最近访问':'No recent visits')}</p>}
    </div>
    {unavailable&&<p className="goto-cache" role="status">{zh?'部分设备离线 · 搜索缓存内容':'Some devices unavailable · Cached results'}</p>}
    {!command&&<footer className="goto-footer"><button onClick={()=>openForm(query)}><Plus size={16}/>{zh?'新建 Topic':'New Topic'}{query.trim()&&<span className="duo-query">「{query.trim()}」</span>}</button></footer>}
  </div>;

  return <Modal className="goto-dialog duo-goto" aria-label={label} onClose={close}>
    <div className="goto-search"><Search size={19}/>{input}{query&&<button aria-label={zh?'清空':'Clear'} onClick={()=>updateQuery('')}><X size={16}/></button>}</div>
    {panel}
  </Modal>;

}
