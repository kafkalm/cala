import {uiText} from '../../i18n';
import React,{useState} from 'react';
import {useMobileLayout} from './MobileWorkspace';
import {Smartphone} from 'lucide-react';
import {CalaWordmark} from '../../ui/CalaWordmark';
import {nativeMobile,pairMobile} from '../../api/mobileHost';
import {useAppearance} from '../../useAppearance';

let inviteCode=new URLSearchParams(location.hash.slice(1)).get('code')||'';
if(inviteCode)history.replaceState(null,'',location.pathname);

export function MobilePairing({connected}:{connected:()=>void}){
  const {ref,mobile}=useMobileLayout();
  const appearance=useAppearance();
  const [code,setCode]=useState(inviteCode),[busy,setBusy]=useState(false),[error,setError]=useState('');
  return <main ref={ref} data-mobile={mobile} className="workspace-app mobile-pairing" data-theme={appearance.darkMode?'dark':'light'}>
    <form className="mobile-card settings-form" onSubmit={async e=>{
      e.preventDefault();setBusy(true);setError('');
      try{await pairMobile(code.trim(),/iPhone/i.test(navigator.userAgent)?'iPhone':uiText('toolsBrowser'));inviteCode='';connected()}
      catch(e){setError(String(e))}finally{setBusy(false)}
    }}>
      {!mobile&&<CalaWordmark/>}
      <h1><Smartphone size={19}/>{uiText('pairDevice')}</h1>
      <label className="settings-field">{nativeMobile?uiText('pairingInvitation'):uiText('pairingCode')}
        <input required enterKeyHint="go" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={code} onChange={e=>setCode(e.target.value)}/>
      </label>
      {error&&<p role="alert">{error}</p>}
      <button className="settings-button settings-primary" disabled={busy||!code.trim()}>{busy?uiText('pairing'):uiText('pair')}</button>
    </form>
  </main>;
}
