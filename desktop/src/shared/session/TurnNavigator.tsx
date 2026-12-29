import React,{useLayoutEffect,useMemo,useRef,useState} from 'react';
import {ArrowDown,LoaderCircle,RotateCw} from 'lucide-react';
import {TooltipButton} from '../../ui/TooltipButton';
import {Tooltip} from '@base-ui/react/tooltip';
import {uiText} from '../../i18n';
import {answerPreview} from './messageBlocks';
import {conversationTurns,type ChatEntry} from './transcript';

type Props={
  entries:ChatEntry[];
  scroller:React.RefObject<HTMLDivElement|null>;
  jump:(id:string)=>void;
};

export const TurnNavigator = React.memo(function TurnNavigator({entries,scroller,jump}:Props){
  const turns=useMemo(()=>conversationTurns(entries),[entries]);
  const rail=useRef<HTMLElement>(null);
  const [current,setCurrent]=useState('');
  const [preview,setPreview]=useState<HTMLButtonElement|null>(null);
  const selectedTop=useRef<number|null>(null);
  const active=turns.findIndex(turn=>turn.id===current);
  const index=preview?turns.findIndex(turn=>turn.id===preview.value):-1;
  const lastId=turns.at(-1)?.id;
  const turn=turns[index];

  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!node||!lastId||turns.length<2)return;
    selectedTop.current=null;
    // A live collection also picks up older batches revealed by the transcript.
    const messages=node.getElementsByClassName('chat-user');
    const track=()=>{
      if(!node.clientHeight)return;
      // Several short turns can share the last possible scroll position.
      if(selectedTop.current===node.scrollTop)return;
      selectedTop.current=null;
      if(node.scrollHeight-node.clientHeight-node.scrollTop<=2){
        setCurrent(lastId);
        return;
      }
      const top=node.getBoundingClientRect().top+28;
      let start=0,end=messages.length;
      while(start<end){
        const mid=(start+end)>>>1;
        if(messages[mid].getBoundingClientRect().top<=top)start=mid+1;
        else end=mid;
      }
      const id=messages[Math.max(0,start-1)]?.parentElement?.dataset.readingId;
      if(id)setCurrent(id);
    };
    const observer=new ResizeObserver(track);
    observer.observe(node);
    observer.observe(node.querySelector('.session-transcript')!);
    node.addEventListener('scroll',track);
    return ()=>{observer.disconnect();node.removeEventListener('scroll',track)};
  },[scroller,lastId,turns.length]);

  useLayoutEffect(()=>{
    const nav=rail.current;
    if(!nav||active<0||nav.matches(':hover'))return;
    const mark=nav.children[active] as HTMLElement;
    nav.scrollTop=mark.offsetTop-(nav.clientHeight-mark.clientHeight)/2;
  },[active,turns.length]);

  if(turns.length<2)return null;
  return <nav className="turn-navigator" ref={rail} aria-label={uiText('turns')}
    onPointerLeave={()=>setPreview(null)} onBlur={()=>setPreview(null)}
    onPointerCancel={()=>setPreview(null)}
    onScroll={()=>{if(preview&&!preview.matches(':focus-visible'))setPreview(null)}}
    onKeyDown={e=>{
      if(e.key==='Escape'&&preview){e.preventDefault();setPreview(null);return}
      const i=turns.findIndex(turn=>turn.id===(e.target as HTMLButtonElement).value);
      const next=e.key==='ArrowUp'?i-1:e.key==='ArrowDown'?i+1:e.key==='Home'?0:e.key==='End'?turns.length-1:null;
      if(next===null)return;
      e.preventDefault();
      const mark=e.currentTarget.children[next] as HTMLButtonElement|undefined;
      if(mark){
        mark.focus({preventScroll:true});
        mark.scrollIntoView({block:'nearest'});
      }
    }}>
    {turns.map(({id,question},i)=><button type="button" key={id} value={id}
      aria-label={`${i+1}. ${question.slice(0,160)}`} aria-current={i===active?'location':undefined}
      tabIndex={id===(turns[active]?.id??lastId)?0:-1} data-preview={i===index||undefined}
      onPointerEnter={e=>setPreview(e.currentTarget)} onPointerDown={e=>setPreview(e.currentTarget)}
      onFocus={e=>{if(e.currentTarget.matches(':focus-visible'))setPreview(e.currentTarget)}}
      onClick={()=>{
        setPreview(null);
        jump(id);
        selectedTop.current=scroller.current!.scrollTop;
        setCurrent(id);
      }}/>)}
    {turn&&preview&&<Tooltip.Root open disableHoverablePopup onOpenChange={open=>{if(!open)setPreview(null)}}>
      <Tooltip.Portal container={document.querySelector('.workspace-app')}>
        <Tooltip.Positioner className="base-positioner turn-positioner" anchor={preview} side="left" sideOffset={5} collisionPadding={8}>
          <Tooltip.Popup className="base-popup turn-preview">
            <div>{turn.question}</div>
            {turn.answer&&<div>{answerPreview(turn.answer)}</div>}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>}
  </nav>;
});


export function LatestButton({entries,scroller,working,hasLater,jump}:Pick<Props,'entries'|'scroller'>&{
  working:boolean;hasLater:boolean;jump:()=>Promise<void>;
}){
  const [away,setAway]=useState(false);
  const [state,setState]=useState<'idle'|'loading'|'retry'>('idle');
  const lastSeen=useRef<string|undefined>(undefined);
  useLayoutEffect(()=>{
    const node=scroller.current;
    if(!node)return;
    const update=()=>{
      if(node.clientHeight)setAway(node.scrollHeight-node.scrollTop-node.clientHeight>48);
    };
    const observer=new ResizeObserver(update);
    observer.observe(node);
    observer.observe(node.firstElementChild!);
    node.addEventListener('scroll',update);
    return ()=>{observer.disconnect();node.removeEventListener('scroll',update)};
  },[scroller]);
  // Count messages, not tool events, streamed chunks or older pages.
  const messages=useMemo(()=>entries.filter(row=>row.kind==='assistant'||row.kind==='user'),[entries]);
  useLayoutEffect(()=>{
    if(!away||hasLater)lastSeen.current=messages.at(-1)?.id;
  },[away,hasLater,messages]);
  const index=away&&!hasLater?messages.findLastIndex(row=>row.id===lastSeen.current):-1;
  const count=index<0?0:messages.length-index-1;
  const shown=away||hasLater;
  const label=state==='retry'?uiText('retry'):state==='loading'?uiText('loading'):
    uiText('botLatest')+(count?' · '+uiText('botUnread',{count}):'');
  return <TooltipButton className="session-latest" side="top" delay={250} label={label}
    data-shown={shown} inert={!shown} aria-busy={state==='loading'}
    onMouseDown={event=>event.preventDefault()}
    onClick={async()=>{
      if(state==='loading')return;
      if(hasLater)setState('loading');
      try{await jump();setState('idle')}catch{setState('retry')}
    }}>
    {working&&<span className="latest-pulse"/>}
    {state==='loading'?<LoaderCircle size={16} className="spin"/>:
      state==='retry'?<RotateCw size={16}/>:<ArrowDown size={17}/>}
    {count>0&&<span>{count}</span>}
  </TooltipButton>;
}
