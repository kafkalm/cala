import React,{useRef,useState} from 'react';
import {Dialog} from '@base-ui/react/dialog';
import {Minus,Plus,X} from 'lucide-react';
import {uiText} from '../../i18n';

export type ChatImage={src:string;name:string;trigger:Element|null};

export function SessionImageDialog({image,closed}:{image:ChatImage;closed:()=>void}){
  const viewport=useRef<HTMLDivElement>(null);
  const [zoom,setZoom]=useState(100);
  const [size,setSize]=useState<{width:number;ratio:number}>();
  const [failed,setFailed]=useState(false);

  function scale(next:number){
    const el=viewport.current;
    if(!el)return;
    const x=(el.scrollLeft+el.clientWidth/2)/el.scrollWidth;
    const y=(el.scrollTop+el.clientHeight/2)/el.scrollHeight;
    setZoom(next);
    requestAnimationFrame(()=>{
      el.scrollTo(el.scrollWidth*x-el.clientWidth/2,el.scrollHeight*y-el.clientHeight/2);
    });
  }

  return <PictureDialog image={image} closed={closed} ready={!!size} zoom={zoom} max={300}
    scale={scale} reset={()=>scale(100)}>
        {failed?<p role="alert">{uiText('imageUnavailable')}</p>:
          <div ref={viewport} className="picture-viewport" aria-busy={!size}
            tabIndex={zoom>100?0:-1} style={size?{aspectRatio:size.ratio,'--picture-width':size.width+'px','--picture-ratio':size.ratio} as React.CSSProperties:undefined}>
            <img src={image.src} alt={image.name} draggable={false} style={{width:zoom+'%'}}
              onLoad={e=>{const {naturalWidth:w,naturalHeight:h}=e.currentTarget;setSize({width:w,ratio:w/h})}}
              onError={()=>setFailed(true)}/>
          </div>}
  </PictureDialog>
}

export function PictureDialog({image,closed,ready,zoom,max,scale,reset,onKeyDown,children}:{
  image:Pick<ChatImage,'name'|'trigger'>;closed:()=>void;ready:boolean;zoom:number;max:number;
  scale:(zoom:number)=>void;reset:()=>void;onKeyDown?:React.KeyboardEventHandler;children:React.ReactNode;
}){
  const close=useRef<HTMLButtonElement>(null);
  return <Dialog.Root defaultOpen onOpenChangeComplete={open=>{if(!open)closed()}}>
    <Dialog.Portal container={document.querySelector('.workspace-app')}>
      <Dialog.Backdrop className="base-dialog-backdrop image-backdrop"/>
      <Dialog.Popup className="base-dialog session-picture" onKeyDown={onKeyDown} initialFocus={close}
        finalFocus={()=>image.trigger instanceof HTMLElement&&image.trigger.isConnected?image.trigger:true}>
        <header>
          <Dialog.Title title={image.name}>{image.name}</Dialog.Title>
          <button type="button" aria-label={uiText('zoomOut')} disabled={!ready||zoom<=25} onClick={()=>scale(zoom-25)}><Minus size={16}/></button>
          <button type="button" aria-label={uiText('resetZoom')} disabled={!ready} onClick={reset}>{zoom}%</button>
          <button type="button" aria-label={uiText('zoomIn')} disabled={!ready||zoom>=max} onClick={()=>scale(zoom+25)}><Plus size={16}/></button>
          <Dialog.Close ref={close} aria-label={uiText('dismissProject')}><X size={18}/></Dialog.Close>
        </header>
        {children}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>
}
