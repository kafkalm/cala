import { useCallback, useLayoutEffect, useRef } from 'react';
import { X, GitBranch, Maximize2, Minimize2, PanelRight, PanelRightClose } from 'lucide-react';
import { capturePosition, restorePosition, type ReadingPosition } from '../../ui/readingPosition';
import { useSession, SessionFrame, type SessionProps } from '../../shared/session/SessionFrame';
import { SessionProcesses } from './SessionProcesses';
import { useTerminalShortcut } from './TerminalToggle';
import { SessionTerminal } from './SessionTerminal';
import { workspaceKey } from '../../api/workspaceSnapshot';
import { uiText } from '../../i18n';

import { useSessionFind } from './SessionFind';
import { DesktopRace } from './DesktopRace';

type Props = SessionProps & { paired: boolean; onTools: (task: string) => void; closeBot: () => void };

export function SessionPage(props: Props) {
  return props.raceView ? (
    <DesktopRace session={props} view={props.raceView}>
      {(tabs) => <ChatPage key={props.task.id} {...props} tabs={tabs} />}
    </DesktopRace>
  ) : <ChatPage {...props} />;
}

function ChatPage({ paired, onTools, closeBot, tabs, ...props }: Props & { tabs?: React.ReactNode }) {
  const {
    appearance: { t },
    task,
    hostId,
    visible,
    close: leave,
  } = props;
  const resizeReading = useRef<ReadingPosition>(undefined);
  const find = useSessionFind(props);
  const session = useSession({ ...props, searchHit: find.hit }, {
    focusOnSend: true,
    sideBySide: true,
    renderTerminal: (active, number) => (
      <SessionTerminal number={number}
        scheme={props.appearance.terminalTheme}
        api={props.api}
        taskId={task.id}
        active={active}
        dark={props.appearance.darkMode}
      />
    ),
    focusRequest: (target) => target.querySelector<HTMLInputElement>('input:not(:disabled)'),
    beforeLayout: useCallback((node: HTMLElement, stick: boolean) => {
      resizeReading.current = capturePosition(node, stick);
    }, []),
  });
  const {
    expanded,
    setExpanded,
    toolsOpen,
    setToolsOpen,
    showTerminal,
    resizeSession,
    side,
    showingSide,
    switches,
    showSide,
    setSide,
    returnToMain,
    heading,
    sessionMeta,
    context,
    scroller,
    composer,
  } = session;
  useTerminalShortcut(visible && !props.obscured, showTerminal);
  useLayoutEffect(() => {
    if (paired) setExpanded(true);
    else if (!props.raceView && props.openLayout?.expanded !== undefined) setExpanded(props.openLayout.expanded);
  }, [paired, props.openLayout]);
  useLayoutEffect(() => {
    if (!visible || !expanded || !toolsOpen) return;
    onTools(workspaceKey(hostId || '', task.id));
    return () => onTools('');
  }, [visible, expanded, toolsOpen, hostId, task.id, onTools]);
  useLayoutEffect(() => {
    const saved = resizeReading.current;
    resizeReading.current = undefined;
    if (saved && scroller.current) restorePosition(scroller.current, saved);
  }, [expanded, toolsOpen, side]);

  useLayoutEffect(() => {
    if (!visible || !expanded) return;
    const board = document.querySelector<HTMLElement>('.board-viewport');
    if (board) board.inert = true;
    return () => {
      if (board) board.inert = false;
    };
  }, [expanded, visible]);

  const header = (
    <>
      <div className="session-toolbar">
        <button
          className="session-back"
          aria-label={t('chatClose')}
          title={t('chatClose')}
          onClick={() => void leave()}
        >
          <X size={16} />
        </button>
        <span className="session-context" title={context}>
          {context}
        </span>
        <div className="session-view-actions">
          {expanded && sessionMeta}
          {side !== 'closed' && !showingSide && !switches && (
            <button
              className="session-back"
              aria-label={uiText('sideChat')}
              title={uiText('sideChat')}
              onClick={showSide}
            >
              <GitBranch size={16} />
            </button>
          )}
          <SessionProcesses
            key={workspaceKey(hostId || '', task.id)}
            api={props.api}
            id={task.id}
            visible={visible && !props.obscured}
            preview={'calaBrowser' in window
              ? (port) => session.openArtifact({ kind: 'browser', name: 'localhost:' + port, src: 'http://localhost:' + port })
              : !hostId && ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)
                ? (port) => window.open('http://localhost:' + port, '_blank', 'noopener,noreferrer')
                : undefined}
          />
          {expanded && (
            <button
              className="session-back"
              aria-label={toolsOpen ? uiText('hideTools') : uiText('showTools')}
              title={toolsOpen ? uiText('hideTools') : uiText('showTools')}
              aria-pressed={toolsOpen}
              onClick={() => resizeSession(() => setToolsOpen((value) => !value))}
            >
              {toolsOpen ? <PanelRightClose size={16} /> : <PanelRight size={16} />}
            </button>
          )}
          <button
            className="session-expand session-back"
            aria-label={t(expanded ? 'chatCollapse' : 'chatExpand')}
            title={t(expanded ? 'chatCollapse' : 'chatExpand')}
            onClick={() =>
              resizeSession(() => {
                if (paired) closeBot();
                if (expanded && showingSide) setSide('main');
                setExpanded((value) => !value);
              })
            }
          >
            {expanded ? <Minimize2 size={16} /> : <Maximize2 size={16} />}
          </button>
        </div>
      </div>
      <h1 className="session-topic-title session-title">{heading}</h1>
      {!expanded && sessionMeta}
      {tabs}
    </>
  );

  const tools = session.tools(() => requestAnimationFrame(() => composer.current?.focus({ preventScroll: true })));
  return (
    <SessionFrame
      session={session}
      leave={showingSide ? () => returnToMain() : leave}
      header={header}
      initialSplit={34}
      tools={tools}
    >
      {find.bar}
      {session.messages(session.running)}
      {session.compose()}
    </SessionFrame>
  );
}
