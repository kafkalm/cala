import React, {useLayoutEffect, useRef, useState} from 'react';
import {Check, ChevronRight, Plus} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {Group} from './ProjectGroups';

export interface MenuTarget {project: string; x: number; y: number; source: HTMLButtonElement}

export function ProjectMoveMenu({target, groups, current, t, close, move, create, settings}: {
  target: MenuTarget; groups: Group[]; current: string; t: Appearance['t'];
  settings: () => void; close: () => void; move: (group: string) => void; create: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [choosing, setChoosing] = useState(false);
  useLayoutEffect(() => {
    const menu = ref.current!;
    menu.showPopover({source:target.source});
    menu.style.left = Math.max(4, Math.min(target.x, window.innerWidth - menu.offsetWidth - 4)) + 'px';
    menu.style.top = Math.max(4, Math.min(target.y, window.innerHeight - menu.offsetHeight - 4)) + 'px';
    menu.querySelector('button')?.focus();
  }, [target, choosing]);

  return <div ref={ref} role="menu" aria-label={t('moveToGroup')} popover="auto" className="project-move-menu"
    onToggle={e => {if (e.newState === 'closed') close();}}
    onClick={e => e.stopPropagation()} onKeyDown={e => {
      e.stopPropagation();
      if (e.key === 'ArrowRight') setChoosing(true);
      if (e.key === 'ArrowLeft') setChoosing(false);
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      const buttons = Array.from(e.currentTarget.querySelectorAll('button'));
      const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
      buttons[(index + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus();
    }}>
    {!choosing ? <><button role="menuitem" onClick={() => setChoosing(true)}>
      {t('moveToGroup')}<ChevronRight size={14} /></button><button role="menuitem" onClick={settings}>{t('projectSettings')}</button></> : <>
      {groups.map(group => <button role="menuitemradio" key={group.id} aria-checked={current === group.id}
        onClick={() => move(group.id)}><span>{group.icon} {group.name}</span>{current === group.id && <Check size={14}/>}</button>)}
      {current && <button role="menuitem" onClick={() => move('')}>{t('removeFromGroup')}</button>}
      <button role="menuitem" onClick={create}><span><Plus size={14}/> {t('newProjectGroup')}…</span></button>
    </>}
  </div>;
}
