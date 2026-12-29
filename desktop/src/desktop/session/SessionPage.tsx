import { displayPaused } from '../../shared/spaces/workspacePolling';
import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import { Diamond, LoaderCircle, X, Maximize2, Minimize2, PanelLeft, PanelLeftClose, PanelRight, PanelRightClose } from 'lucide-react';
import { capturePosition, restorePosition, type ReadingPosition } from '../../ui/readingPosition';
import { useSession, SessionFrame, type SessionProps } from '../../shared/session/SessionFrame';
import { shortcutLabel, useShortcuts } from '../../shared/shortcuts';
import { useToolShortcuts } from './TerminalToggle';
import { SessionTerminal } from './SessionTerminal';
import { workspaceKey } from '../../api/workspaceSnapshot';
import { uiText } from '../../i18n';

import { useSessionFind } from './SessionFind';
import { skipFile, type FilePanel } from '../../shared/session/filePanels';
import { ScheduleButton } from '../bot/ScheduleButton';
import { DesktopRace } from './DesktopRace';

export type TopicRailControls = {
  open: boolean;
  badge?: 'attention' | 'unread';
  toggle: () => void;
  onExpandedChange: (expanded: boolean) => void;
  onComparingChange: (comparing: boolean) => void;
};

type Props = SessionProps & {
  files: FilePanel;
  paired: boolean;
  onTools: (task: string) => void;
  closeBot: () => void;
  topicRail?: TopicRailControls;
};

export function SessionPage(props: Props) {
  return props.raceView ? (
    <DesktopRace session={props} view={props.raceView} onComparingChange={props.topicRail?.onComparingChange}>
      {(tabs) => <ChatPage key={props.task.id} {...props} tabs={tabs} />}
    </DesktopRace>
  ) : <ChatPage {...props} />;
}

