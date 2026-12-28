import React from 'react';
import {ContextMenu} from '@base-ui/react/context-menu';
import {Menu} from '@base-ui/react/menu';
import {Check,Clipboard,Copy,CopyPlus,FilePlus,FolderPlus,FolderSearch,FolderOpen,Link,MoreHorizontal,Pencil,Scissors,Search,Terminal,Trash2,Undo2,type LucideIcon} from 'lucide-react';
import {uiText,type MessageKey} from '../../i18n';

export type TreeAction='newFile'|'newFolder'|'showInFinder'|'openInTerminal'|'findInFolder'|'cut'|'copy'|'paste'|'duplicateFile'|'copyFullPath'|'copyRelativePath'|'rename'|'moveToTrash'|'undoMove';
type Props={
  desktop:boolean; local:boolean; writable:boolean; root:boolean; multiple:boolean; canPaste:boolean; canUndo:boolean;
  run:(action:TreeAction)=>void; children:React.ReactElement;
};
export function FileTreeMenu({desktop,local,writable,root,multiple,canPaste,canUndo,run,children}:Props){
  const mac=navigator.platform.includes('Mac');
  const mod=mac?'⌘':'Ctrl+';
  function item(key:TreeAction,Icon:LucideIcon,hint?:string,disabled=false){
    return <ContextMenu.Item nativeButton render={<button type="button"/>} disabled={disabled}
      className={key==='moveToTrash'?'tree-trash':undefined} onClick={()=>run(key)}>
      <Icon size={15}/><span>{uiText(key)}</span>{hint&&<kbd>{hint}</kbd>}
    </ContextMenu.Item>;
  }
  return <ContextMenu.Root>
    <ContextMenu.Trigger render={children}/>
    <ContextMenu.Portal container={document.querySelector('.workspace-app')}>
      <ContextMenu.Positioner className="base-positioner" collisionPadding={8}>
        <ContextMenu.Popup className="agent-picker-menu base-popup file-context-menu">
          {writable&&!multiple&&<>{item('newFile',FilePlus)}{item('newFolder',FolderPlus)}<ContextMenu.Separator/></>}
          {desktop&&!multiple&&<>
            {local&&item('showInFinder',FolderOpen)}
            {item('openInTerminal',Terminal)}
            {item('findInFolder',FolderSearch)}
            <ContextMenu.Separator/>
          </>}
          {writable&&<>
            {!root&&item('cut',Scissors,mod+'X')}
            {!root&&item('copy',Copy,mod+'C')}
            {!multiple&&item('paste',Clipboard,mod+'V',!canPaste)}
            {!root&&item('duplicateFile',CopyPlus,mod+'D')}
            <ContextMenu.Separator/>
          </>}
          {item('copyFullPath',Link)}
          {desktop&&!root&&item('copyRelativePath',Copy)}
          {writable&&(!root||canUndo)&&<ContextMenu.Separator/>}
          {writable&&!root&&!multiple&&item('rename',Pencil,mac?'↩':'F2')}
          {writable&&!root&&item('moveToTrash',Trash2,mac?'⌘⌫':'Del')}
          {writable&&canUndo&&item('undoMove',Undo2,mod+'Z')}
        </ContextMenu.Popup>
      </ContextMenu.Positioner>
    </ContextMenu.Portal>
  </ContextMenu.Root>
}

type Option={id:MessageKey;checked?:boolean;run:()=>void};
export function FileOptions({options}:{options:Option[]}){
  return <Menu.Root>
    <Menu.Trigger className="files-icon" aria-label={uiText('fileOptions')} title={uiText('fileOptions')}><MoreHorizontal size={16}/></Menu.Trigger>
    <Menu.Portal container={document.querySelector('.workspace-app')}>
      <Menu.Positioner className="base-positioner" align="end" sideOffset={4}>
        <Menu.Popup className="agent-picker-menu base-popup file-context-menu">
          {options.map(({id:label,checked,run})=><Menu.Item key={label} nativeButton render={<button type="button"/>} onClick={run}>
            {checked===undefined?(label==='newFile'?<FilePlus size={15}/>:label==='newFolder'?<FolderPlus size={15}/>:<Search size={15}/>):<Check size={15} style={{visibility:checked?'visible':'hidden'}}/>}
            {uiText(label)}
          </Menu.Item>)}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>
}
