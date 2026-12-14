import {uiText} from '../../i18n';
import React,{useState} from 'react';
import {useMobileLayout} from './MobileWorkspace';
import {Smartphone} from 'lucide-react';
import {CalaWordmark} from '../../ui/CalaWordmark';
import {SubmitButton} from '../../ui/SubmitButton';
import {pairingError} from '../settings/RemoteConnect';
import {nativeMobile,pairMobile} from '../../api/mobileHost';
import {useAppearance} from '../../useAppearance';

let inviteCode=new URLSearchParams(location.hash.slice(1)).get('code')||'';
if(inviteCode)history.replaceState(null,'',location.pathname);

export function MobilePairing({connected}:{connected:()=>void}){
  const {ref,mobile}=useMobileLayout();
  const appearance=useAppearance();
  const label=nativeMobile?uiText('pairingInvitation'):uiText('pairingCode');
  const [code,setCode]=useState(inviteCode),[busy,setBusy]=useState(false),[error,setError]=useState('');
  return <main ref={ref} data-mobile={mobile} className="workspace-app mobile-pairing" data-theme={appearance.darkMode?'dark':'light'}>
    <form className="mobile-card settings-form" onSubmit={async e=>{
      e.preventDefault();
      if(busy||!code.trim())return;
      setBusy(true);setError('');
      try{await pairMobile(code.trim(),/iPhone/i.test(navigator.userAgent)?'iPhone':uiText('toolsBrowser'));inviteCode='';connected()}
      catch(e){setError(pairingError(e))}finally{setBusy(false)}
    }}>
      {!mobile&&<CalaWordmark/>}
      <h1><Smartphone size={19}/>{uiText('pairDevice')}</h1>
      <label className="settings-field">
        {error?<span id="pairing-error" role="alert">{error}</span>:label}
        <input required readOnly={busy} aria-label={label} aria-describedby={error?'pairing-error':undefined}
          enterKeyHint="go" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={code}
          onChange={e=>{setCode(e.target.value);setError('')}}/>
      </label>
      <SubmitButton busy={busy} progress={uiText('pairing')} disabled={!code.trim()}>{uiText('pair')}</SubmitButton>
    </form>
  </main>;
}
