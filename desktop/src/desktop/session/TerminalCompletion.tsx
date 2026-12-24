import {ScrollArea} from '@base-ui/react/scroll-area';
import {File, Folder, GitBranch, GitCommitHorizontal, Minus, Terminal as Prompt} from 'lucide-react';
import {useLayoutEffect, useRef} from 'react';
import type {Terminal} from '@xterm/xterm';

const icons = {command: Prompt, git: GitCommitHorizontal, branch: GitBranch, option: Minus, folder: Folder, file: File};
type Row = {kind:keyof typeof icons; label:string; detail:string};
export type Completion = {
  rows:Row[]; index:number; left:number; top:number; height:number;
  select:(index:number)=>void; accept:(index:number)=>void;
};

export function installCompletion(term:Terminal, update:(menu?:Completion)=>void) {
  let menu:Completion|undefined;
  let pending:Row[]|undefined;
  let timer:number|undefined;
  function close() {
    window.clearTimeout(timer);
    pending=undefined;
    if (!menu) return;
    menu=undefined;
    update();
  }
  function select(index:number) {
    if (!menu || menu.index===index) return;
    menu={...menu,index};
    update(menu);
  }
  function accept(index:number) {
    if (!menu) return;
    close();
    term.focus();
    term.input('\x1b[9;'+String(index+1).padStart(2,'0')+'~');
  }
  const screen=term.element!.querySelector<HTMLElement>('.xterm-screen')!;
  function show() {
    const buffer=term.buffer.active;
    if (!pending?.length || buffer.type!=='normal' || buffer.viewportY!==buffer.baseY ||
        document.activeElement!==term.textarea || term.options.disableStdin) return close();
    const cell=screen.clientHeight/term.rows;
    const y=buffer.cursorY*cell;
    const below=screen.clientHeight-y-cell;
    const above=below<Math.min(6,pending.length)*28+12 && y>below;
    const height=Math.min(6*28+8,pending.length*28+8,(above?y:below)-4);
    if (height<32) return close();
    const x=buffer.cursorX*screen.clientWidth/term.cols;
    const left=Math.max(0,Math.min(x-12,screen.clientWidth-370));
    const top=above?y-height-4:y+cell+4;
    menu={rows:pending,index:0,left,top,height,select,accept};
    update(menu);
    pending=undefined;
  }
  const osc=term.parser.registerOscHandler(633,data=>{
    if (!data.startsWith('Cala;')) return false;
    window.clearTimeout(timer);
    if (data.length===5) close();
    else {
      pending=data.slice(5).split('␞',32).map(item=>{
        const [kind,label,detail]=item.split('␟');
        return {kind:kind as keyof typeof icons,label,detail};
      });
      // ZLE sends the candidates just before repainting the edited line.
      timer=window.setTimeout(show,menu?0:55);
    }
    return true;
  });
  const input=term.onData(data=>{
    if (!menu || /[\r\n\x03\x1b]/.test(data)) return close();
    // Keep the list in place until ZLE replaces it on the next redraw.
    window.clearTimeout(timer);
    pending=undefined;
    timer=window.setTimeout(close,180);
  });
  const listeners=[osc,input,term.onResize(close),term.onScroll(close)];
  term.textarea!.addEventListener('blur',close);
  screen.addEventListener('pointerdown',close);
  return {
    close,
    key(e:KeyboardEvent) {
      if (!menu || e.type!=='keydown' || e.isComposing || e.keyCode===229 || e.metaKey || e.altKey || e.ctrlKey || e.shiftKey) return false;
      const {index,rows}=menu;
      if (e.key==='Escape') close();
      else if (e.key==='Tab') accept(index);
      else if (e.key==='ArrowDown' || e.key==='ArrowUp')
        select((index+(e.key==='ArrowDown'?1:-1)+rows.length)%rows.length);
      else return false;
      e.preventDefault();
      return true;
    },
    dispose() {
      close();
      listeners.forEach(x=>x.dispose());
      term.textarea!.removeEventListener('blur',close);
      screen.removeEventListener('pointerdown',close);
    }
  };
}

export function TerminalCompletion({menu}:{menu:Completion}) {
  const {index,left,top,height,rows}=menu;
  const selected=useRef<HTMLDivElement>(null);
  useLayoutEffect(()=>{selected.current?.scrollIntoView({block:'nearest'})},[index,rows]);
  return <ScrollArea.Root className="terminal-completion" style={{position:"absolute",left,top,height}}
    onMouseDown={e=>e.preventDefault()} onWheel={e=>e.stopPropagation()}>
    <ScrollArea.Viewport role="listbox" tabIndex={-1}>
      {rows.map(({kind,label,detail},i)=>{
        const Icon=Object.hasOwn(icons,kind)?icons[kind]:Prompt;
        return <div role="option" aria-selected={i===index} key={i} ref={i===index?selected:null}
          onMouseMove={()=>menu.select(i)} onClick={()=>menu.accept(i)} title={detail?label+' — '+detail:label}>
          <Icon size={14}/><code>{label}</code>{detail&&<span>{detail}</span>}
        </div>;
      })}
    </ScrollArea.Viewport>
    <ScrollArea.Scrollbar className="terminal-completion-scroll"><ScrollArea.Thumb/></ScrollArea.Scrollbar>
  </ScrollArea.Root>;
}
