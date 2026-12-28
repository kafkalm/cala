import {DesktopDiscussion} from '../session/DesktopDiscussion';
import { FeishuMenuDialog } from '../../shared/settings/ConnectDialog';
import { workspaceApi } from '../../api/workspace';
import { WorkspaceEditor } from './WorkspaceEditor';
import { dictate } from '../session/dictation';
import { clickMatches, matches } from '../../shared/shortcuts';
import { dictation } from '../bot/ShortcutSetting';
import { useState, useLayoutEffect, useEffect, useEffectEvent } from 'react';
import { Tooltip } from '@base-ui/react/tooltip';
import { Settings2 } from 'lucide-react';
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
import { CalaBot, BotTrigger } from '../bot/CalaBot';

const boardScroll = { selector: '.stage-cards,.stage-grid', fallback: '.board-overflow-trigger' };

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
    route,
    receiveTasks: filePanels.receive,
    fullscreenClick: event => clickMatches('fullscreen', event),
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
  const inSession = Boolean(selectedTask && view === 'KANBAN');
  const obscured = tools.open || botMode === 'full';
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
  return (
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
          <div className="session-layer">
            {session && (
              <SessionPage
                {...session}
                files={filePanels.get(activeTask)}
                key={session.searchHit ? JSON.stringify(session.searchHit) : session.raceView?.round.race.id ?? activeTask}
                paired={paired}
                onTools={setToolsTask}
                closeBot={() => setBot(undefined)}
                obscured={obscured}
              />
            )}
          </div>
        ),
      })}
      <CalaBot
        {...botProps}
        mode={botMode}
        change={changeBot}
        voice={voice}
        voiceSettings={() => {
          setBot(undefined);
          botProps.voiceSettings();
        }}
      />
    </div>
  );
}
