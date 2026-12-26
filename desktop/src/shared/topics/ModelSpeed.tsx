import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import type {CSSProperties} from 'react';
import {uiText} from '../../i18n';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {ServiceTier} from '../settings/modelChoices';

export function speedLabel(id?:string|null){
  if(!id||id==='default')return uiText('standardSpeed');
  if(id==='priority'||id==='fast')return 'Fast';
  return id==='ultrafast'?'Ultrafast':id;
}

export function SpeedMark({tier,decorative=false}:{tier?:string;decorative?:boolean}){
  if(!tier||tier==='default')return null;
  const label=speedLabel(tier);
  if(label===tier)return decorative?null:<span className="speed-mark">{label}</span>;
  const double=tier==='ultrafast';
  const bolt='M8.6.9 1.1 9.2q-.5.8.4.8h4l-1.7 5.1q-.1.5.4.1l7.4-8.4q.5-.8-.4-.8h-4L9 1.1q.1-.6-.4-.2Z';
  return <svg className="speed-mark" width={double?18:13} height={16} viewBox={double?'0 0 18 16':'0 0 13 16'}
    fill="currentColor" role="img" aria-hidden={decorative} aria-label={decorative?undefined:label}>
    {!decorative&&<title>{label}</title>}
    {double&&<path d="M8.6.9 1.1 9.2q-.5.8.4.8h4l-1.7 5.1q-.1.5.4.1l3.6-4.1H6.5c-1.5 0-2.1-1.5-1.2-2.6L7.5 6 9 1.1q.1-.6-.4-.2Z"/>}
    <path d={bolt} transform={double?'translate(5 0)':undefined}/>
  </svg>;
}

export function ModelSpeed({tiers,value,onChange,disabled}:{
  tiers:ServiceTier[];value:string;onChange:(id:string)=>void;disabled:boolean;
}){
  const items:ServiceTier[]=[{id:'default',name:speedLabel()},...tiers.filter(t=>t.id!=='default')];
  const index=items.findIndex(t=>t.id===value);
  const label=uiText('modelSpeed');
  const compact=items.length>3||items.some(t=>t.name.length>10);
  return <div className="model-speed">
    <span>{label}</span>
    {compact?<ChoicePicker label={label} hideLabel value={value} disabled={disabled} onChange={onChange}
      items={items.map(t=>({value:t.id,label:t.name,icon:<SpeedMark decorative tier={t.id}/>}))}/>:
      <RadioGroup className="speed-segments" aria-label={label} value={value} readOnly={disabled}
        style={{'--speed-count':items.length,'--speed-index':index} as CSSProperties}
        onValueChange={id=>onChange(id)}>
        {index>=0&&<span aria-hidden className="speed-selection"/>}
        {items.map(t=><Radio.Root className="speed-option" key={t.id} value={t.id} title={t.description}>
          <SpeedMark tier={t.id} decorative/>{t.name}
        </Radio.Root>)}
      </RadioGroup>}
  </div>;
}
