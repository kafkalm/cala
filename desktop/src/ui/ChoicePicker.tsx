import React,{useId,useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Check,ChevronDown,ChevronsUpDown,Plus} from 'lucide-react';

export type ChoiceRefresh={onOpen:()=>void;loading:boolean;error:string};

function revealCurrentChoice(menu:HTMLDivElement|null) {
  if (!menu) return;
  // Base UI initially focuses the menu on a pointer open, the first item on a keyboard open.
  menu.addEventListener('focusin',event=>queueMicrotask(()=>{
    const checked=menu.querySelector<HTMLElement>('[aria-checked=true]');
    if (!checked||menu.scrollHeight<=menu.clientHeight) return;
    if (event.target instanceof HTMLElement&&event.target.matches('[role=menuitemradio]:focus-visible')) {
      checked.focus({preventScroll:true});
    }
    const row=checked.offsetHeight;
    const offset=checked.offsetTop-(menu.clientHeight-row)/2;
    menu.scrollTop=Math.round(offset/row)*row;
  }),{once:true});
}

export function ChoicePicker<T extends string>({value:controlled,defaultValue,onChange,items,label,name,disabled=false,hideLabel=false,iconOnly=false,triggerStyle,action,finalFocus,refresh}:{
  value?:T;defaultValue?:T;onChange?:(value:T)=>void;items:{value:T;label:string;triggerLabel?:string;content?:React.ReactNode;icon?:React.ReactNode;labelStyle?:React.CSSProperties}[];
  label:string;triggerStyle?:'title'|'capsule';name?:string;disabled?:boolean;hideLabel?:boolean;iconOnly?:boolean;action?:{label:string;onClick:()=>void};
  refresh?:ChoiceRefresh;
  finalFocus?:React.ComponentProps<typeof Menu.Popup>['finalFocus'];
}){
  const Chevron=triggerStyle?ChevronDown:ChevronsUpDown;
  const [internal,setInternal]=useState(defaultValue??items[0]?.value??'');
  const value=controlled??internal,id=useId(),selected=items.find(item=>item.value===value);
  return <div data-trigger-style={triggerStyle} className={hideLabel?'choice-picker':'choice-picker agent-picker'}>
    {name&&<input type="hidden" name={name} value={value}/>}
    <span id={id+'-label'} className={hideLabel?'sr-only':'agent-picker-label'}>{label}</span>
    <Menu.Root onOpenChange={open=>{if(open)refresh?.onOpen()}}><Menu.Trigger className={"agent-picker-trigger"+(iconOnly?" choice-icon-only":"")} title={iconOnly?selected?.label:undefined} disabled={disabled} aria-labelledby={id+'-label '+id+'-value'}>
      {triggerStyle!=='title'&&selected?.icon}<span className={iconOnly?'sr-only':undefined} id={id+'-value'}>{selected?.triggerLabel??selected?.content??(selected?.label||label)}</span>{!iconOnly&&<Chevron size={triggerStyle?17:14} aria-hidden="true"/>}
    </Menu.Trigger><Menu.Portal container={document.querySelector('.workspace-app, .setup-page')}><Menu.Positioner className="base-positioner" sideOffset={6} align={triggerStyle?"center":"start"}
      collisionBoundary={triggerStyle?document.querySelector('.workspace-body')??undefined:undefined} collisionPadding={triggerStyle?4:8}>
      <Menu.Popup ref={revealCurrentChoice} aria-busy={refresh?.loading} data-trigger-style={triggerStyle} className="agent-picker-menu base-popup choice-menu" aria-labelledby={id+'-label'} finalFocus={finalFocus}>
        <Menu.RadioGroup value={value} onValueChange={value=>{setInternal(value as T);onChange?.(value as T)}}>
          {items.map(item=><Menu.RadioItem closeOnClick nativeButton render={<button type="button" title={item.label}/>} key={item.value} value={item.value}>
            {item.icon}<span className="choice-menu-label" style={item.labelStyle}>{item.content??item.label}</span><span className="choice-menu-check"><Menu.RadioItemIndicator><Check size={15} aria-hidden="true"/></Menu.RadioItemIndicator></span>
          </Menu.RadioItem>)}
        </Menu.RadioGroup>
        {action&&<Menu.Item nativeButton render={<button type="button"/>} className="choice-action" onClick={action.onClick}><Plus size={16}/><span>{action.label}</span></Menu.Item>}
        {refresh?.error&&!refresh.loading&&<div className="choice-error" role="alert">{refresh.error}</div>}
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal></Menu.Root>
  </div>;
}
