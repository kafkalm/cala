import {flushSync} from 'react-dom';

type Transition = {ready:Promise<void>;finished:Promise<void>;skipTransition:()=>void};
type Scope = HTMLElement & {startViewTransition?:(update:()=>void)=>Transition};
let cancelActive: (()=>void)|undefined;
const enterEasing='cubic-bezier(.2,.8,.2,1)';
const exitEasing='cubic-bezier(.4,0,.8,.2)';

export function sessionMotion(update:()=>void, kind:'open'|'close'|'resize'){
  const layer=document.querySelector<Scope>('.session-layer');
  const scope=layer ?? document.querySelector<Scope>('.workspace-body');
  // Slide the live desktop chat. Only layout changes need old and new snapshots.
  const snapshot=(!layer || kind==='resize') && scope?.startViewTransition;
  const commit=()=>flushSync(update);
  const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
  const selector=layer ? '.topic-fullscreen-shell[data-fullscreen], .session-page' : ':scope > .session-page';
  const panel=scope?.querySelector<HTMLElement>(selector);
  const closing=kind==='close';
  const start=closing && panel && cancelActive && !snapshot && !reduced
    ? getComputedStyle(panel).transform
    : 'translateX(0)';
  cancelActive?.();
  cancelActive=undefined;
  if(!scope || reduced){commit();return}
  // Task switches reuse the open panel instead of sliding it in again.
  if(kind==='open' && panel){commit();return}
  if(snapshot){
    scope.dataset.sessionMotion=kind;
    const transition=snapshot.call(scope,()=>{
      if(cancelActive===cancel)commit();
    });
    const cancel=()=>{delete scope.dataset.sessionMotion;transition.skipTransition()};
    const finish=()=>{if(cancelActive===cancel){cancelActive=undefined;delete scope.dataset.sessionMotion}};
    cancelActive=cancel;
    void transition.ready.catch(()=>{});
    void transition.finished.then(finish,finish);
    return;
  }
  if(!closing || !panel)commit();
  const slide=closing ? panel : kind==='open' ? scope.querySelector(selector) : undefined;
  if(!slide)return;
  const frames=closing ? [start,'translateX(100%)'] : ['translateX(100%)','translateX(0)'];
  const animation=slide.animate(frames.map(transform=>({transform})),{
    duration:closing?180:250,easing:closing?exitEasing:enterEasing,fill:closing?'forwards':'none'
  });
  const cancel=()=>animation.cancel();
  cancelActive=cancel;
  void animation.finished.then(()=>{
    if(cancelActive===cancel){cancelActive=undefined;if(closing)commit()}
  },()=>{});
}
