import React, { useLayoutEffect, useRef } from 'react';
import { Tabs } from '@base-ui/react/tabs';
import { MessageSquare, X } from 'lucide-react';
import { uiText } from '../../i18n';
import { complete, raceAttention } from '../../shared/topics/raceBoard';
import { taskHeading } from '../../shared/topics/raceDraft';
import {
  ForkReview, EntryDirectory, EntrySheet, EntryTabs, RaceSessions, useComparison, type RacePageProps,
} from '../../shared/topics/RaceCompare';

export function DesktopRace(props: RacePageProps & { onComparingChange?: (comparing: boolean) => void }) {
  const { session, view: { round: { groups }, index }, children, onComparingChange } = props;
  const state = useComparison(props, !raceAttention(groups[index]));
  const { comparing, setComparing, pinned, pair } = state;
  const page = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    onComparingChange?.(comparing);
    return () => onComparingChange?.(false);
  }, [comparing, onComparingChange]);
  useLayoutEffect(() => {
    if (!comparing || !session.visible) return;
    const board = document.querySelector<HTMLElement>('.board-viewport');
    if (board) board.inert = true;
    page.current?.focus({ preventScroll: true });
    return () => { if (board) board.inert = false; };
  }, [comparing, session.visible]);

  const mode = <Tabs.Root className="race-mode" value={comparing ? 'results' : 'chat'}
    onValueChange={value => setComparing(value === 'results')}>
    <Tabs.List aria-label={uiText('race')}>
      <Tabs.Tab value="results">{uiText('compareRace')}</Tabs.Tab>
      <Tabs.Tab value="chat">{uiText('chatSession')}</Tabs.Tab>
    </Tabs.List>
  </Tabs.Root>;
  if (!comparing) return <>
    {children(<div className="race-navigation"><EntryTabs state={state}/>{mode}</div>)}
    <EntrySheet state={state}/>
  </>;
  const directory = groups.length > 3 || (groups.length === 3 && pinned != null);
  const sharedPrompt = session.task.fork_from ? undefined : taskHeading(session.task, index);
  return <section className="session-page race-compare" data-expanded="true" ref={page} tabIndex={-1}
    style={{ display: session.visible ? undefined : 'none', '--chat-size': session.appearance.chatFontSize + 'px' } as React.CSSProperties}
    aria-label={uiText('compareRace')}
    onKeyDown={e => {
      if (e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('.base-dialog,.base-popup[data-open]')) {
        e.stopPropagation();
        session.close();
      }
    }}>
    <header className="race-comparison-bar">
      <button className="session-back" onClick={session.close} aria-label={uiText('chatClose')}><X size={17}/></button>
      <h1>{session.topic.title}</h1>
      <span>{groups.filter(complete).length} / {groups.length}</span>
      <ForkReview state={state}/>{mode}
    </header>
    {sharedPrompt&&<div className="race-question"><MessageSquare size={15}/><span>{sharedPrompt}</span></div>}
    <div className="comparison-workspace">
      {directory && <aside><h2>{uiText('raceEntries')} <span>{groups.length}</span></h2>
        <EntryDirectory state={state}/>
      </aside>}
      <RaceSessions state={state} indices={directory ? pair : groups.map((_, i) => i)}
        interaction={() => ({ focusOnSend: true, sharedPrompt })}/>
    </div>
  </section>;
}
