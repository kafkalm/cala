import React,{useCallback,useRef,useState} from 'react';
import {CircleDashed, Diamond, CheckCircle2} from 'lucide-react';
import {boardStage, type Topic} from './topic';
import type {Appearance} from '../../useAppearance';
import {ChoicePicker} from '../../ui/ChoicePicker';

interface Props {
  appearance:Appearance;
  compact?:boolean;
  inert?:boolean;
  header?:React.ReactNode;
  receipts?:Map<string,React.ReactNode>;
  located?:string;
  selected?:string;
  renderCard:(card:Topic)=>React.ReactNode;
  topics:{mobileLane:string;setMobileLane:(lane:string)=>void;filteredCards:Topic[]};
}
// Keep a real scroll target for Go To. Once mounted, each card retains its
// disclosure state, keyboard focus and any open menu while it scrolls away.
function TopicRow({card,renderCard,eager,located}:{
  card:Topic;renderCard:Props['renderCard'];eager:boolean;located:boolean;
}){
  const [seen,setSeen]=useState(eager);
  const observe=useCallback((node:HTMLDivElement|null)=>{
    if(!node)return;
    const observer=new IntersectionObserver(([entry])=>{
      if(entry.isIntersecting)setSeen(true);
    },{root:node.parentElement,rootMargin:'900px 0px'});
    observer.observe(node);
    return ()=>observer.disconnect();
  },[]);
  return <div id={'topic-'+card.id} data-reading-id={card.id} tabIndex={-1}
    ref={seen?undefined:observe} className={located?'goto-located':undefined}>
    {(seen||eager)&&renderCard(card)}
  </div>;
}

export function TopicBoard({appearance,topics,renderCard,receipts,located,selected,header,compact,inert}:Props){
  const {t}=appearance;
  const grid=useRef<HTMLDivElement>(null);
  function selectStage(id:string){
    topics.setMobileLane(id);
    const column=grid.current?.querySelector<HTMLElement>('[data-stage="'+id+'"]');
    if(column&&grid.current&&grid.current.scrollWidth>grid.current.clientWidth){
      grid.current.scrollTo({left:column.offsetLeft-grid.current.offsetLeft,behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'instant':'smooth'});
    }
  }
  const columns=[{id:'HITL',label:t('boardNeedsYou'),Icon:Diamond},{id:'EXECUTING',label:t('boardWorking'),Icon:CircleDashed},{id:'SHIPPED',label:t('boardDone'),Icon:CheckCircle2}]
    .map(column=>({...column,cards:[] as Topic[],count:0}));
  const byStage=new Map(columns.map(column=>[column.id,column]));
  for(const card of topics.filteredCards){
    const column=byStage.get(boardStage(card.column))!;
    column.cards.push(card);
    if(!receipts?.has(card.id))column.count++;
  }
  return <main inert={inert} className="board-viewport scrollbar-thin">{header}
    <div className="stage-picker"><ChoicePicker hideLabel label={t('boardStage')} value={boardStage(topics.mobileLane)} onChange={topics.setMobileLane} items={columns.map(col=>({value:col.id,label:col.label}))}/></div>
    {compact&&<div className="mobile-stages" role="group" aria-label={t('boardStage')}>{columns.map(({id,label,count})=><button key={id}
      data-stage={id} aria-pressed={boardStage(topics.mobileLane)===id} onClick={()=>selectStage(id)}>
      {label}<span>{count}</span>
    </button>)}</div>}
    <div ref={grid} className="stage-grid" tabIndex={compact?0:undefined} role={compact?'region':undefined} aria-label={compact?t('boardStage'):undefined}>{columns.map(({id,label,Icon,cards,count})=>{
      return <section key={id} data-stage={id} data-current={boardStage(topics.mobileLane)===id} className="stage-column min-w-0 flex flex-col overflow-hidden">
        <header className="stage-heading"><Icon size={19}/><h2>{label}</h2><span className="stage-count">{count}</span></header>
        <div className="stage-cards flex-1 overflow-y-auto space-y-3 scrollbar-thin">
          {compact&&!cards.length&&<p className="mobile-empty-stage">{appearance.locale==='zh-CN'?'暂无任务':'No tasks here'}</p>}
          {cards.map((card,index)=>receipts?.get(card.id)??<TopicRow key={card.id} card={card} renderCard={renderCard}
            located={located===card.id} eager={Boolean(compact)||index<12||index===cards.length-1||card.id===selected||card.id===located}/>)}
        </div>
      </section>;
    })}</div>
  </main>;
}
