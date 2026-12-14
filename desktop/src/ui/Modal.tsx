import React,{useRef} from 'react';
import {Dialog} from '@base-ui/react/dialog';

export function Modal({children,onClose,className,...props}:React.HTMLAttributes<HTMLDivElement>&{
  onClose:()=>void;
  finalFocus?:React.ComponentProps<typeof Dialog.Popup>['finalFocus'];
}){
  const popup=useRef<HTMLDivElement>(null);
  return <Dialog.Root open onOpenChange={open=>{if(!open)onClose()}}>
    <Dialog.Portal container={document.querySelector('.workspace-app,.setup-page')}>
      <Dialog.Backdrop className="base-dialog-backdrop"/>
      <Dialog.Popup {...props} ref={popup} className={'base-dialog '+(className||'')} aria-describedby={undefined}
        initialFocus={()=>popup.current?.querySelector<HTMLElement>('[autofocus],input:not([hidden]):not([type=hidden]),textarea')||true}>
        {children}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
