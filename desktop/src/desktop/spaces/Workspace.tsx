import { FeishuMenuDialog } from '../../shared/settings/ConnectDialog';
import { workspaceApi } from '../../api/workspace';
import { WorkspaceEditor } from './WorkspaceEditor';
import { dictation } from '../bot/ShortcutSetting';
import { useState, useLayoutEffect, useEffect } from 'react';
import { Settings2 } from 'lucide-react';
import { useWorkspaceRoute } from '../../shared/spaces/useWorkspaceRoute';
import { ProjectNavigation } from '../projects/ProjectNavigation';
import { WorkspaceNotifications } from '../monitor/WorkspaceNotifications';
import { WorkspaceMonitor } from '../monitor/WorkspaceMonitor';
import type { BotMode } from '../../shared/bot/model';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { useAppearance } from '../../useAppearance';
import { useWorkspace } from '../../shared/spaces/useWorkspace';
import type { WorkspaceProps } from '../../shared/spaces/SpaceWorkspace';
import { BoardContext } from '../../shared/topics/TopicActions';
import { TopicBoard } from '../topics/TopicBoard';
import { GoTo } from '../navigation/GoTo';
import { SessionPage } from '../session/SessionPage';
import { WorkspaceSettings } from '../settings/WorkspaceSettings';
import { TokenStatistics } from '../monitor/TokenStatistics';
import { CalaBot, BotTrigger } from '../bot/CalaBot';

const boardScroll = { selector: '.stage-cards,.stage-grid', fallback: '.board-overflow-trigger' };

export function DesktopWorkspace(props: WorkspaceProps) {
  const { space } = props;
  const appearance = useAppearance();
  const { t } = appearance;
  const route = useWorkspaceRoute();
  const [bot, setBot] = useState<BotMode>();
  // A sidebar click can select the same page that's already behind the Bot.
  function showWorkspace() {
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
    scope,
    activeTask,
    projectId,
    index,
    selectedTask,
    spacePicker,
    goTo,
    setGoTo,
    goToProps,
    quickCreate,
    botProps,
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
    queue,
    openMerge,
    pending,
    openPending,
    filteredCards,
    projectSettings,
  } = useWorkspace(props, appearance, {
    route,
    scroll: boardScroll,
    canConfigureProject: true,
    projectTrigger: '#project-scopes .project-row:is([aria-current=page],[data-current])',
    clientSettings: { bot_dictation: dictation },
    onNavigate: showWorkspace,
    reveal: () => setBot('side'),
  });
  const { counts, cards, projects, projectsById } = index;
  const paired = bot === 'side';
  const toolsPriority = paired && !!toolsTask && toolsTask === activeTask && view === 'KANBAN';
  const botMode = toolsPriority ? undefined : bot;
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
  useEffect(() => {
    function speak() {
      if (creatingSpace || editor || document.querySelector('[aria-modal=true],[role=dialog]')) return;
      setGoTo(false);
      setVoice((n) => n + 1);
    }
    const unregister = window.calaBotShortcut?.(speak);
    const shortcut = (e: KeyboardEvent) => {
      if (
        creatingSpace ||
        editor ||
        e.isComposing ||
        e.defaultPrevented ||
        e.repeat ||
        e.altKey ||
        !(e.metaKey || e.ctrlKey) ||
        e.key.toLowerCase() !== 'k'
      )
        return;
      if (
        document.querySelector('[aria-modal=true],[role=dialog]') ||
        (e.target instanceof Element && e.target.closest('.xterm'))
      )
        return;
      if (e.shiftKey) {
        e.preventDefault();
        speak();
        return;
      }
      e.preventDefault();
      workspace.current?.querySelector<HTMLInputElement>('.goto-command input')?.focus({ preventScroll: true });
      setGoTo(true);
    };
    window.addEventListener('keydown', shortcut);
    return () => {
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
          onCreate={scope !== 'ALL' ? () => goToProps.create('', projectId) : undefined}
        />
      }
    />
  ) : (
    <p>{t('spaceLoading')}</p>
  );
  return (
    <div
      ref={workspace}
      data-session={Boolean(selectedTask && view === 'KANBAN')}
      data-theme={appearance.darkMode ? 'dark' : 'light'}
      className="workspace-app desktop-app space-workspace relative flex flex-col overflow-hidden"
    >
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
      <div className="workspace-layout" data-expanded={expanded} data-bot={botMode}>
        <ProjectNavigation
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
          total={cards.length}
          inspirationId={space.inspiration_id}
          activeScope={scope === space.inspiration_id ? 'INSPIRATION' : scope}
          setActiveScope={showProject}
          activeView={view}
          setActiveView={setView}
          iconRail={!expanded}
          onCollapse={() => setExpanded((value) => !value)}
          openUserSettings={() => setView('GENERAL_SETTINGS')}
          openProjectRadar={openRadar}
          openStatistics={openStatistics}
          openProjectSettings={projectSettings}
          projects={projects
            .filter((p) => p.id !== space.inspiration_id)
            .map((p) => ({ ...p, icon: p.icon || '📁' }))}
          addProject={addProject}
        />
        <div className="workspace-toolbar relative z-20">
          <header className="liquid-pane workspace-header h-12 px-4 flex items-center gap-3">
            <GoTo
              {...goToProps}
              expanded={goTo}
              initialProject={scope === 'ALL' ? 'ALL' : projectId}
              onExpand={() => setGoTo(true)}
              close={() => setGoTo(false)}
              start={quickCreate}
            />
            <BotTrigger mode={botMode} change={setBot} />
            <WorkspaceNotifications
              appearance={appearance}
              queue={queue}
              openMerge={openMerge}
              pending={pending}
              openPending={openPending}
              loading={!ready}
            />
          </header>
        </div>
        {body({
          obscured: botMode === 'full',
          statisticsPage: <TokenStatistics {...statistics} />,
          settingsPage: <WorkspaceSettings {...settings} />,
          children: content,
          sessionPage: session && (
            <SessionPage
              {...session}
              key={activeTask}
              paired={paired}
              onTools={setToolsTask}
              closeBot={() => setBot(undefined)}
              obscured={botMode === 'full'}
            />
          ),
        })}
        <CalaBot
          {...botProps}
          mode={botMode}
          change={setBot}
          voice={voice}
          voiceSettings={() => {
            setBot(undefined);
            botProps.voiceSettings();
          }}
        />
      </div>
    </div>
  );
}
