import island from '@assets/shared/brand/cala-island-semicircle.svg';
import {useEffect,useId,useRef,useState} from 'react';
import {uiText} from '../../../i18n';
import notebook from '@assets/ios/onboarding/notebook.webp';
import phone from '@assets/ios/onboarding/phone.webp';
import back from '@assets/ios/onboarding/back.webp';
import middle from '@assets/ios/onboarding/middle.webp';
import front from '@assets/ios/onboarding/front.webp';
import {PaperPuffin} from './PaperPuffin';

const chapters=[
  {heading:'mobileWorkbench',detail:'mobileWorkbenchDetail',line:'M-10 338 C100 374 164 249 288 300 C328 316 361 341 412 338'},
  {heading:'mobileBoard',detail:'mobileBoardDetail',line:'M-10 338 C74 340 130 252 237 291 C300 314 360 344 412 338'},
  {heading:'mobileRadar',detail:'mobileRadarDetail',line:'M-10 338 C73 338 105 282 195 282 S321 338 412 338'},
  {heading:'mobileBot',detail:'mobileBotDetail',line:'M-10 338 C85 338 108 285 191 285 S319 338 412 338'},
] as const;

function Devices({link}:{link:boolean}){
  const id=useId();
  const laptop=<image href={notebook} x="75" y="223" width="198" height="166"/>;
  const mark=<image className="intro-island" href={island+'#transparent'}
    width="56" height="56" transform="matrix(.8294 -.2537 .1783 .96455 119.84 270.15)"/>;
  return <>
    <ellipse cx="175" cy="375" rx="125" ry="22" transform="rotate(-6 175 375)"/>
    <ellipse cx="297" cy="376" rx="35" ry="8"/>
    {link?<>{laptop}{mark}</>:<>
      {/* Overlap the two halves by one pixel along the hinge. */}
      <defs>
        <clipPath id={id+'base'}><path d="M75 361.5L219 318H273V390H75Z"/></clipPath>
        <clipPath id={id+'lid'}><path d="M75 223H219V319L75 362.5Z"/></clipPath>
        <linearGradient id={id+'metal'} x1="0" y1="1" x2=".8" y2="0">
          <stop stopColor="#c8c7c5"/><stop offset=".48" stopColor="#f5f4f2"/>
          <stop offset="1" stopColor="#d9d8d5"/>
        </linearGradient>
        <mask id={id+'stamp'} maskUnits="userSpaceOnUse" x="46" y="-63" width="39" height="39">
          <image href={island+'#transparent'} x="47" y="25" width="37" height="37" transform="scale(1 -1)"/>
        </mask>
      </defs>
      <g clipPath={'url(#'+id+'base)'}>{laptop}</g>
      {/* In hinge coordinates the keyboard and screen meet along the x-axis. */}
      <g transform="translate(93 356) rotate(-16.8)">
        <g className="intro-lid">
          <g className="intro-cover" transform="skewX(-6)">
            <rect x="-.5" y="-97" width="132" height="98" rx="5" fill="#a4a3a0" stroke="#979693"/>
            <rect x="-.5" y="-92" width="132" height="98" rx="5" fill={'url(#'+id+'metal)'} stroke="#c2c1bf"/>
            <rect x="46" y="-63" width="39" height="39" fill="#918f8d" mask={'url(#'+id+'stamp)'}/>
          </g>
          <g className="intro-screen" transform="rotate(16.8) translate(-93 -356)" clipPath={'url(#'+id+'lid)'}>{laptop}{mark}</g>
        </g>
        <path className="intro-rim" d="M3 0H128" stroke="#aaa9a7" strokeWidth="2" strokeLinecap="round"/>
      </g>
    </>}
    <image className="intro-phone" href={phone} x="267" y="267" width="60" height="96"/>
    {link?<path className="intro-signal" pathLength="100" d="M164 293 Q226 280 287 300"/>:
      <g className="intro-handset">
        <path className="intro-ink" pathLength="1" d="M282.4 314L299.6 317.3"/>
        <path className="intro-ink" pathLength="1" d="M280.6 321.8L302 325.8"/>
      </g>}
  </>;
}

function BoardCards(){
  const id=useId();
  return <>
    <defs>
      <linearGradient id={id} x2=".65" y2="1">
        <stop stopColor="#f8f8f6"/><stop offset="1" stopColor="#ebebe9"/>
      </linearGradient>
    </defs>
    <g transform="rotate(-8 190 383)">
      <ellipse className="intro-shadow" cx="190" cy="383" rx="124" ry="21"/>
    </g>
    <g className="intro-cards">
      <g className="intro-back">
        <image href={back} x="90" y="231" width="150" height="94"/>
        <path className="intro-ink" pathLength="1" d="M109 278L165 266"/>
      </g>
      <g className="intro-middle">
        <image href={middle} x="123" y="263" width="145" height="95"/>
        <path className="intro-ink" pathLength="1" d="M142 311L212 295"/>
      </g>
      <g className="intro-front">
        <image href={front} x="155" y="296" width="139" height="96"/>
        <path className="intro-ink" pathLength="1" d="M174 345.5L237.5 329"/>
        {/* Uncover the original engraved tick along its two strokes. */}
        <path className="intro-uncover" stroke={'url(#'+id+')'} pathLength="1" d="M272.7 319.5L262.5 342L254.5 336"/>
      </g>
    </g>
  </>;
}

