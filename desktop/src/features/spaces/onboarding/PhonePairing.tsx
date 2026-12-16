import React,{useRef,useState} from 'react';
import {flushSync} from 'react-dom';
import {Drawer} from '@base-ui/react/drawer';
import {ArrowRight,Check,ChevronRight,Monitor,X} from 'lucide-react';
import {nativeMobile} from '../../../api/mobileHost';
import {uiText} from '../../../i18n';
import {CalaWordmark} from '../../../ui/CalaWordmark';
import {PairingCodeCells,pairingError} from '../../settings/RemoteConnect';
import {Illustration,Introduction} from './Introduction';

type Props={
  container:React.RefObject<HTMLElement|null>;
  pair:(code:string)=>Promise<void>;
  connected:(animate:boolean)=>void;
};

export function PhonePairing({container,pair,connected}:Props){
  const input=useRef<HTMLInputElement>(null);
  const visual=useRef<HTMLDivElement>(null);
  const [phase,setPhase]=useState<'intro'|'editing'|'connecting'|'connected'>('intro');
  const [code,setCode]=useState('');
  const [selection,setSelection]=useState<{start:number;end:number}>();
  const [error,setError]=useState('');
  const busy=phase==='connecting'||phase==='connected';
  // Keep legacy invitations available for retry without filling the number pad
  // with an invisible URL that intercepts long presses in WKWebView.
  const digits=code.length>8?'':code;
  const reenter=error===uiText('pairingExpired')||error===uiText('pairingInviteInvalid')||error===uiText('pairingDigits');

  async function connect(value:string){
    if(busy||value.length<8)return;
    // Start from the image above the number pad, before blur restores the full viewport.
    const rect=visual.current!.getBoundingClientRect();
    const root=container.current!;
    root.style.setProperty('--pair-origin',rect.top+rect.height/2+'px');
    root.style.setProperty('--pair-height',root.clientHeight+'px');
    input.current?.blur();
    setPhase('connecting');
    setError('');
    try{
      await pair(value);
      setPhase('connected');
      connected(!matchMedia('(prefers-reduced-motion:reduce)').matches);
    }catch(e){
      flushSync(()=>{
        setError(pairingError(e));
        setPhase('editing');
      });
      const field=input.current;
      if(!field)return;
      if(nativeMobile)await nativeMobile.call({op:'focusInput',id:field.id});
      else field.focus({preventScroll:true});
      field.setSelectionRange(field.value.length,field.value.length);
    }
  }
  function change(raw:string){
    if(busy)return;
    const value=raw.trim();
    // Keep accepting existing invitations when pasted into the same native field.
    const invitation=nativeMobile?/^(?:\{|https?:\/\/[^/]+\/mobile#)/.test(value):/^[a-f\d]{32}$/i.test(value);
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
    setCode('');setError('');
    input.current?.focus({preventScroll:true});
    setSelection({start:0,end:0});
  }
  return <Drawer.Root open={phase==='editing'} onOpenChange={(next,event)=>{
    if(busy)return event.cancel();
    if(!next)return setPhase('intro');
    // WKWebView only shows the number pad while the tap gesture is still active.
    flushSync(()=>setPhase('editing'));
    input.current?.focus({preventScroll:true});
    input.current?.setSelectionRange(digits.length,digits.length);
  }}>
    <div className="intro-body" data-open={phase!=='intro'} inert={busy}>
      <CalaWordmark/>
      <Introduction open={phase!=='intro'}/>
      <Drawer.Trigger className="intro-connect">{uiText('connectComputer')}<ArrowRight size={20} aria-hidden="true"/></Drawer.Trigger>
    </div>
    {busy&&<div className="pair-progress" data-phase={phase}>
      <CalaWordmark/>
      <div className="intro-visual"><Illustration link/></div>
      <div role="status">{phase==='connected'?<><Check size={19} aria-hidden="true"/>{uiText('connected')}</>:uiText('connecting')}</div>
    </div>}
    <Drawer.Portal container={container}>
      <Drawer.Backdrop className="pair-backdrop"/>
      <Drawer.Viewport className="pair-viewport" inert={busy}>
        <div className="pair-scene" aria-hidden="true"><CalaWordmark/><div className="intro-visual" ref={visual}><Illustration link/></div></div>
        <Drawer.Popup className="pair-sheet" initialFocus={false} finalFocus={busy?false:undefined} onMouseDown={e=>{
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
                  aria-invalid={!!error} aria-describedby={error?'pair-error':'pair-source'}
                  onChange={e=>change(e.target.value)} onClick={pickDigit} onSelect={syncSelection}
                  onFocus={syncSelection} onBlur={()=>setSelection(undefined)}
                  onPaste={e=>{
                    const text=e.clipboardData.getData('text');
                    if(text.replace(/[\s–-]/g,'').length>=8){e.preventDefault();change(text)}
                  }}/>
                <div aria-hidden="true">{code&&!digits?<span className="pair-invitation">{uiText('pairingInvitation')}</span>:
                  <PairingCodeCells value={digits} selection={!busy&&!error?selection:undefined}/>}</div>
              </div>
              <div className="pair-feedback">
                {error&&<><p id="pair-error" role="alert">{error}</p>
                  {reenter?<button type="button" onClick={clearCode}>{uiText('reenterCode')}</button>
                    :<button type="submit">{uiText('retry')}</button>}</>}
              </div>
            </form>
          </Drawer.Content>
        </Drawer.Popup>
      </Drawer.Viewport>
    </Drawer.Portal>
  </Drawer.Root>;
}
