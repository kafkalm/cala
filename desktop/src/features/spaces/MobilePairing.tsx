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
  const appearance=useAppearance(),zh=appearance.locale==='zh-CN';
  const [code,setCode]=useState(inviteCode),[busy,setBusy]=useState(false),[error,setError]=useState('');
  return <main ref={ref} data-mobile={mobile} className="workspace-app mobile-pairing" data-theme={appearance.darkMode?'dark':'light'}>
    <form className="mobile-card settings-form" onSubmit={async e=>{
      e.preventDefault();setBusy(true);setError('');
      try{await pairMobile(code.trim(),/iPhone/i.test(navigator.userAgent)?'iPhone':'Browser');inviteCode='';connected()}
      catch(e){setError(String(e))}finally{setBusy(false)}
    }}>
      {!mobile&&<CalaWordmark/>}
      <h1><Smartphone size={19}/>{zh?'配对设备':'Pair device'}</h1>
      <label className="settings-field">{nativeMobile?(zh?'配对邀请':'Pairing invitation'):(zh?'配对码':'Pairing code')}
        <input required enterKeyHint="go" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={code} onChange={e=>setCode(e.target.value)}/>
      </label>
      {error&&<p role="alert">{error}</p>}
      <button className="settings-button settings-primary" disabled={busy||!code.trim()}>{busy?(zh?'正在配对…':'Pairing…'):(zh?'配对':'Pair')}</button>
    </form>
  </main>;
}
