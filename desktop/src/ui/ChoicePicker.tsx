import React,{useId,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Check,ChevronsUpDown,Plus} from 'lucide-react';

export function ChoicePicker<T extends string>({value:controlled,defaultValue,onChange,items,label,name,disabled=false,hideLabel=false,iconOnly=false,action,finalFocus}:{
  value?:T;defaultValue?:T;onChange?:(value:T)=>void;items:{value:T;label:string;icon?:React.ReactNode}[];
  label:string;name?:string;disabled?:boolean;hideLabel?:boolean;iconOnly?:boolean;action?:{label:string;onClick:()=>void};
  finalFocus?:React.ComponentProps<typeof Menu.Popup>['finalFocus'];
}){
  const [internal,setInternal]=useState(defaultValue??items[0]?.value??'');
  const value=controlled??internal,id=useId(),selected=items.find(item=>item.value===value);
  return <div className={hideLabel?'choice-picker':'choice-picker agent-picker'}>
    {name&&<input type="hidden" name={name} value={value}/>}
    <span id={id+'-label'} className={hideLabel?'sr-only':'agent-picker-label'}>{label}</span>
    <Menu.Root><Menu.Trigger className={"agent-picker-trigger"+(iconOnly?" choice-icon-only":"")} title={iconOnly?selected?.label:undefined} disabled={disabled} aria-labelledby={id+'-label '+id+'-value'}>
      {selected?.icon}<span className={iconOnly?'sr-only':undefined} id={id+'-value'}>{selected?.label||label}</span>{!iconOnly&&<ChevronsUpDown size={14} aria-hidden="true"/>}
    </Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app, .setup-page')}><Menu.Positioner className="base-positioner" sideOffset={6} align="start" collisionPadding={8}>
      <Menu.Popup className="agent-picker-menu base-popup choice-menu" aria-labelledby={id+'-label'} finalFocus={finalFocus}>
        <Menu.RadioGroup value={value} onValueChange={value=>{setInternal(value as T);onChange?.(value as T)}}>
          {items.map(item=><Menu.RadioItem closeOnClick nativeButton render={<button type="button"/>} key={item.value} value={item.value}>
            {item.icon}<span className="choice-menu-label">{item.label}</span><span className="choice-menu-check"><Menu.RadioItemIndicator><Check size={15} aria-hidden="true"/></Menu.RadioItemIndicator></span>
          </Menu.RadioItem>)}
        </Menu.RadioGroup>
        {action&&<Menu.Item nativeButton render={<button type="button"/>} className="choice-action" onClick={action.onClick}><Plus size={16}/><span>{action.label}</span></Menu.Item>}
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal></Menu.Root>
  </div>;
}