function RadarDial(){
  const id=useId();
  return <g transform="translate(195 304) rotate(-12)">
    <defs>
      <linearGradient id={id+'rim'}>
        <stop stopColor="#aaa9a6"/><stop offset=".23" stopColor="#e6e5e1"/>
        <stop offset=".7" stopColor="#babab6"/><stop offset="1" stopColor="#f0efeb"/>
      </linearGradient>
      <linearGradient id={id+'face'} x2=".35" y2="1">
        <stop stopColor="#e6e6e2"/><stop offset=".48" stopColor="#fcfbf8"/><stop offset="1" stopColor="#e4e4df"/>
      </linearGradient>
      <linearGradient id={id+'beam'} x1="0" y1="1" x2="0" y2="0">
        <stop stopColor="#44c7a9" stopOpacity=".38"/><stop offset="1" stopColor="#44c7a9" stopOpacity="0"/>
      </linearGradient>
    </defs>
    <ellipse className="intro-shadow" cy="88" rx="112" ry="18"/>
    <g className="intro-dial">
      <ellipse cy="6" rx="98" ry="74" fill={'url(#'+id+'rim)'}/>
      <ellipse rx="98" ry="74" fill={'url(#'+id+'face)'} stroke="#cfceca"/>
      <g transform="scale(1 .755)">
        <g fill="none" stroke="#cececa">
          {[28,56,84].map(r=><circle key={r} r={r}/>)}
          <circle r="90" strokeDasharray="1 6.07" strokeWidth="4"/>
        </g>
        <g className="intro-sweep">
          <path d="M0 0L42 -72.75A84 84 0 0 1 84 0Z" fill={'url(#'+id+'beam)'}/>
          <path d="M0 0H84" stroke="#52bea5" strokeWidth="2"/>
        </g>
        <circle r="4" fill="#45b69b"/>
        {[[-47,27],[-16,-34],[52,-30]].map(([x,y])=>
          <g key={x} className="intro-contact" transform={`translate(${x} ${y})`}>
            <circle className="intro-ripple" r="6" fill="none" stroke="#45b69b"/>
            <circle className="intro-echo" r="5" fill="#45b69b"/>
          </g>)}
      </g>
    </g>
  </g>;
}

export function Illustration({page=0,link=false}:{page?:number;link?:boolean}){
  const line=chapters[page].line;
  const shadow=useId();
  return <svg className="intro-art" viewBox={link?'0 204 390 207':'0 142 390 332'} aria-hidden="true" fill={'url(#'+shadow+')'}>
    <defs>
      <radialGradient id={shadow}>
        <stop stopColor="var(--shadow)" stopOpacity=".18"/>
        <stop offset="1" stopColor="var(--shadow)" stopOpacity="0"/>
      </radialGradient>
    </defs>
    <path d={line} fill="none" stroke="currentColor" strokeWidth=".75"/>
    {!link&&<path className={page===0?'intro-dot':'intro-current'} d={line} pathLength="100"/>}
    {page===0&&!link&&<path className="intro-wave" d={line} fill="none" stroke="currentColor" transform="translate(0 10)"/>}
    {page===0?<Devices link={link}/>:page===1?<BoardCards/>:page===2?<RadarDial/>:<PaperPuffin/>}
  </svg>;
}

export function Introduction({open}:{open:boolean}){
  const track=useRef<HTMLDivElement>(null);
  const [active,setActive]=useState(0);
  const [neighbor,setNeighbor]=useState<number>();
  const [manual,setManual]=useState(false);
  function show(page:number){
    const el=track.current!;
    el.scrollTo({left:el.clientWidth*page});
  }
  useEffect(()=>{
    if(open)setManual(true);
    if(open||manual||active===chapters.length-1)return;
    const motion=matchMedia('(prefers-reduced-motion:reduce)');
    if(motion.matches)return;
    const timer=window.setTimeout(()=>{if(!motion.matches)show(active+1)},4400);
    return ()=>clearTimeout(timer);
  },[open,manual,active]);
  return <div className="intro-chapters" onPointerDown={()=>setManual(true)} onFocus={()=>setManual(true)} onWheel={()=>setManual(true)}>
    <div className="intro-track" ref={track} onScroll={e=>{
      const el=e.currentTarget;
      // Keep both illustrations moving across the midpoint of a swipe.
      const position=el.scrollLeft/el.clientWidth;
      const page=Math.round(position);
      setActive(page);
      setNeighbor(position===page?undefined:page+Math.sign(position-page));
    }}>
      {chapters.map(({heading,detail},i)=><section key={heading} aria-hidden={active!==i} data-visible={active===i||neighbor===i}>
        <div className="intro-visual"><Illustration page={i}/></div>
        <div className="intro-caption"><h1>{uiText(heading)}</h1><p>{uiText(detail)}</p></div>
      </section>)}
    </div>
    <div className="intro-pages">
      {chapters.map(({heading},i)=><button key={heading} type="button" aria-label={uiText(heading)} aria-current={active===i} onClick={()=>show(i)}/>)}
    </div>
  </div>;
}
