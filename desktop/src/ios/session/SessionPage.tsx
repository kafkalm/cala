import React, { useState, useRef } from 'react';
import { Menu } from '@base-ui/react/menu';
import { ChevronDown, Diamond, GitBranch, ChevronLeft, Ellipsis, Folder, Gauge } from 'lucide-react';
import { rememberPosition, restorePosition, savedPosition } from '../../ui/readingPosition';
import { workspaceKey } from '../../api/workspaceSnapshot';
import { useSession, SessionFrame, type SessionProps, type SessionSwipe } from '../../shared/session/SessionFrame';
import { uiText } from '../../i18n';
import { MobileRace, mobileInteraction } from './MobileRace';
import { MobileTopicSessions } from './MobileTopicSessions';

type Props = SessionProps & { navigation: React.ReactNode };

export function SessionPage(props: Props) {
  return props.raceView ? (
    <MobileRace session={props} view={props.raceView}>
      {(tabs, swipe) => <ChatPage key={props.task.id} {...props} tabs={tabs} swipe={swipe} />}
    </MobileRace>
  ) : <ChatPage {...props} />;
}

function ChatPage({ navigation, tabs, swipe, ...props }: Props & {
  tabs?: React.ReactNode;
  swipe?: SessionSwipe;
}) {
  const {
    task,
    appearance: { t },
    attentionVisit,
    close,
  } = props;
  const key = 'reading.' + workspaceKey(props.hostId || '', task.id);
  const [initialPosition] = useState(() => (attentionVisit ? undefined : savedPosition(key)));
  const readingAnchor = useRef(initialPosition);
  const [topicSheetOpen, setTopicSheetOpen] = useState(false);
  const topicTrigger = useRef<HTMLButtonElement>(null);
  const hasMultipleSessions = Boolean(props.related && props.related.tasks.length > 1);
  const interaction = mobileInteraction(props);
  const session = useSession(props, {
    ...interaction,
    subagentSheet: true,
    initialPosition,
    savePosition(node, stick) {
      readingAnchor.current = rememberPosition(node, key, stick);
      return readingAnchor.current;
    },
    onResize(node, stick, widthChanged) {
      // A width change reflows messages. Changing only the composer height must
      // leave the user's latest scroll position alone.
      if (widthChanged && !stick && readingAnchor.current) restorePosition(node, readingAnchor.current);
      // The keyboard can move the active question out of the lower pane.
      const field = node.querySelector('.session-request input:focus');
      const request = field?.closest('.session-request');
      if (field && request) {
        const target = request.clientHeight <= node.clientHeight ? request : field;
        target.scrollIntoView({ block: 'nearest' });
      }
    },
  });
  const {
    setExpanded,
    toolsOpen,
    setToolsOpen,
    inactive,
    showSide,
    side,
    showingSide,
    returnToMain,
    heading,
    sessionMeta,
    context,
    running,
    busy,
    verified,
    control,
  } = session;
  function leave() {
    if (toolsOpen) setToolsOpen(false);
    else if (showingSide) returnToMain();
    else close();
  }
  function toggleTools() {
    setExpanded(true);
    setToolsOpen(!toolsOpen);
  }
  const header = (
    <div className="mobile-session-heading">
      {navigation}
      <button className="session-back" aria-label={uiText('back')} onClick={leave}>
        <ChevronLeft size={23} />
      </button>
      <h1 className="session-title">{heading}</h1>
      {!interaction.snapshotOnly && (
        <Menu.Root>
          <Menu.Trigger className="session-back" aria-label={uiText('sessionActions')}>
            <Ellipsis size={21} />
          </Menu.Trigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}>
            <Menu.Positioner className="base-positioner" align="end" sideOffset={6}>
              <Menu.Popup className="base-popup agent-picker-menu">
                {session.toggleReview && (
                  <Menu.Item nativeButton render={<button type="button" />} disabled={session.changingReview}
                    onClick={session.toggleReview}>
                    <Diamond size={16} />
                    {session.reminderLabel}
                  </Menu.Item>
                )}
                {side === 'closed' && !inactive && task.status !== 'queued' && (
                  <Menu.Item nativeButton render={<button type="button" />} onClick={showSide}>
                    <GitBranch size={16} />
                    {uiText('sideChat')}
                  </Menu.Item>
                )}
                <Menu.Item nativeButton render={<button type="button" />} onClick={toggleTools}>
                  {toolsOpen ? uiText('backToChat') : uiText('openTools')}
                </Menu.Item>
                {running && (
                  <Menu.Item
                    nativeButton
                    render={<button type="button" />}
                    disabled={busy || !verified}
                    onClick={() => void control('stop')}
                  >
                    {t('chatStop')}
                  </Menu.Item>
                )}
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
      )}
      {hasMultipleSessions ? (
        <button
          ref={topicTrigger}
          type="button"
          className="mobile-session-context mobile-topic-trigger"
          aria-haspopup="dialog"
          aria-label={uiText('switchTopicSession') + ' · ' + context}
          onClick={() => setTopicSheetOpen(true)}
        >
          <Folder size={15} aria-hidden="true" />
          <span title={context}>{context}</span>
          <span className="mobile-topic-count">{props.related!.tasks.length}</span>
          <ChevronDown size={14} aria-hidden="true" />
        </button>
      ) : (
        <div className="mobile-session-context">
          <Folder size={15} />
          <span title={context}>{context}</span>
        </div>
      )}
      {sessionMeta}
    </div>
  );
  return (
    <>
      <SessionFrame
        session={session}
        leave={leave}
        header={<>{header}{tabs}</>}
        swipe={swipe}
        initialSplit={58}
        tools={session.tools(session.hideTools)}
      >
        {session.messages(running)}
        {session.compose({ rows: 1, tabHint: '↹', emptyMeter: Gauge, contextSheet: true })}
      </SessionFrame>
      {topicSheetOpen && props.related && (
        <MobileTopicSessions
          topic={props.topic}
          activeTaskId={task.id}
          related={props.related}
          trigger={topicTrigger}
          close={() => setTopicSheetOpen(false)}
        />
      )}
    </>
  );
}
