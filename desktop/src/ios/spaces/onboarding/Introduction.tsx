import island from '@assets/shared/brand/cala-island-semicircle.svg';
import {useEffect,useId,useRef,useState} from 'react';
import {uiText} from '../../../i18n';
import notebook from '@assets/ios/onboarding/notebook.webp';
import phone from '@assets/ios/onboarding/phone.webp';
import back from '@assets/ios/onboarding/back.webp';
import middle from '@assets/ios/onboarding/middle.webp';
import front from '@assets/ios/onboarding/front.webp';
import plane from '@assets/ios/onboarding/plane.webp';

const chapters=[
  {heading:'mobileWorkbench',detail:'mobileWorkbenchDetail',line:'M-10 338 C100 374 164 249 288 300 C328 316 361 341 412 338'},
  {heading:'mobileReview',detail:'mobileReviewDetail',line:'M-10 338 C74 340 130 252 237 291 C300 314 360 344 412 338'},
  {heading:'mobileDispatch',detail:'mobileDispatchDetail',line:'M-10 338 C68 343 146 297 119 271 C98 249 65 254 72 286 C80 321 147 317 195 278 C246 275 296 344 412 338'},
] as const;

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
    {!link&&<path className="intro-current" d={line} pathLength="100"/>}
    {page===0?<>
      <ellipse cx="175" cy="375" rx="125" ry="22" transform="rotate(-6 175 375)"/>
      <ellipse cx="297" cy="376" rx="35" ry="8"/>
      <image className="intro-notebook" href={notebook} x="75" y="223" width="198" height="166"/>
      {/* Project the original island onto the same 56 × 56 plane as the silver screen mark. */}
      {link&&<image className="intro-island" href={island + '#transparent'}
        width="56" height="56" transform="matrix(.8294 -.2537 .1783 .96455 119.84 270.15)"/>}
      <image className="intro-phone" href={phone} x="267" y="267" width="60" height="96"/>
      {link&&<path className="intro-signal" pathLength="100" d="M164 293 Q226 280 287 300"/>}
    </>:page===1?<>
      <ellipse cx="190" cy="383" rx="124" ry="21" transform="rotate(-8 190 383)"/>
      <image className="intro-back" href={back} x="90" y="231" width="150" height="94"/>
      <image className="intro-middle" href={middle} x="123" y="263" width="145" height="95"/>
      <image className="intro-front" href={front} x="155" y="296" width="139" height="96"/>
    </>:<>
      <ellipse cx="218" cy="365" rx="89" ry="11" transform="rotate(-8 218 365)"/>
      <image className="intro-plane" href={plane} x="146" y="225" width="168" height="107"/>
    </>}
  </svg>;
}

export function Introduction({open}:{open:boolean}){
  const track=useRef<HTMLDivElement>(null);
  const [active,setActive]=useState(0);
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
    const timer=window.setTimeout(()=>{if(!motion.matches)show(active+1)},3300);
    return ()=>clearTimeout(timer);
  },[open,manual,active]);
  return <div className="intro-chapters" onPointerDown={()=>setManual(true)} onFocus={()=>setManual(true)} onWheel={()=>setManual(true)}>
    <div className="intro-track" ref={track} onScroll={e=>{
      const el=e.currentTarget;
      setActive(Math.round(el.scrollLeft/el.clientWidth));
    }}>
      {chapters.map(({heading,detail},i)=><section key={heading} aria-hidden={active!==i}>
        <div className="intro-visual"><Illustration page={i}/></div>
        <div className="intro-caption"><h1>{uiText(heading)}</h1><p>{uiText(detail)}</p></div>
      </section>)}
    </div>
    <div className="intro-pages">
      {chapters.map(({heading},i)=><button key={heading} type="button" aria-label={uiText(heading)} aria-current={active===i} onClick={()=>show(i)}/>)}
    </div>
  </div>;
}
