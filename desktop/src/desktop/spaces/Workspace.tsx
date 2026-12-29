import {DesktopDiscussion} from '../session/DesktopDiscussion';
import { FeishuMenuDialog } from '../../shared/settings/ConnectDialog';
import { workspaceApi } from '../../api/workspace';
import { WorkspaceEditor } from './WorkspaceEditor';
import { dictate } from '../session/dictation';
import { clickMatches, matches } from '../../shared/shortcuts';
import { dictation } from '../bot/ShortcutSetting';
import { useState, useLayoutEffect, useEffect, useEffectEvent, useRef, useCallback } from 'react';
import { Tooltip } from '@base-ui/react/tooltip';
import { Settings2 } from 'lucide-react';
import { uiText } from '../../i18n';
import { siblingRailStatus } from '../../shared/topics/raceBoard';
import { EmptyTopicPane, TopicSessionRail } from '../session/TopicSessionRail';
import { useWorkspaceRoute } from '../../shared/spaces/useWorkspaceRoute';
import { ResourceMonitor } from '../monitor/ResourceMonitor';
import { ProjectNavigation } from '../projects/ProjectNavigation';
import { WorkspaceNotifications } from '../monitor/WorkspaceNotifications';
import { WorkspaceMonitor } from '../monitor/WorkspaceMonitor';
import type { BotMode } from '../../shared/bot/model';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { GlobalTools, useGlobalTools } from './GlobalTools';
import { useAppearance, type Appearance } from '../../useAppearance';
import { useWorkspace } from '../../shared/spaces/useWorkspace';
import type { WorkspaceProps } from '../../shared/spaces/SpaceWorkspace';
import { BoardContext } from '../../shared/topics/TopicActions';
import { TopicBoard } from '../topics/TopicBoard';
import { GoTo } from '../navigation/GoTo';
import { FilePanels } from '../../shared/session/filePanels';
import { SessionPage } from '../session/SessionPage';
import { WorkspaceSettings } from '../settings/WorkspaceSettings';
import { TokenStatistics } from '../monitor/TokenStatistics';
import { ScheduleButton, ScheduleWorkspace } from '../bot/ScheduleButton';
import { CalaBot, BotTrigger } from '../bot/CalaBot';

const boardScroll = { selector: '.stage-cards,.stage-grid', fallback: '.board-overflow-trigger' };
const RAIL_DEFAULT = 240;
const RAIL_MIN = 188;
const RAIL_MAX = 300;
const RAIL_KEY = 'cala.topicRailWidth';
const EXPLORER_KEY = 'cala.topicExplorerOpen';
function readRailWidth() {
  const saved = localStorage.getItem(RAIL_KEY);
  if (!saved) return RAIL_DEFAULT;
  const raw = Number(saved);
  return Number.isFinite(raw) ? Math.min(RAIL_MAX, Math.max(RAIL_MIN, Math.round(raw))) : RAIL_DEFAULT;
}

export function DesktopWorkspace(props: WorkspaceProps) {
  const appearance = useAppearance();
  const tools = useGlobalTools();
  return (
    <div
      data-theme={appearance.darkMode ? 'dark' : 'light'}
      className="workspace-app desktop-app space-workspace relative flex flex-col overflow-hidden"
    >
      <div className="workspace-layout" data-tools={tools.open || undefined}>
        <DesktopSpace key={props.space.id} {...props} appearance={appearance} tools={tools} />
        {tools.started && <GlobalTools tools={tools} appearance={appearance} />}
      </div>
    </div>
  );
}

