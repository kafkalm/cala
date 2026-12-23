import { shortcutLabel, useShortcuts } from '../shortcuts';
import {Menu} from '@base-ui/react/menu';
import {Clipboard,Copy,Link,MessageSquarePlus,Scissors,Search,SquareDashed,type LucideIcon} from 'lucide-react';
import {uiText,type MessageKey} from '../../i18n';
import {copyText} from './SessionFiles';
import type {EditorView} from '@codemirror/view';

export type FileMenuTarget={
  x:number;y:number;root:HTMLElement;text:string;
  source?:{view:EditorView;from:number;to:number};
};

export function FileContextMenu({target,address,addNote,find,close,onError}:{
  target:FileMenuTarget;address?:string;addNote?:()=>void;find:()=>void;close:()=>void;onError:(message:string)=>void;
}){
  const {x,y,root,text,source}=target;
  const anchor={getBoundingClientRect:()=>new DOMRect(x,y,0,0),contextElement:root};
  const {find: findKey} = useShortcuts();
  const modifier=/Mac|iPhone|iPad/.test(navigator.platform)?'⌘':'Ctrl+';
  function item(label:MessageKey,Icon:LucideIcon,run:()=>void,key?:string,disabled=false){
    return <Menu.Item nativeButton render={<button type="button"/>} disabled={disabled} onClick={run}>
      <Icon size={15}/><span>{uiText(label)}</span>{key&&<kbd aria-hidden="true">{label==='find'?key:modifier+key}</kbd>}
    </Menu.Item>;
  }
  async function copy(value:string){
    try{await copyText(value)}catch{onError(uiText('copyFailed'))}
  }
  async function replace(action:'cut'|'paste'){
    if(!source)return;
    const {view,from,to}=source;
    const doc=view.state.doc;
    try{
      let insert='';
      if(action==='cut')await copyText(text);
      else{
        insert=await navigator.clipboard.readText();
        if(!insert)return;
      }
      if(!view.dom.isConnected||view.state.doc!==doc||view.state.readOnly)return;
      const change=view.state.toText(insert);
      view.dispatch({changes:{from,to,insert:change},selection:{anchor:from+change.length},
        userEvent:action==='cut'?'delete.cut':'input.paste',scrollIntoView:true});
      view.focus();
    }catch{onError(uiText(action==='cut'?'copyFailed':'pasteFailed'))}
  }
  function selectAll(){
    if(source){
      const {view}=source;
      view.focus();
      view.dispatch({selection:{anchor:0,head:view.state.doc.length}});
    }else document.getSelection()?.selectAllChildren(root);
  }
  const editable=source&&!source.view.state.readOnly;
  return <Menu.Root open onOpenChange={open=>{if(!open)close()}}>
    <Menu.Portal container={document.querySelector('.workspace-app')}>
      <Menu.Positioner className="base-positioner" anchor={anchor} align="start" sideOffset={14} collisionPadding={8}>
        <Menu.Popup className="agent-picker-menu base-popup file-context-menu" finalFocus={false}
          onKeyDown={e=>{if(e.key==='Escape')(source?.view.contentDOM??root).focus({preventScroll:true})}}>
          {addNote&&<>{item('addNote',MessageSquarePlus,addNote)}<Menu.Separator/></>}
          {editable&&item('cut',Scissors,()=>replace('cut'),'X',!text)}
          {item('copy',Copy,()=>copy(text),'C',!text)}
          {editable&&item('paste',Clipboard,()=>replace('paste'),'V')}
          {item('selectAll',SquareDashed,selectAll,'A')}
          <Menu.Separator/>
          {item('find',Search,find,shortcutLabel(findKey))}
          {address&&item('copyFullPath',Link,()=>copy(address))}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}
