import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {DeviceIllustration,deviceModel,type DeviceInfo} from './DeviceIsland';
export type MapPeer={host_id:string;device_id?:string;name:string;state:string;outgoing:boolean;grants:string[]};
function permissionLabel(peer:MapPeer){
 if(peer.outgoing && peer.grants.length)return uiText('mutualControl');
 if(peer.outgoing)return uiText('youCanControlThisDevice');
 return uiText('canControlThisComputer');
}
type Point={x:number;y:number};
// Tail to head, in SVG pixels at the map's actual display size.
const fiberDots = [
 {x:-20.5,r:.85,color:'#4071da',opacity:.58},
 {x:-15.5,r:1.1,color:'#438fe1',opacity:.72},
 {x:-10.5,r:1.4,color:'#36add0',opacity:.85},
 {x:-5.5,r:1.75,color:'#1fb5be',opacity:.95},
 {x:0,r:2.15,color:'#11a9ae',opacity:1},
];
function DeviceRoute({origin,peer,compact}:{origin:Point;peer:Point&MapPeer;compact:boolean}){
 const side=peer.x<origin.x?-1:1;
 const start={x:origin.x+(compact?side:1)*36,y:origin.y};
 const end={x:peer.x-(compact?0:36),y:peer.y-(compact?34:0)};
 const reach=(end.x-start.x)*.42;
 const lift=Math.max(0,12-Math.abs(end.y-start.y)*.4);
 const a=compact?{x:start.x+side*48,y:start.y+12}:{x:start.x+reach,y:start.y-lift};
 const b=compact?{x:end.x,y:end.y-56}:{x:end.x-reach,y:end.y-lift};
 const curve=`M${start.x} ${start.y} C${a.x} ${a.y},${b.x} ${b.y},${end.x} ${end.y}`;
 function pulse(incoming:boolean){
  const mutual=peer.outgoing && peer.grants.length>0;
  const style:React.CSSProperties={
   offsetPath:`path("${curve}")`,
   offsetDistance:mutual?(incoming?'33%':'67%'):'50%',
   animationDirection:incoming?'reverse':'normal',
   animationDelay:incoming?'-2.9s':'-.95s',
  };
  return <g className="route-pulse" data-direction={incoming?'incoming':'outgoing'} style={style}>
   <g transform={incoming?'scale(-1 1)':undefined}>
    {fiberDots.map(dot=><circle key={dot.x} cx={dot.x} r={dot.r} fill={dot.color} opacity={dot.opacity}/>)}
   </g>
  </g>;
 }
 return <g data-state={peer.state}>
  <path d={curve} className="ocean-route"/>
  {peer.grants.length>0 && pulse(true)}
  {peer.outgoing && pulse(false)}
 </g>;
}
export function DeviceMap({api,peers,selected,select,disabled}:{api:WorkspaceApi;peers:MapPeer[];selected:string;select:(id:string)=>void;disabled:boolean;}){
 const container=useRef<HTMLDivElement>(null),[width,setWidth]=useState(640),[info,setInfo]=useState<Record<string,DeviceInfo|undefined>>({});
 const known=useRef(new Set<string>()),mounted=useRef(true);
 useEffect(()=>{mounted.current=true;return()=>{mounted.current=false}},[]);
 const online=peers.filter(p=>p.state==='online').map(p=>p.host_id).sort().join(',');
 useEffect(()=>{const node=container.current;if(!node)return;const observer=new ResizeObserver(([entry])=>setWidth(entry.contentRect.width));observer.observe(node);return()=>observer.disconnect()},[]);
 useEffect(()=>{for(const hostId of ['',...online.split(',').filter(Boolean)]){if(known.current.has(hostId))continue;known.current.add(hostId);void api<DeviceInfo>('deviceInfo',{hostId}).then(data=>{if(mounted.current)setInfo(rows=>({...rows,[hostId]:data}))}).catch(()=>{})}},[api,online]);
 const compact=width<480,columns=compact?Math.min(2,Math.max(1,peers.length)):width>620&&peers.length>2?2:1,rows=Math.ceil(peers.length/columns);
 const height=compact?Math.max(320,178+rows*172):Math.max(304,rows*152+32);
 const origin={x:compact?width/2:width*.2,y:compact?75:height/2-25};
 const destinations=peers.map((peer,index)=>{return {...peer,x:compact?width*(columns===2?(index%2===0?.25:.75):.5):width*(columns===2?(index%2===0?.57:.84):.76),y:compact?223+Math.floor(index/columns)*172:(Math.floor(index/columns)+.5)*(height-24)/Math.max(1,rows)-12+(columns===2&&index%2?18:0)}});
 function state(value:string){return value==='online'?uiText('connected'):value==='offline'?uiText('offlineLabel'):value==='unauthorized'?uiText('pairAgain'):uiText('connecting')}
 return <div ref={container} className="device-map ocean-map" role="group" aria-label={uiText('deviceConnections')}>
  <div className="ocean-background" aria-hidden="true">{[0,1].map(layer=><svg key={layer} className={'ocean-wave ocean-wave-'+layer} viewBox="0 0 1200 400" preserveAspectRatio="none"><path className="ocean-waterline" d="M0 70Q150 8 300 70T600 70T900 70T1200 70M0 88Q150 26 300 88T600 88T900 88T1200 88M0 304Q150 248 300 304T600 304T900 304T1200 304"/><path className="ocean-waterwash" d="M0 304Q150 248 300 304T600 304T900 304T1200 304V400H0Z"/></svg>)}</div>
  <div className="ocean-scroll"><div className="ocean-scene" style={{height}}>
   <svg className="ocean-routes" width={width} height={height} aria-hidden="true">{destinations.map(peer=><DeviceRoute key={peer.host_id} origin={origin} peer={peer} compact={compact}/>)}</svg>
   <button type="button" className="device-node island-node" style={peers.length?{left:origin.x,top:origin.y-62}:{left:'50%',top:'50%',translate:'0 -50%'}} aria-pressed={!selected} disabled={disabled} onClick={()=>select('')}><DeviceIllustration info={info['']}/><strong>{uiText('thisDevice')}</strong><small>{deviceModel(info[''])||'Cala'}</small></button>
   {destinations.map(peer=><div className="device-map-branch island-destination" data-state={peer.state} key={peer.host_id} style={{left:peer.x,top:peer.y-62}}><button type="button" className="device-node island-node" aria-description={permissionLabel(peer)} aria-pressed={selected===peer.host_id} disabled={disabled} onClick={()=>select(peer.host_id)}><DeviceIllustration info={info[peer.host_id]}/><strong>{peer.name}</strong>{peer.outgoing&&<small><i className="device-state-dot" aria-hidden="true"/>{state(peer.state)}{deviceModel(info[peer.host_id])&&<span> · {deviceModel(info[peer.host_id])}</span>}</small>}</button></div>)}
  </div></div>
 </div>;
}
