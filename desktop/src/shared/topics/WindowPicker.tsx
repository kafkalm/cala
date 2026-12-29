import {Popover} from '@base-ui/react/popover';
import {Check,ChevronsUpDown,CornerDownLeft} from 'lucide-react';
import {useState} from 'react';
import {uiText} from '../../i18n';
import {availableWindow,customWindow,windowChoices,type ModelEntry} from '../settings/modelChoices';

const size=(tokens:number)=>tokens/1000+'k';

export function WindowPicker({model,effort,tier,value,disabled,onChange}:{
  model?:ModelEntry;effort?:string;tier?:string;value?:number|null;disabled:boolean;onChange:(value:number|null)=>void;
}){
  const [open,setOpen]=useState(false),[input,setInput]=useState('');
  const options=availableWindow(model,effort,tier);
  if(!options&&!value)return null;
  const {standard,presets}=windowChoices(options);
  const custom=value&&value!==standard&&!presets.includes(value);
  const tokens=options&&customWindow(input,options);
  const usable=value&&options&&options.auto_tokens
    ?value<options.raw?Math.floor(value*options.percent/100):options.auto_tokens
    :undefined;
  const label=uiText('contextWindow');
  function choose(next:number|null){
    setOpen(false);
    if(next!==(value??null))onChange(next);
  }
  function item(next:number|null,name:string,amount?:number){
    const selected=next===(value??null);
    return <button type="button" key={next??'auto'} aria-pressed={selected} disabled={disabled} onClick={()=>choose(next)}>
      <span>{name}</span>{amount&&<small>{size(amount)}</small>}<Check size={15} aria-hidden style={{visibility:selected?'visible':'hidden'}}/>
    </button>;
  }
  return <div className="model-window">
    <Popover.Root open={open} onOpenChange={next=>{if(next)setInput(custom?String(value!/1000):'');setOpen(next)}}>
      <Popover.Trigger disabled={disabled}>
        <span>{label}</span>
        <bdi>{value?size(value):'Auto'}</bdi>
        {value?usable&&usable!==value&&<small>· {uiText('usableWindow',{tokens:size(usable)})}</small>
          :options?.auto_tokens&&<small>· {size(options.auto_tokens)}</small>}
        <ChevronsUpDown size={15}/>
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app, .setup-page')}>
        <Popover.Positioner className="base-positioner" side="top" align="end" sideOffset={5} collisionPadding={12}>
          <Popover.Popup className="agent-picker-menu window-menu base-popup" aria-label={label} initialFocus={type=>type==='keyboard'}>
            {item(null,'Auto',options?.auto_tokens)}
            {standard&&item(standard,'Codex '+uiText('standardSpeed'),standard)}
            {!!presets.length&&<hr/>}
            {presets.map(n=>item(n,size(n)))}
            {options&&<>
              <hr/>
              <div className="window-custom">
                <label>
                  <span>{uiText('customRange')}</span>
                  <input inputMode="decimal" value={input} aria-invalid={!!input&&!tokens} placeholder={'< '+options.raw/1000}
                    onChange={e=>setInput(e.target.value)}
                    onKeyDown={e=>{
                      if(e.key!=='Enter'||e.nativeEvent.isComposing)return;
                      e.preventDefault();e.stopPropagation();
                      if(tokens&&!disabled)choose(tokens);
                    }}/>
                  k
                </label>
                <button type="button" aria-label={uiText('applyRange')} disabled={!tokens||disabled}
                  onClick={()=>tokens&&choose(tokens)}>{custom&&tokens===value?<Check size={15}/>:<CornerDownLeft size={15}/>}</button>
              </div>
            </>}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  </div>;
}
