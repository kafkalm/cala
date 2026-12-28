import {TerminalCompletion,installCompletion,type Completion} from './TerminalCompletion';
import {filePicker} from '../../api/host';
import {installTerminalLinks,type TerminalFile} from './terminalLinks';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {terminalColors,type TerminalTheme} from '../../shared/session/terminalThemes';
import {TooltipButton} from '../../ui/TooltipButton';
import {newId} from '../../ui/newId';
import {arrange, firstPane, replacePane, terminalLayoutKey, type Axis, type Layout} from '../../shared/session/terminalLayout';
import {matches, paneActions, shortcutLabel, useShortcuts} from '../../shared/shortcuts';
import {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Columns2,Rows2,Maximize2,Minimize2,X,Folder,Monitor,LoaderCircle,TriangleAlert} from 'lucide-react';
import {Terminal} from '@xterm/xterm';
import {FitAddon} from '@xterm/addon-fit';
import {loadTerminalImages} from './terminalImages';
import {WebglAddon} from '@xterm/addon-webgl';


type Props={directory?:string;openFile?:(file:TerminalFile,fail:(message:string)=>void)=>void;api:WorkspaceApi;taskId?:string;active:boolean;scheme:TerminalTheme;dark:boolean;};
type Info={id:string;device:string;shell:string;cwd:string};
type Phase='connecting'|'ready'|'offline'|'ended';
export function SessionTerminal({number = 1, ...props}: Props & {number?: number}) {
  const key = terminalLayoutKey(props.taskId, number);
  const [tree, setTree] = useState<Layout>(() => JSON.parse(localStorage.getItem(key) ?? '"root"'));
  const [selected, select] = useState(() => firstPane(tree));
  const [zoom, setZoom] = useState(false);
  const viewport = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({width: 0, height: 0});
  const shortcuts = useShortcuts();
  const {panes, dividers, bounds} = arrange(tree, size.width, size.height);
  const multiple = panes.length > 1;

  useLayoutEffect(() => {
    const el = viewport.current!;
    const observer = new ResizeObserver(() => {
      if (el.clientWidth && el.clientHeight) setSize({width: el.clientWidth, height: el.clientHeight});
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (typeof tree === 'string') localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(tree));
  }, [key, tree]);

  useLayoutEffect(() => {
    if (!props.active || !multiple) return;
    const pane = viewport.current?.querySelector<HTMLElement>('.terminal-pane[data-selected=true]');
    pane?.scrollIntoView({block: 'nearest', inline: 'nearest'});
  }, [props.active, selected, zoom, multiple]);

  function split(id: string, axis: Axis) {
    const b = newId();
    setTree(replacePane(tree, id, {id: newId(), axis, fraction: .5, a: id, b})!);
    setZoom(false);
    select(b);
  }
  function toggleZoom(id: string) {
    select(id);
    setZoom(!zoom);
  }
  function close(id: string) {
    const index = panes.findIndex(p => p.id === id);
    setTree(replacePane(tree, id, null)!);
    setZoom(false);
    select((panes[index + 1] ?? panes[index - 1]).id);
  }
  function hint(action: 'splitRight' | 'splitDown' | 'zoomPane') {
    const label = uiText(action === 'zoomPane' && zoom ? 'restore' : action);
    return shortcuts[action] ? label + ' (' + shortcutLabel(shortcuts[action]) + ')' : label;
  }
  return <div ref={viewport} className="terminal-layout" onKeyDownCapture={e => {
    if (!props.active || e.nativeEvent.isComposing) return;
    const action = paneActions.find(id => matches(id, e));
    if (!action || (!multiple && (action === 'nextPane' || action === 'zoomPane'))) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    if (action === 'nextPane') select(panes[(panes.findIndex(p => p.id === selected) + 1) % panes.length].id);
    else if (action === 'zoomPane') toggleZoom(selected);
    else split(selected, action === 'splitRight' ? 'width' : 'height');
  }}>
    <div className="terminal-surface" style={zoom || !multiple ? size : bounds}>
      {panes.map(({id, box}) => {
        const current = id === selected;
        return <div className="terminal-pane" key={id} hidden={zoom && !current}
          data-selected={multiple && current} style={zoom || !multiple ? {inset: 0} : box}
          onPointerDown={() => select(id)} onFocusCapture={() => select(id)}>
          <TerminalPane {...props} active={props.active && current} zoom={zoom}>
            <div className="terminal-actions">
              {!zoom && <>
                <TooltipButton className="tool-add" label={hint('splitRight')} onClick={() => split(id, 'width')}><Columns2 size={15}/></TooltipButton>
                <TooltipButton className="tool-add" label={hint('splitDown')} onClick={() => split(id, 'height')}><Rows2 size={15}/></TooltipButton>
              </>}
              {multiple && <>
                <TooltipButton className="tool-add" label={hint('zoomPane')} onClick={() => toggleZoom(id)}>
                  {zoom ? <Minimize2 size={14}/> : <Maximize2 size={14}/>}
                </TooltipButton>
                <TooltipButton className="tool-add" data-close-pane={props.active && current} label={uiText('closePane')} onClick={() => close(id)}><X size={15}/></TooltipButton>
              </>}
            </div>
          </TerminalPane>
        </div>;
      })}
      {!zoom && dividers.map(({split, box, min, max, at, size}) => {
        const vertical = split.axis === 'width';
        function resize(position: number) {
          const fraction = Math.min(max, Math.max(min, position)) / size;
          setTree(replacePane(tree, split, {...split, fraction})!);
        }
        return <div className="terminal-divider" key={split.id} style={box} role="separator"
          aria-orientation={vertical ? 'vertical' : 'horizontal'} aria-label={uiText('resizePane')}
          tabIndex={0} aria-valuemin={min} aria-valuemax={max} aria-valuenow={at}
          onPointerDown={e => {
            e.preventDefault();
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={e => {
            if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
            const rect = e.currentTarget.getBoundingClientRect();
            resize(at + (vertical ? e.clientX - rect.left - 3 : e.clientY - rect.top - 3));
          }}
          onDoubleClick={() => resize(size / 2)}
          onKeyDown={e => {
            const keys = vertical ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
            if (!keys.includes(e.key)) return;
            e.preventDefault();
            e.stopPropagation();
            resize(at + (e.key === keys[0] ? -16 : 16));
          }}/>;
      })}
    </div>
  </div>;
}

function TerminalPane({directory,openFile,api,taskId,active,scheme,dark,zoom,children}:Props & {zoom: boolean; children: React.ReactNode}){

  const colors=terminalColors(scheme,dark);
  const host=useRef<HTMLDivElement>(null),terminal=useRef<Terminal|null>(null);
  const retry=useRef<()=>void>(()=>{});
  const [info,setInfo]=useState<Info>();
  const [phase,setPhase]=useState<Phase>('connecting');
  const [error,setError]=useState('');
  const [menu,setMenu]=useState<Completion>();
  const [linkError,setLinkError]=useState('');
  const openRef=useRef(openFile);
  openRef.current=openFile;
  const [exit,setExit]=useState<number|null>(null);


  useEffect(()=>{
    const el=host.current!;
    const term=new Terminal({
      theme:colors,fontFamily:'"SF Mono", Menlo, Consolas, monospace',fontSize:13,lineHeight:1.23,
      minimumContrastRatio:4.5,
      cursorBlink:!matchMedia('(prefers-reduced-motion:reduce)').matches,
      scrollback:5000,disableStdin:true,macOptionIsMeta:true,
    });
    terminal.current=term;
    const fit=new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    try{
      const gpu=new WebglAddon();
      gpu.onContextLoss(()=>gpu.dispose());
      term.loadAddon(gpu);
    }catch{/* xterm keeps the DOM renderer on systems without WebGL2. */}
    const disposeImages=loadTerminalImages(term);
    const completion=installCompletion(term,setMenu);
    const initLinks=installTerminalLinks(term,cwd=>setInfo(old=>old&&{...old,cwd}),(event,target)=>{
      if(event.button!==0||event.shiftKey||term.hasSelection())return;
      setLinkError('');
      if(typeof target==='string')window.open(target,'_blank','noopener');
      else if(openRef.current)openRef.current(target,setLinkError);
      else void filePicker?.openTerminalPath(target.path).then(setLinkError).catch(e=>setLinkError(String(e)));
    });
    const resize=()=>{if(el.clientWidth&&el.clientHeight)fit.fit()};
    const observer=new ResizeObserver(resize);
    observer.observe(el);
    let socket:WebSocket|undefined,disposed=false,session:string|undefined,received=0;
    const encoder=new TextEncoder();
    const size=()=>({cols:term.cols,rows:term.rows});
    function send(bytes:Uint8Array<ArrayBuffer>){
      if(socket?.readyState!==WebSocket.OPEN||term.options.disableStdin)return;
      for(let i=0;i<bytes.length;i+=32768)socket.send(bytes.subarray(i,i+32768));
    }
    term.onData(data=>send(encoder.encode(data)));
    term.onBinary(data=>send(Uint8Array.from(data,c=>c.charCodeAt(0))));
    term.onResize(()=>{if(socket?.readyState===WebSocket.OPEN)socket.send(JSON.stringify({resize:size()}))});
    term.attachCustomKeyEventHandler(e=>{
      if(completion.key(e))return false;
      if(!e.metaKey||e.isComposing||e.altKey||e.ctrlKey||e.shiftKey)return true;
      if(['c','v'].includes(e.key.toLowerCase()))return false;
      if(term.buffer.active.type==='alternate')return true;
      const key=({ArrowLeft:'\x01',ArrowRight:'\x05',Backspace:'\x15',k:'clear'} as Record<string,string>)[e.key];
      if(!key)return true;
      e.preventDefault();
      if(e.type==='keydown'){
        if(key==='clear'){term.clear();term.input('\x0c')}
        else term.input(key);
      }
      return false;
    });
    async function connect(){
      setPhase('connecting');setError('');
      resize();
      try{
        const {path}=await api<{path:string}>('terminalTicket',{id:taskId});
        if(disposed)return;
        const url=new URL(path,location.href);
        url.protocol=url.protocol==='https:'?'wss:':'ws:';
        const ws=new WebSocket(url);
        socket=ws;
        ws.binaryType='arraybuffer';
        ws.onopen=()=>ws.send(JSON.stringify({...size(),directory,resume:session,after:received}));
        ws.onmessage=({data})=>{
          if(disposed||socket!==ws)return;
          if(typeof data!=='string'){
            const seq=new DataView(data).getUint32(0);
            received=seq;
            term.write(new Uint8Array(data,4),()=>{
              if(ws.readyState===WebSocket.OPEN)ws.send(JSON.stringify({ack:seq}));
            });
            return;
          }
          const msg=JSON.parse(data);
          if(msg.id){
            if(!session){initLinks(msg);setInfo(msg)}
            session=msg.id;setPhase('ready');term.options.disableStdin=false;
          }else{
            socket=undefined;ws.close();term.options.disableStdin=true;
            if(msg.error){setError(msg.error);setPhase('offline')}
            else{session=undefined;received=0;setExit(msg.exit??null);setPhase('ended')}
          }
        };
        ws.onclose=()=>{
          if(!disposed&&socket===ws){completion.close();term.options.disableStdin=true;socket=undefined;setPhase('offline')}
        };
      }catch(e){if(!disposed){setPhase('offline');setError(String(e))}}
    }
    retry.current=()=>{if(!session){term.reset();setInfo(undefined)}void connect()};
    void connect();
    return ()=>{
      disposed=true;
      observer.disconnect();
      if(socket?.readyState===WebSocket.OPEN)socket.send('"close"');
      socket?.close();
      completion.dispose();
      disposeImages();
      term.dispose();
      terminal.current=null;
    };
  },[api,taskId,directory]);
  useEffect(()=>{if(terminal.current)terminal.current.options.theme=colors},[colors]);
  useEffect(()=>{
    if(!active||phase!=='ready')return;
    const frame=requestAnimationFrame(()=>terminal.current?.focus());
    return ()=>cancelAnimationFrame(frame);
  },[active,phase,zoom]);

  return <div className="session-terminal" style={{backgroundColor:colors.background,'--term-bg':colors.background,'--term-fg':colors.foreground,'--term-blue':colors.blue} as React.CSSProperties}>
    <div className="terminal-context">
      {info&&<>
      <Monitor size={14}/><span>{info.device} · {info.shell}</span>
      <Folder size={14}/><div className="terminal-path"><bdi dir="ltr" title={info.cwd}>{info.cwd}</bdi></div>
      </>}
      {children}
    </div>
    <div className="terminal-host" ref={host} onKeyDown={e=>{e.stopPropagation();if(linkError)setLinkError('')}}>
      {menu&&active&&phase==='ready'&&<TerminalCompletion menu={menu}/>}
    </div>
    {linkError&&<div className="terminal-status" role="alert">{linkError}
      <button className="tool-add" aria-label={uiText('close')} onClick={()=>{setLinkError('');terminal.current?.focus()}}><X size={15}/></button>
    </div>}
    {phase!=='ready'&&<div className="terminal-status" role="status">
      {phase==='connecting'?<><LoaderCircle size={15}/>{uiText('connecting')}</>:<>
        {phase==='offline'&&<TriangleAlert size={15}/>}
        <span>{phase==='ended'?uiText('terminalExited')+(exit===null?'':' ('+exit+')'):error||uiText('disconnected')}</span>
        <button className="settings-button" onClick={()=>retry.current()}>{phase==='ended'?uiText('newTerminal'):uiText('reconnect')}</button>
      </>}
    </div>}
  </div>;
}