function ChatPage({ files, paired, onTools, closeBot, tabs, topicRail, ...props }: Props & { tabs?: React.ReactNode }) {
  const {
    appearance: { t },
    task,
    hostId,
    visible,
    close: leave,
  } = props;
  const [panel, setPanel] = useState(() => files.open && files.active ? undefined : files);
  const resizeReading = useRef<ReadingPosition>(undefined);
  const find = useSessionFind(props);
  const session = useSession({ ...props, searchHit: find.hit }, {
    focusOnSend: true,
    sideBySide: true,
    filePanel: panel,
    renderTerminal: (active, number, open, directory) => (
      <SessionTerminal number={number} directory={directory} openFile={(file,fail) => open({...file,kind:'file'},fail)}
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
    openArtifact,
    showTool,
    resizeSession,
    heading,
    sessionMeta,
    context,
    scroller,
    composer,
  } = session;
  const reminder = session.reminderLabel;
  useToolShortcuts(visible && !props.obscured, showTool);
  const { tools: toolsKey } = useShortcuts();
  const toolsLabel = uiText(toolsOpen ? 'hideTools' : 'showTools');
  useLayoutEffect(() => {
    if (paired) setExpanded(true);
    else if (!props.raceView && props.openLayout?.expanded !== undefined) setExpanded(props.openLayout.expanded);
  }, [paired, props.openLayout]);
  useLayoutEffect(() => {
    topicRail?.onExpandedChange(expanded);
  }, [expanded, topicRail?.onExpandedChange]);
  useLayoutEffect(() => {
    if (panel) panel.open = expanded && toolsOpen;
  }, [panel, expanded, toolsOpen]);

  // Resolve the selected file before revealing the panel. A deleted file
  // leaves the previous selection in place, even on a cold session mount.
  useLayoutEffect(() => {
    if (files === panel || !visible || props.obscured) return;
    let cancelled = false;
    const current = () => !cancelled && !displayPaused() && document.hasFocus();
    function reveal() {
      if (!current()) return;
      const path = files.active;
      if (!path || !files.open) return setPanel(files);
      const name = path.split('/').at(-1) || path;
      void openArtifact({ kind: 'file', path, name }, undefined, {
        current,
        opened: () => setPanel(files),
        skipped: () => {
          skipFile(files, path);
          if (!panel && files.active) reveal();
          else setPanel(files);
        },
      });
    }
    reveal();
    window.addEventListener('focus', reveal);
    document.addEventListener('visibilitychange', reveal);
    return () => {
      cancelled = true;
      window.removeEventListener('focus', reveal);
      document.removeEventListener('visibilitychange', reveal);
    };
  }, [files, panel, visible, props.obscured, openArtifact]);
  useLayoutEffect(() => {
    if (!visible || !expanded || !toolsOpen) return;
    onTools(workspaceKey(hostId || '', task.id));
    return () => onTools('');
  }, [visible, expanded, toolsOpen, hostId, task.id, onTools]);
  useLayoutEffect(() => {
    const saved = resizeReading.current;
    resizeReading.current = undefined;
    if (saved && scroller.current) restorePosition(scroller.current, saved);
  }, [expanded, toolsOpen]);

  useLayoutEffect(() => {
    if (!visible || !expanded) return;
    const board = document.querySelector<HTMLElement>('.board-viewport');
    if (board) board.inert = true;
    return () => {
      if (board) board.inert = false;
    };
  }, [expanded, visible]);

  const railToggleLabel = uiText(topicRail?.open ? 'collapseTopicSidebar' : 'expandTopicSidebar');
  const inFullscreenWithRail = Boolean(expanded && topicRail);
  const schedules = task.race_state !== 'inactive' && (
    <ScheduleButton task={workspaceKey(hostId || '', task.id)} count={task.schedule_count || 0} />
  );

  const header = inFullscreenWithRail ? (
    <>
      <div className="session-toolbar">
        <button
          className="session-action-btn session-rail-toggle"
          aria-label={railToggleLabel}
          title={railToggleLabel}
          aria-pressed={topicRail!.open}
          data-badge={!topicRail!.open ? topicRail!.badge : undefined}
          onClick={topicRail!.toggle}
        >
          {topicRail!.open ? <PanelLeftClose size={16} /> : <PanelLeft size={16} />}
        </button>
        {!topicRail!.open && context && (
          <>
            <span className="session-context" title={context}>
              {context}
            </span>
            <span className="session-context-sep" aria-hidden="true">/</span>
          </>
        )}
        <h1 className="session-topic-title session-title">{heading}</h1>
        <div className="session-view-actions">
          {schedules}
          {sessionMeta}
          {session.toggleReview && (
            <button
              className="session-action-btn session-reminder"
              title={reminder}
              aria-label={reminder}
              aria-pressed={session.needsReply}
              disabled={session.changingReview}
              onClick={session.toggleReview}
            >
              {session.changingReview ? <LoaderCircle className="spin" size={16} /> :
                <Diamond size={16} fill={session.needsReply ? 'currentColor' : 'none'} />}
            </button>
          )}
          <button
            className="session-action-btn session-tools-toggle"
            aria-label={toolsLabel}
            aria-keyshortcuts={toolsKey || undefined}
            title={toolsKey ? toolsLabel + ' (' + shortcutLabel(toolsKey) + ')' : toolsLabel}
            aria-pressed={toolsOpen}
            onClick={() => showTool('tools')}
          >
            {toolsOpen ? <PanelRightClose size={16} /> : <PanelRight size={16} />}
          </button>
          <button
            className="session-expand session-action-btn"
            aria-label={t('chatCollapse')}
            title={t('chatCollapse')}
            onClick={() =>
              resizeSession(() => {
                if (paired) closeBot();
                setExpanded(false);
              })
            }
          >
            <Minimize2 size={15} />
          </button>
        </div>
        <button
          className="session-back"
          aria-label={t('chatClose')}
          title={t('chatClose')}
          onClick={() => void leave()}
        >
          <X size={18} strokeWidth={1.7} />
        </button>
      </div>
      {tabs}
    </>
  ) : (
    <>
      <div className="session-toolbar">
        <button
          className="session-back"
          aria-label={t('chatClose')}
          title={t('chatClose')}
          onClick={() => void leave()}
        >
          <X size={21} strokeWidth={1.6} />
        </button>
        <span className="session-context" title={context}>
          {context}
        </span>
        <div className="session-view-actions">
          {schedules}
          {expanded && sessionMeta}
          {session.toggleReview && (
            <button
              className="session-back session-reminder"
              title={reminder}
              aria-label={reminder}
              aria-pressed={session.needsReply}
              disabled={session.changingReview}
              onClick={session.toggleReview}
            >
              {session.changingReview ? <LoaderCircle className="spin" size={16} /> :
                <Diamond size={16} fill={session.needsReply ? 'currentColor' : 'none'} />}
            </button>
          )}
          {expanded && (
            <button
              className="session-back session-tools-toggle"
              aria-label={toolsLabel}
              aria-keyshortcuts={toolsKey || undefined}
              title={toolsKey ? toolsLabel + ' (' + shortcutLabel(toolsKey) + ')' : toolsLabel}
              aria-pressed={toolsOpen}
              onClick={() => showTool('tools')}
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
                setExpanded((value) => !value);
              })
            }
          >
            {expanded ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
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
      leave={leave}
      header={header}
      initialSplit={50}
      tools={tools}
    >
      {find.bar}
      {session.messages(session.running)}
      {session.compose()}
    </SessionFrame>
  );
}
