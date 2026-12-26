import ipad from '@assets/shared/devices/ipad.svg';
import duo from '@assets/shared/devices/duo.svg';
import android from '@assets/shared/devices/android.svg';
import desktop from '@assets/shared/devices/desktop.svg';
import generic from '@assets/shared/devices/generic.svg';
import laptop from '@assets/shared/devices/laptop.svg';
import mini from '@assets/shared/devices/mini.svg';
import phone from '@assets/shared/devices/phone.svg';
import server from '@assets/shared/devices/server.svg';
import studio from '@assets/shared/devices/studio.svg';

export type DeviceInfo={platform:string;kind:'laptop'|'mini'|'desktop'|'server'|'generic';model?:string|null};
export function deviceModel(info?:DeviceInfo){return info?.model||({macos:'Mac',windows:'Windows',linux:'Linux'}[info?.platform||'']||'')}
// Tail to head, in SVG pixels at the map's actual display size.
const fiberDots = [
 {x:-20.5,r:.85,color:'#4071da',opacity:.58},
 {x:-15.5,r:1.1,color:'#438fe1',opacity:.72},
 {x:-10.5,r:1.4,color:'#36add0',opacity:.85},
 {x:-5.5,r:1.75,color:'#1fb5be',opacity:.95},
 {x:0,r:2.15,color:'#11a9ae',opacity:1},
];
export function FiberDots(){
 return <>{fiberDots.map(dot=><circle key={dot.x} cx={dot.x} r={dot.r} fill={dot.color} opacity={dot.opacity}/>)}</>;
}

const devices={android,duo,ipad,desktop,generic,laptop,mini,phone,server,studio};
export function DeviceGlyph({kind='generic',model}:{kind?:keyof typeof devices;model?:string|null}){
 const image=/mac\s?studio/i.test(model||'')?devices.studio:devices[kind];
 return <image href={image} width="160" height="126"/>;
}
export function DeviceIllustration({info,fallback}:{info?:DeviceInfo;fallback?:keyof typeof devices}){
 return <svg className="device-island-art" viewBox="0 0 160 126" aria-hidden="true"><DeviceGlyph kind={info?.kind??fallback} model={info?.model}/></svg>;
}
