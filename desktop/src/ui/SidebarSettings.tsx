import React from 'react';
import {Settings2} from 'lucide-react';
import type {Appearance} from '../useAppearance';

export function SidebarSettings({appearance,openSettings}: {appearance: Appearance;openSettings?:()=>void}) {
  const {locale} = appearance;
  const chinese = locale === 'zh-CN';
  return <div className="sidebar-controls" onClick={e => e.stopPropagation()}>
    {openSettings&&<button className="sidebar-user-settings" type="button" aria-label={chinese?'用户设置':'User settings'} title={chinese?'用户设置':'User settings'} onClick={openSettings}><Settings2 size={17}/></button>}

  </div>;
}
