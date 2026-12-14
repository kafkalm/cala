import {uiText} from '../../i18n';
import React,{useCallback,useLayoutEffect,useRef,useState} from 'react';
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
  const stage=boardStage(topics.mobileLane);
  const clicked=useRef(false);
  useLayoutEffect(()=>{
    const track=grid.current;
    if(!compact||!track)return;
    const align=(animate=false)=>{
      const column=track.querySelector<HTMLElement>('[data-current=true]');
      if(!column||track.scrollWidth<=track.clientWidth)return;
      track.scrollTo({left:column.offsetLeft,behavior:animate&&!matchMedia('(prefers-reduced-motion:reduce)').matches?'smooth':'instant'});
    };
    align(clicked.current);
    clicked.current=false;
    // A resize can interrupt a smooth swipe before its final scroll event.
    let timer:number,width=track.clientWidth;
    const resize=new ResizeObserver(()=>{
      if(width===track.clientWidth)return;
      window.clearTimeout(timer);
      width=track.clientWidth;
      align();
    });
    resize.observe(track);
    // A previous scrollend can arrive after a second tap. Only commit a settled swipe.
    const followSwipe=()=>{
      window.clearTimeout(timer);
      timer=window.setTimeout(()=>{
        if(!width||width!==track.clientWidth)return;
        const columns=Array.from(track.querySelectorAll<HTMLElement>('.stage-column'));
        const visible=columns.filter(column=>column.offsetLeft>=track.scrollLeft-2&&column.offsetLeft+column.offsetWidth<=track.scrollLeft+width+2);
        if(!visible.length||visible.some(column=>column.dataset.stage===stage))return;
        const next=track.scrollLeft<2?visible[0]:visible.at(-1)!;
        topics.setMobileLane(next.dataset.stage!);
      },80);
    }
    track.addEventListener('scroll',followSwipe);
    return ()=>{
      resize.disconnect();
      track.removeEventListener('scroll',followSwipe);
      window.clearTimeout(timer);
    };
  },[compact,stage]);
  function selectStage(id:string){
    clicked.current=id!==stage;
    topics.setMobileLane(id);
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
    <div className="stage-picker"><ChoicePicker hideLabel label={t('boardStage')} value={stage} onChange={topics.setMobileLane} items={columns.map(col=>({value:col.id,label:col.label}))}/></div>
    {compact&&<div className="mobile-stages" role="group" aria-label={t('boardStage')}>{columns.map(({id,label,count})=><button key={id}
      aria-label={label+" "+count} data-stage={id} aria-pressed={stage===id} onClick={()=>selectStage(id)}>
      {label}<span>{count}</span>
    </button>)}</div>}
    <div ref={grid} className="stage-grid" tabIndex={compact?0:undefined} role={compact?'region':undefined} aria-label={compact?t('boardStage'):undefined}>{columns.map(({id,label,Icon,cards,count})=>{
      return <section key={id} data-stage={id} data-current={stage===id} className="stage-column min-w-0 flex flex-col overflow-hidden">
        <header className="stage-heading"><Icon size={19}/><h2>{label}</h2><span className="stage-count">{count}</span></header>
        <div className="stage-cards flex-1 overflow-y-auto space-y-3 scrollbar-thin">
          {compact&&!cards.length&&<p className="mobile-empty-stage">{uiText('noTasksHere')}</p>}
          {cards.map((card,index)=>receipts?.get(card.id)??<TopicRow key={card.id} card={card} renderCard={renderCard}
            located={located===card.id} eager={Boolean(compact)||index<12||index===cards.length-1||card.id===selected||card.id===located}/>)}
        </div>
      </section>;
    })}</div>
  </main>;
}
