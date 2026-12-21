import {Menu} from '@base-ui/react/menu';
import {Check,ChevronUp,Languages} from 'lucide-react';
import type {Appearance} from '../useAppearance';
import cn from '@assets/shared/flags/cn.svg';
import es from '@assets/shared/flags/es.svg';
import fr from '@assets/shared/flags/fr.svg';
import jp from '@assets/shared/flags/jp.svg';
import kr from '@assets/shared/flags/kr.svg';
import us from '@assets/shared/flags/us.svg';
import WorldLand from '@assets/shared/maps/world.inline.svg';
import type {Locale} from '../i18n';

export const languageOptions:{value:Locale;label:string;flag?:string;point?:[number,number];labelPoint:[number,number]}[]=[
 {value:'en',label:'English',flag:us,point:[164,124],labelPoint:[78,76]},
 {value:'fr',label:'Français',flag:fr,point:[344,108],labelPoint:[297,52]},
 {value:'es',label:'Español',flag:es,point:[334,121],labelPoint:[255,177]},
 {value:'ko',label:'한국어',flag:kr,point:[566,127],labelPoint:[512,54]},
 {value:'ja',label:'日本語',flag:jp,point:[585,127],labelPoint:[548,107]},
 {value:'zh-CN',label:'简体中文',flag:cn,point:[536,137],labelPoint:[477,199]},
 {value:'zh-TW',label:'繁體中文',labelPoint:[477,231]},
];

export function LanguageMap({appearance}:{appearance:Appearance}){
 const {locale,selectedLocale,setLocale,t,darkMode}=appearance;
 const active=languageOptions.find(l=>l.value===locale)!;
 return <Menu.Root>
  <Menu.Trigger className="language-map-trigger" aria-label={t('language')}>
   {selectedLocale&&active.flag
    ?<img className="language-map-flag" src={active.flag} alt="" width="20" height="15"/>
    :<Languages size={16} aria-hidden="true"/>}
   <span lang={locale}>{active.label}</span><ChevronUp size={12} aria-hidden="true"/>
  </Menu.Trigger>
  <Menu.Portal container={document.querySelector('.setup-page, .workspace-app')}>
   <Menu.Positioner className="language-map-positioner" side="top" align="start" sideOffset={14} collisionPadding={20}>
    <Menu.Popup className="language-map-popup" data-theme={darkMode?'dark':'light'} aria-label={t('language')}>
     <svg className="language-map-land" viewBox="0 0 680 370" aria-hidden="true">
      <WorldLand/>
      {languageOptions.map(l=>l.point&&<g key={l.value} data-selected={l.value===locale||undefined}>
       <path className="language-map-line" d={`M${l.point.join(',')} L${l.labelPoint[0]+12},${l.labelPoint[1]+16}`}/>
       <circle className="language-map-dot" cx={l.point[0]} cy={l.point[1]} r="3"/>
      </g>)}
     </svg>
     <Menu.RadioGroup value={locale} onValueChange={value=>setLocale(value as Locale)}>
      {languageOptions.map(l=><Menu.RadioItem key={l.value} value={l.value} closeOnClick nativeButton render={<button type="button"/>}
       className="language-map-option" lang={l.value} style={{left:`${l.labelPoint[0]/680*100}%`,top:l.value==='zh-TW'?`calc(${199/370*100}% + 32px)`:`${l.labelPoint[1]/370*100}%`}}>
       {l.flag?<img className="language-map-flag" src={l.flag} alt="" width="20" height="15"/>:<span aria-hidden="true" style={{width:20,flexShrink:0}}/>}<span>{l.label}</span>
       <span className="language-map-check"><Menu.RadioItemIndicator><Check size={12} aria-hidden="true"/></Menu.RadioItemIndicator></span>
      </Menu.RadioItem>)}
     </Menu.RadioGroup>
    </Menu.Popup>
   </Menu.Positioner>
  </Menu.Portal>
 </Menu.Root>;
}
