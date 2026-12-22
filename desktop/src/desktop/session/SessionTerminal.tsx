import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {terminalColors,type TerminalTheme} from '../../shared/session/terminalThemes';
import {useEffect,useRef,useState} from 'react';
import {Folder,Monitor,LoaderCircle,TriangleAlert} from 'lucide-react';
import {Terminal} from '@xterm/xterm';
import {FitAddon} from '@xterm/addon-fit';
import {WebglAddon} from '@xterm/addon-webgl';


type Props={api:WorkspaceApi;taskId?:string;active:boolean;scheme:TerminalTheme;dark:boolean;};
type Info={id:string;device:string;shell:string;cwd:string};
type Phase='connecting'|'ready'|'offline'|'ended';
export function SessionTerminal({api,taskId,active,scheme,dark}:Props){
  const colors=terminalColors(scheme,dark);
  const host=useRef<HTMLDivElement>(null),terminal=useRef<Terminal|null>(null);
  const retry=useRef<()=>void>(()=>{});
  const [info,setInfo]=useState<Info>();
  const [phase,setPhase]=useState<Phase>('connecting');
  const [error,setError]=useState('');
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
    term.attachCustomKeyEventHandler(e=>!(e.metaKey&&['c','v'].includes(e.key.toLowerCase())));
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
        ws.onopen=()=>ws.send(JSON.stringify({...size(),resume:session,after:received}));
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
            session=msg.id;setInfo(msg);setPhase('ready');term.options.disableStdin=false;
          }else{
            socket=undefined;ws.close();term.options.disableStdin=true;
            if(msg.error){setError(msg.error);setPhase('offline')}
            else{session=undefined;received=0;setExit(msg.exit??null);setPhase('ended')}
          }
        };
        ws.onclose=()=>{
          if(!disposed&&socket===ws){term.options.disableStdin=true;socket=undefined;setPhase('offline')}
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
      term.dispose();
      terminal.current=null;
    };
  },[api,taskId]);
  useEffect(()=>{if(terminal.current)terminal.current.options.theme=colors},[colors]);
  useEffect(()=>{
    if(!active||phase!=='ready')return;
    const frame=requestAnimationFrame(()=>terminal.current?.focus());
    return ()=>cancelAnimationFrame(frame);
  },[active,phase]);

  return <div className="session-terminal" style={{backgroundColor:colors.background}}>
    {info&&<div className="terminal-context">
      <Monitor size={14}/><span>{info.device} · {info.shell}</span>
      <Folder size={14}/><div className="terminal-path"><bdi dir="ltr" title={info.cwd}>{info.cwd}</bdi></div>
    </div>}
    <div className="terminal-host" ref={host} onKeyDown={e=>e.stopPropagation()}/>
    {phase!=='ready'&&<div className="terminal-status" role="status">
      {phase==='connecting'?<><LoaderCircle size={15}/>{uiText('connecting')}</>:<>
        {phase==='offline'&&<TriangleAlert size={15}/>}
        <span>{phase==='ended'?uiText('terminalExited')+(exit===null?'':' ('+exit+')'):error||uiText('disconnected')}</span>
        <button className="settings-button" onClick={()=>retry.current()}>{phase==='ended'?uiText('newTerminal'):uiText('reconnect')}</button>
      </>}
    </div>}
  </div>;
}
