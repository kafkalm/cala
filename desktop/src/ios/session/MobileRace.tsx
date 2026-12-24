import React, { useRef } from 'react';
import { ChevronLeft, Columns2, X } from 'lucide-react';
import { uiText } from '../../i18n';
import {
  ForkReview, EntrySheet, EntryTabs, RaceSessions, useComparison, type RacePageProps,
} from '../../shared/topics/RaceCompare';
import { meshTarget } from '../../api/mesh';
import { deviceToken } from '../../api/host';
import type { SessionRequestData } from '../../shared/session/SessionRequest';
import type { SessionProps, SessionSwipe } from '../../shared/session/SessionFrame';

export function mobileInteraction({ hostId, task, api }: SessionProps) {
  return {
    snapshotOnly: Boolean(hostId && deviceToken() && !meshTarget(hostId)),
    externalLinks: true,
    holdToCopy: true,
    readOnlyFiles: true,
    multiline: true,
    async validateReply(request: SessionRequestData) {
      const live = await api<{ requests: SessionRequestData[] }>('requests', { id: task.id });
      const checked = live.requests.find((r) => r.id === request.id);
      if (!checked || JSON.stringify(checked.interaction) !== JSON.stringify(request.interaction))
        return live.requests;
    },
  };
}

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
        aria-label={uiText('compareRace')}
        onMouseDown={event => {
          // Keep the keyboard from moving the tapped action before WebKit dispatches click.
          if ((event.target as Element).closest('.comparison-entry button')) event.preventDefault();
        }}>
        <header className="race-comparison-bar">
          <button className="session-back" aria-label={uiText('back')} onClick={() => state.setComparing(false)}>
            <ChevronLeft size={23}/>
          </button>
          <h1>{session.topic.title}</h1>
          <button className="session-back" aria-label={uiText('chatClose')} onClick={session.close}><X size={19}/></button>
        </header>
        {tabs}
        <ForkReview state={state}/>
        <RaceSessions state={state} indices={state.pair} interaction={mobileInteraction}/>
      </section> :
      children(<div className="race-navigation">{tabs}
        <button className="mobile-compare" onClick={() => state.setComparing(true)}>
          <Columns2 size={17}/>{uiText('compareRace')}
        </button>
      </div>, swipe)}
    <EntrySheet state={state}/>
  </>;
}