function DesktopSpace(
  props: WorkspaceProps & { appearance: Appearance; tools: ReturnType<typeof useGlobalTools> },
) {
  const { space, appearance, tools } = props;
  const { t } = appearance;
  const route = useWorkspaceRoute();
  const [filePanels] = useState(() => new FilePanels());
  const [bot, setBot] = useState<BotMode>();
  // A sidebar click can select the same page that's already behind the Bot.
  function showWorkspace() {
    tools.hide();
    setBot((mode) => (mode === 'full' ? undefined : mode));
  }
  const [voice, setVoice] = useState(0);
  const [toolsTask, setToolsTask] = useState('');
  const [creatingSpace, setCreatingSpace] = useState(false);
  const [expanded, setExpanded] = useState(true);
  const [sessionExpanded, setSessionExpanded] = useState(false);
  const [raceComparing, setRaceComparing] = useState(false);
  const [railOpen, setRailOpen] = useState(true);
  const [autoCollapsedRail, setAutoCollapsedRail] = useState(false);
  const [explorerPreferred, setExplorerPreferred] = useState(() => localStorage.getItem(EXPLORER_KEY) !== 'false');
  const [railWidth, setRailWidth] = useState(readRailWidth);
  const [draggingRail, setDraggingRail] = useState(false);
  const [bodyWidth, setBodyWidth] = useState(1440);
  const railDragStart = useRef({ x: 0, width: RAIL_DEFAULT });
  const {
    workspace,
    view,
    setView,
    editor,
    ready,
    revision,
    scope,
    activeTask,
    projectId,
    index,
    progress,
    selectedTask,
    spacePicker,
    goTo,
    setGoTo,
    goToProps,
    quickCreate,
    botProps,
    botUnread,
    body,
    board,
    settings,
    statistics,
    session,
    topicRail,
    dialogs,
    openRadar,
    openStatistics,
    openArchive,
    showProject,
    addProject,
    activity,
    openMerge,
    openResourceSession,
    openPending,
    filteredCards,
    projectSettings,
  } = useWorkspace(props, appearance, {
    Discussion: DesktopDiscussion,
    topicSchedules: (topic,count)=> count ? <ScheduleButton topic={topic} count={count}/> : null,
    route,
    receiveTasks: filePanels.receive,
    fullscreenClick: event => clickMatches('fullscreen', event),
    sessionExpanded,
    scroll: boardScroll,
    projectTrigger: '#project-scopes .project-row:is([aria-current=page],[data-current])',
    clientSettings: { bot_dictation: dictation },
    onNavigate: showWorkspace,
    reveal: () => changeBot('side'),
  });
  const { counts, cards, projects, projectsById } = index;
  const paired = bot === 'side';
  const toolsPriority = paired && !!toolsTask && toolsTask === activeTask && view === 'KANBAN';
  const botMode = toolsPriority || tools.open ? undefined : bot;
  useEffect(() => {
    if (bot === 'side' && toolsTask && toolsTask !== activeTask) setBot(undefined);
  }, [toolsTask, activeTask]);
  const [menuAccount, setMenuAccount] = useState('');
  useEffect(() => {
    const connect = (event: Event) => {
      const lark = (event as CustomEvent).detail === 'lark';
      const current = space.feishu_account || 'default';
      setMenuAccount(current.startsWith('lark') === lark ? current : lark ? 'lark' : 'default');
    };
    window.addEventListener('cala-connect-current', connect);
    return () => window.removeEventListener('cala-connect-current', connect);
  }, [space.feishu_account]);
  useLayoutEffect(showWorkspace, [scope, activeTask]);
  const inSession = Boolean((selectedTask || topicRail?.emptyFullscreen) && view === 'KANBAN');
  const obscured = tools.open || botMode === 'full';
  const topicFullscreen = Boolean(
    view === 'KANBAN' && topicRail && (topicRail.emptyFullscreen || sessionExpanded),
  );
  const toolsActiveInSession = Boolean(toolsTask && toolsTask === activeTask && view === 'KANBAN');
  useLayoutEffect(() => {
    if (!selectedTask && !topicRail?.emptyFullscreen) {
      setSessionExpanded(false);
      setRaceComparing(false);
    } else if (topicRail?.emptyFullscreen) {
      setSessionExpanded(true);
    }
  }, [selectedTask, topicRail?.emptyFullscreen]);
  useEffect(() => {
    const root = workspace.current;
    const node = root?.querySelector<HTMLElement>('.workspace-body');
    if (!node) return;
    const measure = () => setBodyWidth(node.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, [ready]);
  const tightForTools = (toolsActiveInSession || paired) && bodyWidth < 1140;
  useLayoutEffect(() => {
    if (tightForTools) {
      if (railOpen) setAutoCollapsedRail(true);
    } else if (autoCollapsedRail) {
      setAutoCollapsedRail(false);
    }
  }, [tightForTools]);
  const railVisible = topicFullscreen && !raceComparing && (topicRail?.emptyFullscreen || (railOpen && !autoCollapsedRail));
  const defaultExplorer = topicFullscreen && explorerPreferred && bodyWidth >= 1000 && !paired && !raceComparing;
  const railBadge = topicRail ? siblingRailStatus(topicRail.tasks, activeTask) : undefined;
  const setExplorerPreference = useCallback((open: boolean) => {
    setExplorerPreferred(open);
    try {
      localStorage.setItem(EXPLORER_KEY, String(open));
    } catch {}
  }, []);
  const toggleTopicRail = useCallback(() => {
    if (railVisible) {
      setRailOpen(false);
      setAutoCollapsedRail(false);
    } else {
      setAutoCollapsedRail(false);
      setRailOpen(true);
    }
  }, [railVisible]);
  const updateRailWidth = useCallback((next: number) => {
    const clamped = Math.min(RAIL_MAX, Math.max(RAIL_MIN, Math.round(next)));
    setRailWidth(clamped);
    try {
      localStorage.setItem(RAIL_KEY, String(clamped));
    } catch {}
  }, []);
  const closeTopicFullscreen = useCallback(() => {
    if (session) session.close();
    else topicRail?.closeEmpty();
  }, [session, topicRail]);
  useEffect(() => {
    if (!topicRail?.emptyFullscreen || view !== 'KANBAN') return;
    const onEsc = (e: KeyboardEvent) => {
      if (
        e.key === 'Escape' &&
        !e.defaultPrevented &&
        !document.querySelector('.base-dialog,.base-popup[data-open],dialog[open],[aria-modal=true]')
      ) {
        e.stopPropagation();
        topicRail.closeEmpty();
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => window.removeEventListener('keydown', onEsc);
  }, [topicRail, view]);
  function changeBot(mode: BotMode | undefined) {
    if (mode) tools.hide();
    setBot(mode);
  }
  function createTopic() {
    if (!ready) return;
    showWorkspace();
    goToProps.create('', scope === 'ALL' ? 'ALL' : projectId);
  }
  const openSettings = () => setView('GENERAL_SETTINGS');
  const settingsFromKeyboard = useEffectEvent(openSettings);
  const createFromKeyboard = useEffectEvent(createTopic);
  const closeCurrent = useEffectEvent(() => {
    if (creatingSpace || editor || document.querySelector('.base-dialog,.base-popup[data-open],dialog[open],[aria-modal=true]')) return;
    if (goTo) return setGoTo(false);
    if (tools.open || toolsTask) {
      const scope = tools.open ? '.global-tools' : '.session-tools';
      const target = document.querySelector<HTMLButtonElement>(scope + ' [data-close-pane=true]')
        ?? document.querySelector<HTMLButtonElement>(scope + ' .tool-tab[data-active=true] .tool-tab-close');
      if (target) target.click();
      else workspace.current?.querySelector<HTMLButtonElement>('.session-toolbar .session-tools-toggle[aria-pressed=true]')?.click();
      return;
    }
    if (botMode) return changeBot(undefined);
    if (session?.visible) session.close();
    else if (topicRail?.emptyFullscreen && view === 'KANBAN') topicRail.closeEmpty();
  });
  useEffect(() => {
    function speak() {
      if (creatingSpace || editor || document.querySelector('[aria-modal=true],[role=dialog]')) return;
      tools.hide();
      setGoTo(false);
      setVoice((n) => n + 1);
    }
    // Electron delivers global and webview shortcuts outside the DOM keydown path.
    function nativeShortcut(action: 'bot' | 'close') {
      const search = document.querySelector('#shortcut-search:read-only:focus');
      if (search) search.dispatchEvent(new CustomEvent('shortcut', { detail: action }));
      else if (action === 'bot') speak();
      else closeCurrent();
    }
    const close = () => nativeShortcut('close');
    const unregister = window.calaBotShortcut?.(() => nativeShortcut('bot'));
    const shortcut = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return;
      if (matches('close', e)) {
        e.preventDefault();
        if (!e.repeat) closeCurrent();
        return;
      }
      const bot = matches('bot', e);
      const create = matches('newTopic', e);
      const settings = matches('settings', e);
      const voice = matches('dictate', e);
      if (creatingSpace || editor || !(voice || bot || create || settings || matches('search', e))) return;
      if (
        document.querySelector('[aria-modal=true],[role=dialog]') ||
        (e.target instanceof Element && e.target.closest('.xterm'))
      )
        return;
      if (voice) return dictate(e);
      if (e.repeat) return;
      if (settings) {
        e.preventDefault();
        settingsFromKeyboard();
        return;
      }
      if (create) {
        e.preventDefault();
        createFromKeyboard();
        return;
      }
      if (bot) {
        e.preventDefault();
        speak();
        return;
      }
      e.preventDefault();
      workspace.current
        ?.querySelector<HTMLInputElement>('.goto-command input')
        ?.focus({ preventScroll: true });
      setGoTo(true);
    };
    window.addEventListener('cala-close-current', close);
    window.addEventListener('keydown', shortcut);
    return () => {
      window.removeEventListener('cala-close-current', close);
      window.removeEventListener('keydown', shortcut);
      unregister?.();
    };
  }, [editor, creatingSpace]);

  const content = ready ? (
    <TopicBoard
      {...board}
      header={
        <BoardContext
          radarPending={projectsById.get(projectId)?.radar_pending}
          onRadar={scope !== 'ALL' ? () => openRadar(projectId) : undefined}
          monitor={
            <WorkspaceMonitor
              revision={revision}
              openStatistics={openStatistics}
              space={space.id}
              projectId={projectId}
              cards={filteredCards}
              appearance={appearance}
            />
          }
          name={scope === 'ALL' ? t('allProjects') : projectsById.get(projectId)?.name || t('inspiration')}
          onArchive={openArchive}
          onStatistics={openStatistics}
          onCreate={createTopic}
        />
      }
    />
  ) : (
    <p>{t('spaceLoading')}</p>
  );
  const scheduleWorkspace = {
    ...botProps,
    scheduleTargets: () => Array.from(index.tasksById.values()).flatMap(task=>{
      const topic=index.topicsById.get(task.topic_id);
      if(!topic || task.race_state==='inactive') return [];
      return [{id:task.id,title:task.title,topic:topic.id,project:topic.project_id,
        label:[index.projectsById.get(topic.project_id)?.name,topic.title,task.title].join(' / ')}];
    })
  };
  return (
    <ScheduleWorkspace value={{ ...scheduleWorkspace, reveal: target => botProps.reveal({ ...target, standalone: true }) }}>
    <div ref={workspace} className="desktop-space" data-expanded={expanded} data-bot={botMode}>
      {dialogs}
      {creatingSpace && (
        <WorkspaceEditor
          appearance={appearance}
          close={() => setCreatingSpace(false)}
          openSpace={(created) => {
            props.applySpace(created);
            props.select(created.id);
          }}
        />
      )}
      {menuAccount && (
        <FeishuMenuDialog api={workspaceApi} account={menuAccount} close={() => setMenuAccount('')} />
      )}
      <ProjectNavigation
        resources={'calaBrowser' in window && <ResourceMonitor openSession={openResourceSession} />}
        createTopic={(id) => goToProps.create('', id)}
        spaceNavigation={
          <div className="space-switcher">
            <ChoicePicker
              {...spacePicker}
              action={{ label: t('newSpace'), onClick: () => setCreatingSpace(true) }}
            />
            <button
              aria-label={t('spaceSettings')}
              title={t('spaceSettings')}
              onClick={() => setView('SPACE_SETTINGS')}
            >
              <Settings2 size={16} />
            </button>
          </div>
        }
        spaceId={space.id}
        appearance={appearance}
        counts={counts}
        boardIndex={index}
        progress={progress}
        total={cards.length}
        inspirationId={space.inspiration_id}
        activeScope={scope === space.inspiration_id ? 'INSPIRATION' : scope}
        setActiveScope={showProject}
        activeView={tools.open ? 'TOOLS' : view}
        setActiveView={setView}
        iconRail={!expanded}
        onCollapse={() => setExpanded((value) => !value)}
        openUserSettings={openSettings}
        inspirationIcon={projectsById.get(space.inspiration_id)?.icon}
        openStatistics={openStatistics}
        openProjectSettings={projectSettings}
        projects={projects
          .filter((p) => p.id !== space.inspiration_id)
          .map((p) => ({ ...p, icon: p.icon || '📁' }))}
        addProject={addProject}
      />
      <div className="workspace-toolbar relative z-20">
        <header className="liquid-pane workspace-header">
          <GoTo
            {...goToProps}
            expanded={goTo}
            initialProject={scope === 'ALL' ? 'ALL' : projectId}
            onExpand={() => setGoTo(true)}
            close={() => setGoTo(false)}
            start={quickCreate}
          />
          <Tooltip.Provider delay={280}>
            <WorkspaceNotifications
              appearance={appearance}
              activity={activity}
              openMerge={openMerge}
              openPending={openPending}
              loading={!ready}
            />
            <BotTrigger unread={botUnread} mode={botMode} change={changeBot} />
            {tools.trigger(!inSession || obscured)}
          </Tooltip.Provider>
        </header>
      </div>
      {body({
        obscured,
        statisticsPage: <TokenStatistics {...statistics} />,
        settingsPage: <WorkspaceSettings {...settings} />,
        children: content,
        sessionPage: (
          <div className="session-layer" data-topic-fullscreen={topicFullscreen || undefined}>
            {(session || (topicFullscreen && topicRail)) && (
              <div
                className="topic-fullscreen-shell"
                data-fullscreen={topicFullscreen || undefined}
                data-rail-open={railVisible || undefined}
                data-dragging={draggingRail || undefined}
                style={topicFullscreen ? ({ '--topic-rail-width': railWidth + 'px' } as React.CSSProperties) : undefined}
              >
                {railVisible && topicRail && (
                  <>
                    <TopicSessionRail
                      key={topicRail.topic.id}
                      topic={topicRail.topic}
                      schedules={topicRail.schedules}
                      title={topicRail.title}
                      project={topicRail.project}
                      tasks={topicRail.tasks}
                      rounds={topicRail.rounds}
                      activeTask={topicRail.activeTask}
                      snapshotAt={topicRail.snapshotAt}
                      expansion={topicRail.expansion}
                      api={topicRail.api}
                      refresh={topicRail.refresh}
                      onSelectTask={topicRail.onSelectTask}
                      onAdd={topicRail.onAdd}
                      onBack={closeTopicFullscreen}
                      onSources={topicRail.onSources}
                      onArchived={topicRail.onArchived}
                    />
                    <div
                      className="topic-rail-divider"
                      role="separator"
                      aria-orientation="vertical"
                      aria-label={uiText('resizeTopicSidebar')}
                      aria-valuemin={RAIL_MIN}
                      aria-valuemax={RAIL_MAX}
                      aria-valuenow={railWidth}
                      tabIndex={0}
                      onPointerDown={(e) => {
                        if (e.button !== 0) return;
                        railDragStart.current = { x: e.clientX, width: railWidth };
                        e.currentTarget.setPointerCapture(e.pointerId);
                        setDraggingRail(true);
                      }}
                      onPointerMove={(e) => {
                        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                          updateRailWidth(railDragStart.current.width + (e.clientX - railDragStart.current.x));
                        }
                      }}
                      onPointerUp={(e) => {
                        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                          e.currentTarget.releasePointerCapture(e.pointerId);
                        }
                      }}
                      onLostPointerCapture={() => setDraggingRail(false)}
                      onDoubleClick={() => updateRailWidth(RAIL_DEFAULT)}
                      onKeyDown={(e) => {
                        if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
                          e.preventDefault();
                          updateRailWidth(railWidth + (e.key === 'ArrowRight' ? 12 : -12));
                        } else if (e.key === 'Home' || e.key === 'End') {
                          e.preventDefault();
                          updateRailWidth(e.key === 'Home' ? RAIL_MIN : RAIL_MAX);
                        }
                      }}
                    />
                  </>
                )}
                <div className="topic-fullscreen-main">
                  {session ? (
                    <SessionPage
                      {...session}
                      files={filePanels.get(activeTask)}
                      key={session.searchHit ? JSON.stringify(session.searchHit) : session.raceView?.round.race.id ?? activeTask}
                      paired={paired}
                      onTools={setToolsTask}
                      closeBot={() => setBot(undefined)}
                      obscured={obscured}
                      topicRail={{
                        open: railVisible,
                        badge: railBadge,
                        toggle: toggleTopicRail,
                        defaultExplorer,
                        onExplorerPreference: setExplorerPreference,
                        onExpandedChange: setSessionExpanded,
                        onComparingChange: setRaceComparing,
                      }}
                    />
                  ) : (
                    topicRail && <EmptyTopicPane title={topicRail.title} onAdd={() => topicRail.onAdd()} />
                  )}
                </div>
              </div>
            )}
          </div>
        ),
      })}
      <CalaBot
        {...scheduleWorkspace}
        mode={botMode}
        change={changeBot}
        voice={voice}
        voiceSettings={() => {
          setBot(undefined);
          botProps.voiceSettings();
        }}
      />
    </div>
    </ScheduleWorkspace>
  );
}
