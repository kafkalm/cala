import {flushSync} from 'react-dom';

type Transition = {ready:Promise<void>;finished:Promise<void>;skipTransition:()=>void};
type Scope = HTMLElement & {startViewTransition?:(update:()=>void)=>Transition};
let active:Transition|undefined;

// Capture only the changing workspace, keeping the sidebar and toolbar live.
export function sessionMotion(update:()=>void, kind:'open'|'close'|'resize'){
  const scope=document.querySelector<Scope>('.workspace-body');
  const commit=()=>flushSync(update);
  if(!scope || matchMedia('(prefers-reduced-motion: reduce)').matches){commit();return}
  if(scope.startViewTransition){
    active?.skipTransition();
    scope.dataset.sessionMotion='true';
    const transition=scope.startViewTransition(commit);
    active=transition;
    transition.ready.catch(()=>{}); // Rapid repeated input can skip a snapshot.
    void transition.finished.finally(()=>{
      if(active===transition){active=undefined;delete scope.dataset.sessionMotion}
    });
    return;
  }
  // Older engines keep the basic slide without animating layout properties.
  const panel=scope.querySelector<HTMLElement>('.session-page');
  if(kind==='close'&&panel){
    void panel.animate([{transform:'translateX(0)'},{transform:'translateX(100%)'}],{duration:240,easing:'cubic-bezier(.4,0,.8,.2)',fill:'forwards'}).finished.then(commit);
  }else{
    commit();
    if(kind==='open')scope.querySelector('.session-page')?.animate([{transform:'translateX(100%)'},{transform:'translateX(0)'}],{duration:300,easing:'cubic-bezier(.2,.8,.2,1)'});
  }
}
