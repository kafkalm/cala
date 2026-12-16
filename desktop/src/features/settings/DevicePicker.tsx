import React,{useEffect,useState} from 'react';
import {Monitor} from 'lucide-react';
import {mobileDeviceToken} from '../../api/mobileHost';
import {uiText} from '../../i18n';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {WorkspaceApi} from '../topics/AgentPicker';

type Peer={host_id:string;name:string;state:string};

export function useDevicePicker(api:WorkspaceApi,hostId:string,onChange:(id:string)=>void){
  const [peers,setPeers]=useState<Peer[]>([]),[peerError,setPeerError]=useState('');
  const directOnly=!!mobileDeviceToken();
  useEffect(()=>{
    if(directOnly)return;
    let active=true;
    const read=()=>api<{peers:Peer[]}>('peers').then(({peers})=>{
      if(active){setPeers(peers);setPeerError('')}
    }).catch(e=>{if(active)setPeerError(String(e))});
    void read();
    const timer=setInterval(read,15000);
    return ()=>{active=false;clearInterval(timer)};
  },[api,directOnly]);
  const online=!hostId||peers.some(p=>p.host_id===hostId&&p.state==='online');
  const picker=!directOnly&&<ChoicePicker label={uiText('executionDevice')} hideLabel value={hostId} onChange={onChange}
    items={[{value:'',label:uiText('thisDevice'),icon:<Monitor size={16}/>},
      ...peers.map(p=>({value:p.host_id,label:p.name+(p.state==='online'?'':uiText('offline')),icon:<Monitor size={16}/>}))]}/>;
  return {online,peerError,picker};
}
