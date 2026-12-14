import React from 'react';
import {Menu} from '@base-ui/react/menu';
import {Check,ChevronRight,Folder,Plus} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {Group} from './ProjectGroups';
export interface MenuTarget {project:string;x:number;y:number;source:HTMLButtonElement}
export function ProjectMoveMenu({target,groups,current,t,close,move,create,settings,radar}:{target:MenuTarget;groups:Group[];current:string;t:Appearance['t'];settings:()=>void;radar?:()=>void;close:()=>void;move:(group:string)=>void;create:()=>void}){
  const anchor={getBoundingClientRect:()=>new DOMRect(target.x,target.y,0,0),contextElement:target.source};
  return <Menu.Root open onOpenChange={open=>{if(!open)close()}}><Menu.Portal container={document.querySelector('.workspace-app')}>
    <Menu.Positioner anchor={anchor} align="start" collisionPadding={8} className="base-positioner">
      <Menu.Popup className="project-move-menu base-popup" aria-label={t('moveToGroup')} finalFocus={()=>target.source}>
        <Menu.SubmenuRoot><Menu.SubmenuTrigger nativeButton render={<button type="button"/>}>{t('moveToGroup')}<ChevronRight size={14}/></Menu.SubmenuTrigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" sideOffset={4} collisionPadding={8}>
            <Menu.Popup className="project-move-menu base-popup" aria-label={t('moveToGroup')}>
              <Menu.RadioGroup value={current} onValueChange={value=>move(value as string)}>{groups.map(group=><Menu.RadioItem closeOnClick nativeButton render={<button type="button"/>} key={group.id} value={group.id} title={group.name}><span className="project-menu-name"><span aria-hidden="true">{group.icon==='📁'?<Folder size={15}/>:group.icon}</span><span>{group.name}</span></span><Menu.RadioItemIndicator><Check size={14}/></Menu.RadioItemIndicator></Menu.RadioItem>)}</Menu.RadioGroup>
              {current&&<Menu.Item nativeButton render={<button type="button"/>} onClick={()=>move('')}>{t('removeFromGroup')}</Menu.Item>}
              <Menu.Item nativeButton render={<button type="button"/>} onClick={create}><span><Plus size={14}/>{t('newProjectGroup')}…</span></Menu.Item>
            </Menu.Popup>
          </Menu.Positioner></Menu.Portal>
        </Menu.SubmenuRoot>
        {radar&&<Menu.Item nativeButton render={<button type="button"/>} onClick={radar}>{t('radarLabel')}</Menu.Item>}
        <Menu.Item nativeButton render={<button type="button"/>} onClick={settings}>{t('projectSettings')}</Menu.Item>
      </Menu.Popup>
    </Menu.Positioner>
  </Menu.Portal></Menu.Root>;
}
