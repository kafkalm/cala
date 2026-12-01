import React,{useId,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Check,ChevronsUpDown,Plus} from 'lucide-react';

export function ChoicePicker<T extends string>({value:controlled,defaultValue,onChange,items,label,name,disabled=false,hideLabel=false,action}:{
  value?:T;defaultValue?:T;onChange?:(value:T)=>void;items:{value:T;label:string;icon?:React.ReactNode}[];
  label:string;name?:string;disabled?:boolean;hideLabel?:boolean;action?:{label:string;onClick:()=>void};
}){
  const [internal,setInternal]=useState(defaultValue??items[0]?.value??'');
  const value=controlled??internal,id=useId(),selected=items.find(item=>item.value===value);
  return <div className={hideLabel?'choice-picker':'choice-picker agent-picker'}>
    {name&&<input type="hidden" name={name} value={value}/>}
    <span id={id+'-label'} className={hideLabel?'sr-only':'agent-picker-label'}>{label}</span>
    <Menu.Root><Menu.Trigger className="agent-picker-trigger" disabled={disabled} aria-labelledby={id+'-label '+id+'-value'}>
      {selected?.icon}<span id={id+'-value'}>{selected?.label||label}</span><ChevronsUpDown size={14} aria-hidden="true"/>
    </Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" sideOffset={6} align="start" collisionPadding={8}>
      <Menu.Popup className="agent-picker-menu base-popup" aria-labelledby={id+'-label'}>
        <Menu.RadioGroup value={value} onValueChange={value=>{setInternal(value as T);onChange?.(value as T)}}>
          {items.map(item=><Menu.RadioItem closeOnClick nativeButton render={<button type="button"/>} key={item.value} value={item.value}>
            {item.icon}<span>{item.label}</span><Menu.RadioItemIndicator><Check size={15}/></Menu.RadioItemIndicator>
          </Menu.RadioItem>)}
        </Menu.RadioGroup>
        {action&&<Menu.Item nativeButton render={<button type="button"/>} className="choice-action" onClick={action.onClick}><Plus size={16}/><span>{action.label}</span></Menu.Item>}
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal></Menu.Root>
  </div>;
}
