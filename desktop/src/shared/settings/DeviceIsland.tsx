import {useId} from 'react';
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
export function DeviceGlyph({kind='generic',model}:{kind?:DeviceInfo['kind']|'phone';model?:string|null}){
 const id=useId(),paint=(name:string)=>`url(#${id}-${name})`;
 const studio=/mac\s?studio/i.test(model||'');
 const compact=kind==='mini'||studio;
 return <g strokeLinejoin="round" strokeLinecap="round">
  <defs>
   <linearGradient id={`${id}-metal`} x1="0" y1="0" x2="1" y2="0"><stop stopColor="#9ca2ab"/><stop offset=".15" stopColor="#e4e7eb"/><stop offset=".5" stopColor="#c8cdd3"/><stop offset=".85" stopColor="#e1e5e9"/><stop offset="1" stopColor="#9ca3ad"/></linearGradient>
   <linearGradient id={`${id}-top`} x2=".3" y2="1"><stop stopColor="#f5f6f8"/><stop offset="1" stopColor="#c6ccd4"/></linearGradient>
   <linearGradient id={`${id}-dark`} x2=".8" y2="1"><stop stopColor="#59616d"/><stop offset="1" stopColor="#252b35"/></linearGradient>
   <linearGradient id={`${id}-screen`} x2="1" y2="1"><stop stopColor="#d1e3f2"/><stop offset=".5" stopColor="#aebcde"/><stop offset="1" stopColor="#777fa7"/></linearGradient>
   <radialGradient id={`${id}-shadow`}><stop stopColor="#202735" stopOpacity=".2"/><stop offset="1" stopColor="#202735" stopOpacity="0"/></radialGradient>
  </defs>
  <ellipse cx="80" cy="104" rx={kind==='phone'?24:51} ry="7" fill={paint('shadow')}/>
  {kind==='phone'?<>
   <rect x="58" y="15" width="44" height="89" rx="10" fill={paint('dark')} stroke={paint('metal')} strokeWidth="2"/>
   <rect x="61" y="18" width="38" height="83" rx="7" fill={paint('screen')}/>
   <path d="M61 80L99 42V94Q99 101 92 101H68Q61 101 61 94Z" fill="#dce2f8" opacity=".3"/>
   <rect x="73" y="20" width="14" height="4" rx="2" fill="#252b35"/>
   <path d="M73 98H87" stroke="white" strokeWidth="1.5"/>
  </>:compact?<>
   <path d="M47 96H113L109 102Q80 107 51 102Z" fill="#32363d"/>
   <path d={studio?'M35 52H125V92Q125 101 113 101H47Q35 101 35 92Z':'M39 68H121V91Q121 100 110 100H50Q39 100 39 91Z'} fill={paint('metal')} stroke="#a6adb7" strokeWidth=".6"/>
   <path d={studio?'M35 52L43 34Q45 30 54 30H106Q115 30 117 34L125 52Q125 59 113 59H47Q35 59 35 52Z':'M39 68L46 48Q48 43 57 43H103Q112 43 114 48L121 68Q121 74 110 74H50Q39 74 39 68Z'} fill={paint('top')} stroke="#e4e8ed" strokeWidth=".7"/>
   <g transform={`translate(80 ${studio?44:58}) scale(.55 .32)`} fill="#555b64">
    <path d="M1-10C1-15 5-19 10-19C10-14 6-10 1-10Z"/>
    <path d="M0-7C-5-11-13-10-16-4C-21 5-14 19-8 21C-5 22-3 19 0 19C4 19 6 22 9 20C13 18 16 13 17 9C9 6 8-3 15-7C11-12 5-10 0-7Z"/>
   </g>
   <path d={studio?'M39 56Q80 62 121 56':'M43 72Q80 77 117 72'} fill="none" stroke="#f6f8fa" strokeOpacity=".8" strokeWidth=".6"/>
   <g fill="#252b31" stroke="#8e949e" strokeWidth=".6"><rect x="53" y={studio?84:85} width="8" height="3.4" rx="1.7"/><rect x="66" y={studio?84:85} width="8" height="3.4" rx="1.7"/>
   {studio?<rect x="88" y="84.5" width="17" height="2.4" rx="1"/>:<circle cx="102" cy="86.7" r="2.5"/>}</g>
   <circle cx={studio?114:91} cy="86.6" r=".9" fill="#fff"/>
  </>:kind==='laptop'?<>
   <rect x="39" y="32" width="82" height="53" rx="4" fill="#303640" stroke="#a5acb7" strokeWidth="1"/>
   <rect x="42" y="35" width="76" height="46" rx="1.5" fill={paint('screen')}/>
   <path d="M42 79L118 42V81H42Z" fill="#dce2f8" opacity=".28"/>
   <path d="M75 35H85V38H75Z" fill="#303640"/>
   <path d="M39 85H121L132 99Q133 103 125 104H35Q27 103 28 99Z" fill={paint('metal')} stroke="#9aa2ad" strokeWidth=".7"/>
   <path d="M44 87H116L123 96H37Z" fill="#515865"/>
   {[0,1,2].map(row=><g key={row} stroke="#b5bbc5" strokeWidth=".55">{[0,1,2,3,4,5,6,7,8,9,10].map(col=><path key={col} d={`M${45+col*6.4-row*1.3} ${89+row*2.3}h4.6`}/>)}</g>)}
   <path d="M68 97H92L94 101H66Z" fill="#c5cbd4" stroke="#9ca5b2" strokeWidth=".5"/><path d="M31 102H129" stroke="#eef0f4" strokeWidth=".6"/>
  </>:kind==='server'?<>
   <path d="M32 62L42 43H119L129 62Z" fill={paint('dark')} stroke="#606976" strokeWidth=".6"/>
   {Array.from({length:12},(_,i)=><path key={i} d={`M${47+i*5.7} 48l-4 10`} stroke="#252c36" strokeWidth="1"/>)}
   <rect x="30" y="61" width="100" height="39" rx="3" fill={paint('dark')} stroke="#727b88" strokeWidth=".7"/>
   {[65,81].map(y=><g key={y}><rect x="38" y={y} width="80" height="13" rx="1.5" fill="#202732" stroke="#6d7684" strokeWidth=".6"/>{[0,1,2,3,4,5,6,7,8].map(i=><path key={i} d={`M${42+i*6.4} ${y+4}v5`} stroke="#586170" strokeWidth="1.2"/>)}<rect x="105" y={y+3} width="8" height="7" rx="1" fill="#48515e"/><circle cx="123" cy={y+6} r="1.3" fill="#6abfa7"/></g>)}
   {[34,126].map(x=><g key={x} fill="#b7bec9"><circle cx={x} cy="65" r="1"/><circle cx={x} cy="96" r="1"/></g>)}
  </>:<>
   <path d="M72 87V99H94V102H61V99H76V87Z" fill={paint('metal')}/>
   <rect x="35" y="38" width="83" height="50" rx="3" fill="#303640" stroke="#8e98a6" strokeWidth=".7"/><rect x="38" y="41" width="77" height="43" rx="1" fill={paint('screen')}/><path d="M38 81L115 49V84H38Z" fill="#e0e6ff" opacity=".22"/>
   {kind==='desktop'&&<><path d="M112 52L120 45H139L133 52Z" fill="#6c7480"/><path d="M133 52L139 45V95L133 103Z" fill="#272d37"/><rect x="109" y="52" width="24" height="51" rx="2" fill={paint('dark')} stroke="#707a88" strokeWidth=".6"/><rect x="113" y="57" width="16" height="3" rx=".5" fill="#252c35"/><circle cx="121" cy="67" r="2" fill="none" stroke="#acb3bd" strokeWidth=".8"/><path d="M121 64.5v2.5" stroke="#d4d9e0" strokeWidth=".7"/>{[80,83,86,89,92,95].map(y=><path key={y} d={`M114 ${y}H128`} stroke="#222a34" strokeWidth="1"/>)}<rect x="116" y="73" width="3" height="1.5" fill="#8aaac8"/><rect x="123" y="73" width="3" height="1.5" fill="#8aaac8"/></>}
  </>}
 </g>;
}
export function DeviceIllustration({info}:{info?:DeviceInfo}){
 return <svg className="device-island-art" viewBox="0 0 160 126" aria-hidden="true"><DeviceGlyph kind={info?.kind} model={info?.model}/></svg>;
}
