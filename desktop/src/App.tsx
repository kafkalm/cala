import React,{useEffect,useState} from 'react';
import {SpaceWorkspace} from './features/spaces/SpaceWorkspace';
import {MobilePairing} from './features/spaces/MobilePairing';
import {mobileDeviceToken,mobileHost,mobileHostPage} from './api/mobileHost';

if(mobileHostPage)window.calaSpaces=mobileHost;

export default function App() {
  const [connected,setConnected]=useState(()=>!mobileHostPage||Boolean(mobileDeviceToken()));
  useEffect(()=>{
    if(!mobileHostPage)return;
    const unpaired=()=>setConnected(false);
    window.addEventListener('cala:mobile-unpaired',unpaired);
    return ()=>window.removeEventListener('cala:mobile-unpaired',unpaired);
  },[]);
  return connected?<SpaceWorkspace/>:<MobilePairing connected={()=>setConnected(true)}/>;
}
