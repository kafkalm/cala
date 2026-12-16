import React,{useEffect,useState} from 'react';
import {Setup} from './features/setup/Setup';
import {setupStatus,type SetupStatus} from './api/setup';
import {SpaceWorkspace} from './features/spaces/SpaceWorkspace';
import {MobilePairing} from './features/spaces/MobilePairing';
import {mobileDeviceToken,mobileHost,mobileHostPage} from './api/mobileHost';

const needsConnection=!window.calaSpaces;
if(needsConnection)window.calaSpaces=mobileHost;
// Setup configures a desktop workspace. Paired mobile clients open the workspace directly.
const mobileBrowser=/Mobi|Android|iPad/i.test(navigator.userAgent)
  || (navigator.platform==='MacIntel'&&navigator.maxTouchPoints>1)
  || new URLSearchParams(location.search).get('layout')==='mobile';
const desktopSetup=!mobileHostPage&&(!needsConnection||!mobileBrowser);

export default function App() {
  const [setup,setSetup]=useState<SetupStatus|null>(null);
  const [connected,setConnected]=useState<boolean|'opening'>(()=>!needsConnection||Boolean(mobileDeviceToken()));
  const [checking,setChecking]=useState(connected&&desktopSetup);
  const [error,setError]=useState('');
  useEffect(()=>{
    if(!connected||!desktopSetup){setChecking(false);return;}
    let active=true;
    const open=()=>{void setupStatus().then(s=>{if(active)setSetup(s)}).catch(e=>{if(active)setError(String(e))})};
    setChecking(true);setError('');
    void setupStatus().then(s=>{if(active&&(!s.complete||location.hash==='#setup'))setSetup(s)}).catch(e=>{if(active)setError(String(e))}).finally(()=>{if(active)setChecking(false)});
    window.addEventListener('cala-open-setup',open);return()=>{active=false;window.removeEventListener('cala-open-setup',open)};
  },[connected]);
  useEffect(()=>{
    if(!needsConnection)return;
    const unpaired=()=>setConnected(false);
    window.addEventListener('cala:mobile-unpaired',unpaired);
    return ()=>window.removeEventListener('cala:mobile-unpaired',unpaired);
  },[]);
  // Load the workspace behind the phone's confirmation instead of flashing a second spinner.
  useEffect(()=>{
    if(connected!=='opening')return;
    const timer=setTimeout(()=>setConnected(true),670);
    return ()=>clearTimeout(timer);
  },[connected]);
  const pairing=connected!==true&&<MobilePairing connected={animate=>setConnected(animate&&!desktopSetup?'opening':true)}/>;
  if(!connected)return pairing;
  if(error)return <main className="setup-page"><p role="alert">{error}</p><button onClick={()=>location.reload()}>↻</button></main>;
  if(checking)return <div className="setup-page" role="status">Cala</div>;
  if(setup)return <Setup initial={setup} complete={()=>{setSetup(null);if(location.hash==='#setup')history.replaceState(null,'',location.pathname+location.search)}}/>;
  return <>{pairing}<SpaceWorkspace/></>;
}
