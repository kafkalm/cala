import React, { useRef } from 'react';
import { ChevronLeft, Columns2, X } from 'lucide-react';
import { uiText } from '../../i18n';
import {
  EntrySheet, EntryTabs, RaceResults, useComparison, type RacePageProps,
} from '../../shared/topics/RaceCompare';
import type { SessionSwipe } from '../../shared/session/SessionFrame';

export function MobileRace(props: Omit<RacePageProps, 'children'> & {
  children: (tabs: React.ReactNode, swipe: SessionSwipe) => React.ReactNode;
}) {
  const { session, children } = props;
  const state = useComparison(props, false);
  const start = useRef<React.Touch | undefined>(undefined);
  const tabs = <EntryTabs state={state}/>;
  const swipe: SessionSwipe = {
    onTouchStart(e) {
      const target = e.target as HTMLElement;
      start.current = undefined;
      if (state.directory || state.comparing || e.touches.length !== 1 || e.touches[0].clientX < 24 ||
          !target.closest('.session-scroll') || target.closest('input,button,textarea,pre,table,[role=dialog]')) return;
      for (let el: HTMLElement | null = target; el && !el.matches('.session-scroll'); el = el.parentElement) {
        if (el.scrollWidth > el.clientWidth && /auto|scroll/.test(getComputedStyle(el).overflowX)) return;
      }
      start.current = e.touches[0];
    },
    onTouchCancel() { start.current = undefined; },
    onTouchEnd(e) {
      const from = start.current;
      start.current = undefined;
      if (!from || !window.getSelection()?.isCollapsed) return;
      const dx = e.changedTouches[0].clientX - from.clientX;
      const dy = e.changedTouches[0].clientY - from.clientY;
      if (Math.abs(dx) > Math.max(56, Math.abs(dy) * 2)) state.choose(state.index - Math.sign(dx));
    },
  };
  return <>
    {state.comparing ?
      <section className="session-page race-compare" data-expanded="true"
        style={{ display: session.visible ? undefined : 'none', '--chat-size': session.appearance.chatFontSize + 'px' } as React.CSSProperties}
        aria-label={uiText('compareRace')}>
        <header className="race-comparison-bar">
          <button className="session-back" aria-label={uiText('back')} onClick={() => state.setComparing(false)}>
            <ChevronLeft size={23}/>
          </button>
          <h1>{session.topic.title}</h1>
          <button className="session-back" aria-label={uiText('chatClose')} onClick={session.close}><X size={19}/></button>
        </header>
        {tabs}
        <RaceResults state={state} indices={state.pair}/>
      </section> :
      children(<div className="race-navigation">{tabs}
        <button className="mobile-compare" onClick={() => state.setComparing(true)}>
          <Columns2 size={17}/>{uiText('compareRace')}
        </button>
      </div>, swipe)}
    <EntrySheet state={state}/>
  </>;
}
