import React,{useLayoutEffect,useRef,useState} from 'react';
import {createPortal,flushSync} from 'react-dom';
import {Drawer} from '@base-ui/react/drawer';
import {ArrowRight,Check,ChevronRight,Link2,Monitor,ScanLine,X} from 'lucide-react';
import {focusPairingInput,openCameraSettings,pairDevice,pastePairingLink,scanPairingCode} from '../../../api/host';
import {uiText} from '../../../i18n';
import CalaWordmark from '@assets/shared/brand/cala-wordmark.inline.svg';
import {PairingCodeCells,pairingError} from '../../../shared/settings/RemoteConnect';
import {Illustration,Introduction} from './Introduction';
import {useKeyboard} from '../../useKeyboard';
import {useAppearance} from '../../../useAppearance';

type Props={
  connected:(animate:boolean)=>void;
  close?:()=>void;
};

export function PhonePairing({connected,close}:Props){
  const container=useRef<HTMLElement>(null);
  useKeyboard(container);
  const {darkMode}=useAppearance();
  const input=useRef<HTMLInputElement>(null);
  const visual=useRef<HTMLDivElement>(null);
  const viewport=useRef<HTMLDivElement>(null);
  const [phase,setPhase]=useState<'intro'|'editing'|'connecting'|'connected'>('intro');
  const [code,setCode]=useState('');
  const [selection,setSelection]=useState<{start:number;end:number}>();
  const [error,setError]=useState('');
  const [scanning,setScanning]=useState(false);
  const [cameraError,setCameraError]=useState<'denied'|'unavailable'>();
  const busy=phase==='connecting'||phase==='connected';
  useLayoutEffect(()=>{
    if(close)setPhase('editing');
  },[]);
  // Keep legacy invitations available for retry without filling the number pad
  // with an invisible URL that intercepts long presses in WKWebView.
  const digits=code.length>8?'':code;
  const reenter=error===uiText('pairingExpired')||error===uiText('pairingInviteInvalid')||error===uiText('pairingDigits');

  function dismissKeyboard(){
    // Keep the outgoing illustration at its original size while iOS restores the viewport.
    const el=viewport.current!;
    el.style.setProperty('--pair-height',el.clientHeight+'px');
    input.current?.blur();
  }
  async function connect(value:string){
    if(busy||value.length<8)return;
    // Start from the image above the number pad, before blur restores the full viewport.
    const rect=visual.current!.getBoundingClientRect();
    const root=container.current!;
    root.style.setProperty('--pair-origin',rect.top+rect.height/2+'px');
    dismissKeyboard();
    setPhase('connecting');
    setError('');
    try{
      await pairDevice(value);
      setPhase('connected');
      connected(!matchMedia('(prefers-reduced-motion:reduce)').matches);
    }catch(e){
      flushSync(()=>{
        setError(pairingError(e));
        setPhase('editing');
      });
      const field=input.current;
      if(!field)return;
      await focusPairingInput(field.id);
      field.setSelectionRange(field.value.length,field.value.length);
    }
  }
  async function scan(){
    const field=input.current;
    if(!field||scanning||busy)return;
    const start=field.selectionStart,end=field.selectionEnd;
    setScanning(true);
    setCameraError(undefined);
    field.blur();
    const result=await scanPairingCode().catch(()=>'unavailable');
    setScanning(false);
    if(!field.isConnected||field!==input.current)return;
    if(/^\d{8}$/.test(result))return change(result);
    if(result)setCameraError(result==='denied'?'denied':'unavailable');
    await focusPairingInput(field.id);
    field.setSelectionRange(start,end);
    syncSelection();
  }
  async function pasteLink(){
    const field=input.current;
    const text=await pastePairingLink();
    if(!field?.isConnected||field!==input.current)return;
    change(text,true);
  }
  function change(raw:string,linkOnly=false){
    if(busy)return;
    setCameraError(undefined);
    const value=raw.trim();
    // Keep accepting existing invitations when pasted into the same native field.
    const invitation=value.startsWith('cala://pair#')||/^(?:\{|https?:\/\/[^/]+\/mobile#)/.test(value);
    if(linkOnly&&!invitation){
      setError(uiText('invalidInviteLink'));
      return;
    }
    // The first keystroke after a failure starts over. A tap on one cell edits only that digit.
    const restart=error&&digits.length===8&&value.startsWith(digits)&&value.length===9;
    const next=restart?value.slice(-1):invitation?value:value.normalize('NFKC').replace(/[\s–-]/g,'');
    if(!invitation&&!/^\d{0,8}$/.test(next)){
      setError(uiText('pairingDigits'));
      return;
    }
    setCode(next);
    setError('');
    if(invitation||next.length===8)void connect(next);
  }
  function syncSelection(){
    const el=input.current!;
    setSelection({start:el.selectionStart??0,end:el.selectionEnd??0});
  }
  function pickDigit(event:React.MouseEvent<HTMLInputElement>){
    if(busy||!event.detail||!digits)return;
    const cells=event.currentTarget.parentElement!.querySelectorAll('.pairing-code-cell');
    const index=Array.from(cells).findIndex(cell=>event.clientX<cell.getBoundingClientRect().right);
    const start=Math.min(index<0?7:index,digits.length);
    if(start===digits.length)return;
    event.currentTarget.setSelectionRange(start,start+1);
    setError('');
    syncSelection();
  }
  function clearCode(){
    setCode('');setError('');setCameraError(undefined);
    input.current?.focus({preventScroll:true});
    setSelection({start:0,end:0});
  }
  return createPortal(<main ref={container} className="workspace-app ios-app mobile-intro" data-theme={darkMode?'dark':'light'}>
  <Drawer.Root open={phase==='editing'} onOpenChange={(next,event)=>{
    if(busy||scanning)return event.cancel();
    if(!next){
      dismissKeyboard();
      if(close)return close();
      setCameraError(undefined);
      return setPhase('intro');
    }
    // WKWebView only shows the number pad while the tap gesture is still active.
    flushSync(()=>setPhase('editing'));
    input.current?.focus({preventScroll:true});
    input.current?.setSelectionRange(digits.length,digits.length);
  }}>
    {!close&&<div className="intro-body" data-open={phase!=='intro'} inert={busy}>
      <CalaWordmark/>
      <Introduction open={phase!=='intro'}/>
      <Drawer.Trigger className="intro-connect">{uiText('connectComputer')}<ArrowRight size={20} aria-hidden="true"/></Drawer.Trigger>
    </div>}
    {busy&&<div className="pair-progress" data-phase={phase}>
      <CalaWordmark/>
      <div className="intro-visual"><Illustration link/></div>
      <div role="status">{phase==='connected'?<><Check size={19} aria-hidden="true"/>{uiText('connected')}</>:uiText('connecting')}</div>
    </div>}
    <Drawer.Portal container={container}>
      <Drawer.Backdrop className="pair-backdrop"/>
      <Drawer.Viewport className="pair-viewport" ref={viewport} inert={busy}>
        <div className="pair-scene" aria-hidden="true"><CalaWordmark/><div className="intro-visual" ref={visual}><Illustration link/></div></div>
        <Drawer.Popup className="pair-sheet" initialFocus={close?input:false} finalFocus={busy?false:undefined} onMouseDown={e=>{
          // Don't let the keyboard move a button away between touch-down and click.
          if((e.target as Element).closest('button'))e.preventDefault();
        }}>
          <div className="pair-heading">
            <Drawer.Title>{uiText('enterPairingCode')}</Drawer.Title>
            <Drawer.Close aria-label={uiText('dismissProject')}><X size={17}/></Drawer.Close>
          </div>
          <Drawer.Content>
            <Drawer.Description className="pair-source" id="pair-source">
              <Monitor size={18} aria-hidden="true"/><span className="pair-computer">{uiText('onComputer')}</span>
              <span>{uiText('settings')}</span><ChevronRight size={13} aria-hidden="true"/>
              {uiText('devices')}<ChevronRight size={13} aria-hidden="true"/>{uiText('pairingCode')}
            </Drawer.Description>
            <form onSubmit={e=>{e.preventDefault();void connect(code)}}>
              <div className="pairing-code-field" data-invalid={!!error}>
                <input ref={input} id="pair-code" inputMode="numeric" autoComplete="one-time-code" enterKeyHint="go"
                  autoCapitalize="none" autoCorrect="off" spellCheck={false} value={digits} aria-label={uiText('pairingCode')}
                  aria-invalid={!!error} aria-describedby={error&&!cameraError?'pair-error':'pair-source'}
                  onChange={e=>change(e.target.value)} onClick={pickDigit} onSelect={syncSelection}
                  onFocus={syncSelection} onBlur={()=>setSelection(undefined)}
                  onPaste={e=>{
                    const text=e.clipboardData.getData('text');
                    if(text.replace(/[\s–-]/g,'').length>=8){e.preventDefault();change(text)}
                  }}/>
                <div aria-hidden="true">{code&&!digits?<span className="pair-invitation">{uiText('pairingInvitation')}</span>:
                  <PairingCodeCells value={digits} selection={!busy&&!error?selection:undefined}/>}</div>
              </div>
              {cameraError?<div className="pair-camera-error" role="alert">
                {cameraError==='denied'?<>{uiText('pairCameraDenied')}<button type="button" onClick={openCameraSettings}>{uiText('openSettings')}</button></>:uiText('pairCameraUnavailable')}
              </div>:error&&<p id="pair-error" role="alert">{error}</p>}
              <div className="pair-feedback">
                <button type="button" onClick={scan} disabled={scanning} aria-busy={scanning}>
                  <ScanLine size={17} aria-hidden="true"/>{uiText('scanToPair')}
                </button>
                {!error||error===uiText('invalidInviteLink')
                  ?<button type="button" onClick={pasteLink}><Link2 size={16} aria-hidden="true"/>{uiText('pasteLink')}</button>
                  :reenter?<button type="button" onClick={clearCode}>{uiText('reenterCode')}</button>
                    :<button type="submit">{uiText('retry')}</button>}
              </div>
            </form>
          </Drawer.Content>
        </Drawer.Popup>
      </Drawer.Viewport>
    </Drawer.Portal>
  </Drawer.Root>
  </main>,document.body);
}
