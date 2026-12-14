import {useLayoutEffect,useRef} from 'react';

// The selected control owns its fill. Only move the ::before layer, never its hit area.
export function useSelectionMotion<T extends HTMLElement>(value:string,selector:string){
  const group=useRef<T>(null);
  const previous=useRef<HTMLElement>(null);
  const motion=useRef<Animation>(null);
  useLayoutEffect(()=>{
    const from=previous.current;
    const to=group.current?.querySelector<HTMLElement>(selector)??null;
    previous.current=to;
    if(!to||!from?.isConnected||from===to||matchMedia('(prefers-reduced-motion:reduce)').matches||
      !('pseudoElement' in KeyframeEffect.prototype))return;
    const start=from.getBoundingClientRect(),end=to.getBoundingClientRect();
    if(!start.width||!end.width||!end.height)return;
    // A second key press can reverse an unfinished slide.
    const transform=getComputedStyle(from,'::before').transform;
    const offset=transform==='none'?new DOMMatrixReadOnly():new DOMMatrixReadOnly(transform);
    motion.current?.cancel();
    const x=start.left-end.left+offset.e,y=start.top-end.top+offset.f;
    if(Math.abs(y)>group.current!.clientHeight)return;
    const scaleX=start.width*offset.a/end.width,scaleY=start.height*offset.d/end.height;
    motion.current=to.animate([
      {transform:'translate('+x+'px,'+y+'px) scale('+scaleX+','+scaleY+')'},
      {transform:'none'}
    ],{pseudoElement:'::before',duration:240,easing:'cubic-bezier(.2,.8,.2,1)'});
  },[value,selector]);
  return group;
}
