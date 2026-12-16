import React,{useState} from 'react';
import {Smartphone} from 'lucide-react';
import {uiText} from '../../i18n';
import {useMobileLayout} from './MobileWorkspace';
import {CalaWordmark} from '../../ui/CalaWordmark';
import {SubmitButton} from '../../ui/SubmitButton';
import {pairingError} from '../settings/RemoteConnect';
import {pairMobile} from '../../api/mobileHost';
import {useAppearance} from '../../useAppearance';
import {PhonePairing} from './onboarding/PhonePairing';

let inviteCode=new URLSearchParams(location.hash.slice(1)).get('code')||'';
if(inviteCode)history.replaceState(null,'',location.pathname);

export function MobilePairing({connected}:{connected:(animate?:boolean)=>void}){
  const {ref,mobile}=useMobileLayout();
  const appearance=useAppearance();
  const label=uiText('pairingCode');
  const [code,setCode]=useState(inviteCode),[busy,setBusy]=useState(false),[error,setError]=useState('');
  const intro=mobile&&!inviteCode;
  async function pair(value:string){
    await pairMobile(value,/iPhone/i.test(navigator.userAgent)?'iPhone':uiText('toolsBrowser'));
    inviteCode='';
  }
  return <main ref={ref} data-mobile={mobile} className={'workspace-app '+(intro?'mobile-intro':'mobile-pairing')} data-theme={appearance.darkMode?'dark':'light'}>
    {intro?<PhonePairing container={ref} pair={pair} connected={connected}/>:
    <form className="mobile-card settings-form" onSubmit={async e=>{
      e.preventDefault();
      if(busy||!code.trim())return;
      setBusy(true);setError('');
      try{await pair(code.trim());connected()}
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
    </form>}
  </main>;
}
