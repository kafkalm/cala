import React, { useCallback, useId, useMemo, useRef, useState } from 'react';
import { Collapsible } from '@base-ui/react/collapsible';
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  CircleDashed,
  Clock3,
  Diamond,
  Folder,
  Layers,
  ListChecks,
  ListTree,
  MessageCircleQuestion,
  Monitor,
  MoreHorizontal,
  Plus,
  Search,
  ShieldCheck,
  TriangleAlert,
  Trophy,
  UsersRound,
  X,
} from 'lucide-react';
import type { WorkspaceApi } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { currentLocale, uiText } from '../../i18n';
import { compactNumber, duration } from '../../i18n/format';
import { useSelectionMotion } from '../../ui/useSelectionMotion';
import { useTextSelectionGesture } from '../../ui/useTextSelectionGesture';
import { gitPresentation } from '../../shared/monitor/MergeQueue';
import { boardTaskStatus, gitSessions, isUnread, latestSession, type Snapshot } from '../../shared/spaces/boardModel';
import { AgentIcon } from '../../shared/topics/AgentPicker';
import { raceAgentDescription } from '../../shared/topics/CardExtensions';
import { GitActions, type GitSelection } from '../../shared/topics/GitActions';
import { checkState } from '../../shared/topics/RaceChecks';
import { raceLabel } from '../../shared/topics/RaceFields';
import { RaceBadge, statusText } from '../../shared/topics/RaceRoster';
import { directoryRows } from '../../shared/topics/SessionDirectory';
import { TopicActions, type TopicMenuAnchor } from '../../shared/topics/TopicActions';
import { TopicSources } from '../../shared/topics/TopicSources';
import type { ExecutionTask } from '../../shared/topics/TopicExecutionCard';
import {
  complete,
  nodeKey,
  orderSessions,
  raceAttention,
  raceStatus,
  sessionTree,
  type BoardRace,
  type SessionNode,
} from '../../shared/topics/raceBoard';
import { entryLabel, taskHeading } from '../../shared/topics/raceDraft';
import { formatTaskPreview, previewState } from '../../shared/topics/taskPreview';

export type RailSelectOptions = {
  attention?: boolean;
  compare?: boolean;
  checks?: boolean;
  chatOnly?: boolean;
};

export type TopicRailProps = {
  topic: Snapshot['topics'][number];
  title: string;
  project?: { name: string; icon?: string | null };
  tasks: ExecutionTask[];
  schedules?: React.ReactNode;
  rounds?: { ordinary: ExecutionTask[]; current: BoardRace[]; history: BoardRace[] };
  activeTask: string;
  snapshotAt?: number;
  expansion: Map<string, boolean>;
  api: WorkspaceApi;
  refresh: () => Promise<void>;
  onSelectTask: (task: ExecutionTask, opts?: RailSelectOptions) => void;
  onAdd: (source?: ExecutionTask) => void;
  onBack: () => void;
  onSources: () => void;
  onArchived: () => void;
};

export function TopicSessionRail({
  topic,
  title,
  schedules,
  project,
  tasks,
  rounds,
  activeTask,
  snapshotAt,
  expansion,
  api,
  refresh,
  onSelectTask,
  onAdd,
  onBack,
  onSources,
  onArchived,
}: TopicRailProps) {
  const [anchor, setAnchor] = useState<TopicMenuAnchor>();
  const [selection, select] = useState<GitSelection>();
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<'all' | 'attention' | 'working'>('all');
  const [held, setHeld] = useState<string[]>();
  const searchInput = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const filterId = useId();
  const filterTabsRef = useSelectionMotion<HTMLDivElement>(filter, '[aria-pressed=true]');
  const titleSelection = useTextSelectionGesture();

  const visible = rounds ? [...rounds.ordinary, ...rounds.current.flatMap((r) => r.groups.flat())] : tasks;
  const races = rounds ? [...rounds.current, ...rounds.history] : [];
  const { top, branches } = useMemo(() => sessionTree(tasks, races), [tasks, races]);
  const progress =
    visible.length > 1 && !(rounds?.current.length === 1 && !rounds.ordinary.length)
      ? visible.filter((task) => boardTaskStatus(task) === 'completed').length + '/' + visible.length
      : null;

  const shared = gitSessions(tasks);
  const checkout = topic.git && topic.git.state !== 'checking' && topic.git.state !== 'unknown' ? shared : [];
  const finishedSessions = checkout.filter((task) => task.status === 'completed');
  const finishedIds = new Set(finishedSessions.map((task) => task.id));
  const receiver = latestSession(finishedSessions);
  const topicGit = gitPresentation(topic.git);

  const selected = selection && tasks.find((task) => task.id === selection.id);
  const selectedId = selected && workspaceRef(selected.id).id;
  const canFork = selected?.status === 'completed' && selected.race_state !== 'inactive' && topic.device?.state !== 'offline';
  const canDelete =
    !!selected &&
    !!selectedId &&
    !selection?.whole &&
    topic.device?.state !== 'offline' &&
    !selected.orchestration_id &&
    !selected.orchestrate &&
    !selected.race_state &&
    ['queued', 'completed', 'failed', 'interrupted'].includes(selected.status) &&
    !races.some(({ race }) => race.roots.includes(selectedId)) &&
    !branches.has(selectedId) &&
    !tasks.some((task) => task.fork_from === selectedId);

  const showSearch = tasks.length > 6;
  const locale = currentLocale();
  const flatRows = useMemo(
    () => (showSearch ? directoryRows(topic, tasks, races) : []),
    [showSearch, topic, tasks, races, locale],
  );
  const term = query.trim().toLocaleLowerCase();
  const filtering = showSearch && (Boolean(term) || filter !== 'all');
  const matchedRows = useMemo(
    () => (term ? flatRows.filter((row) => row.text.includes(term)) : flatRows),
    [flatRows, term],
  );
  const filteredRows = useMemo(
    () => (filter === 'all' ? matchedRows : matchedRows.filter((row) => row.state === filter)),
    [matchedRows, filter],
  );

  const sortedTop = useMemo(() => orderSessions(top, branches), [top, branches]);
  const displayTop = useMemo(() => {
    if (!held) return sortedTop;
    const remaining = new Map(sortedTop.map((node) => [nodeKey(node), node]));
    const rows: SessionNode[] = [];
    for (const key of held) {
      const node = remaining.get(key);
      if (node) rows.push(node);
      remaining.delete(key);
    }
    rows.push(...remaining.values());
    return rows;
  }, [sortedTop, held]);

  const pinOrder = useCallback(() => {
    if (!held) setHeld(displayTop.map(nodeKey));
  }, [held, displayTop]);

  const releaseOrder = useCallback((el: HTMLElement) => {
    if (!el.scrollTop && !el.matches(':hover,:focus-within')) setHeld(undefined);
  }, []);

  function moveFocus(current: HTMLElement, delta: 1 | -1) {
    const root = scrollRef.current;
    if (!root) return;
    const items = Array.from(root.querySelectorAll<HTMLButtonElement>('[data-rail-task]:not(:disabled)'));
    const idx = items.indexOf(current as HTMLButtonElement);
    if (idx < 0) return;
    const next = items[(idx + delta + items.length) % items.length];
    next?.focus();
    next?.scrollIntoView({ block: 'nearest' });
  }

  function renderTaskRow(
    task: ExecutionTask,
    { child = false, history = false, entry, adopted = false }: { child?: boolean; history?: boolean; entry?: number; adopted?: boolean } = {},
  ): React.ReactNode {
    const agent = raceAgentDescription(task);
    const status = boardTaskStatus(task);
    const current = activeTask === task.id;
    const unread = isUnread(task) && !current;
    const state = previewState(status);
    const StateIcon =
      state === 'done'
        ? CheckCircle2
        : state === 'working'
          ? CircleDashed
          : state === 'attention' || state === 'issue'
            ? Diamond
            : Circle;
    const waiting =
      task.attention?.since != null && snapshotAt != null
        ? Math.max(0, snapshotAt - task.attention.since)
        : task.timing?.waiting_ms;
    const label = {
      done: uiText('boardDone'),
      working: uiText('boardWorking'),
      attention: uiText('needsYou'),
      issue: uiText('interrupted'),
      idle: uiText('ready'),
    }[state];
    const needsAction = state === 'attention' || state === 'issue';
    const ActionIcon =
      state === 'issue'
        ? TriangleAlert
        : task.status === 'waiting_for_approval'
          ? ShieldCheck
          : MessageCircleQuestion;
    const actionText =
      state === 'issue'
        ? task.status === 'failed'
          ? uiText('viewFailure')
          : uiText('viewInterruption')
        : task.attention?.manual
          ? uiText('replyLater')
          : task.attention?.kind === 'unknown'
            ? uiText('pendingVerification')
            : task.attention?.title ||
              (task.status === 'waiting_for_approval' ? uiText('reviewRequest') : uiText('answerQuestion'));

    const team = branches.get(workspaceRef(task.id).id);
    const identity = [agent.name, agent.modelEffort].filter(Boolean).join(' · ');
    const name = adopted ? label : entry != null && !task.fork_from ? identity : taskHeading(task, entry, topic);
    const titleText = entry == null ? name : task.title + ' · ' + agent.full;
    const preview = formatTaskPreview(task, state, needsAction ? actionText : undefined);
    const modelLabel = agent.model && agent.model !== 'default' ? agent.model : agent.name;
    const modelSummary = [modelLabel, agent.effortName].filter(Boolean).join(' · ');
    const canMenu = !history && task.race_state !== 'inactive';

    function openMenu(target: HTMLElement) {
      select({ anchor: target, id: task.id, whole: false });
    }
    function onContextMenu(e: React.MouseEvent<HTMLElement>) {
      if (!canMenu || e.defaultPrevented) return;
      e.preventDefault();
      openMenu((e.target as Element).closest('button') || e.currentTarget);
    }

    const rowButton = (
      <button
        type="button"
        className="topic-rail-row-btn"
        data-rail-task={task.id}
        data-board-task={task.id}
        data-compact-child={child || undefined}
        aria-current={current || undefined}
        title={[titleText, modelSummary, label].filter(Boolean).join(' · ')}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault();
            moveFocus(e.currentTarget, e.key === 'ArrowDown' ? 1 : -1);
          } else if (canMenu && (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) {
            e.preventDefault();
            openMenu(e.currentTarget);
          }
        }}
        onClick={() => onSelectTask(task, { attention: needsAction, chatOnly: true })}
      >
        <span className="topic-rail-row-head">
          {entry != null && !adopted ? (
            <RaceBadge index={entry} status={status} />
          ) : needsAction ? (
            <ActionIcon size={13} className="topic-rail-status-icon" aria-label={label} />
          ) : team ? (
            <UsersRound size={13} className="topic-rail-status-icon" aria-label={uiText('collaborate') + ' · ' + label} />
          ) : (
            <StateIcon size={13} className="topic-rail-status-icon" aria-label={label} />
          )}
          <span className="topic-rail-row-name">{name}</span>
          {unread && <span className="topic-rail-unread-dot" role="img" aria-label={uiText('unread')} />}
        </span>
        {!child && (
          <span className="topic-rail-row-sub" data-action={needsAction || undefined}>
            {needsAction ? (
              <>
                <span className="topic-rail-row-sub-text">
                  {state === 'issue' && preview ? preview.text : actionText}
                </span>
                {state === 'attention' && waiting != null && (
                  <span className="topic-rail-wait">{duration(waiting)}</span>
                )}
                <ArrowRight size={11} aria-hidden="true" />
              </>
            ) : state === 'working' && preview ? (
              <>
                <AgentIcon agent={agent.agent} size={12} />
                <span className="topic-rail-row-sub-text">{preview.text}</span>
              </>
            ) : (
              <>
                <AgentIcon agent={agent.agent} size={12} />
                <span className="topic-rail-row-sub-text">{modelSummary}</span>
              </>
            )}
          </span>
        )}
      </button>
    );

    const more = canMenu && (
      <button
        type="button"
        className="topic-rail-more"
        aria-haspopup="menu"
        aria-label={uiText('sessionActions') + ' · ' + titleText}
        onClick={(e) => {
          e.stopPropagation();
          openMenu(e.currentTarget);
        }}
      >
        <MoreHorizontal size={14} />
      </button>
    );

    if (!team || !team.length) {
      return (
        <div
          key={task.id}
          className="topic-rail-row"
          data-state={state}
          data-current={current || undefined}
          data-unread={unread || undefined}
          data-child={child || undefined}
          data-entry={(entry != null && !adopted) || undefined}
          onContextMenu={onContextMenu}
        >
          {rowButton}
          {more}
        </div>
      );
    }

    const workers = team.flatMap((node) =>
      'task' in node ? [node.task] : node.round.race.decision ? [] : node.round.groups.flat(),
    );
    const pending = history ? undefined : raceAttention(workers);
    const completedCount = workers.filter((t) => t.status === 'completed').length;
    const teamState = pending
      ? boardTaskStatus(pending) === 'failed' || boardTaskStatus(pending) === 'interrupted'
        ? 'issue'
        : 'attention'
      : workers.some((t) => ['running', 'queued'].includes(boardTaskStatus(t)))
        ? 'working'
        : workers.length > 0 && completedCount === workers.length
          ? 'done'
          : 'idle';
    const childActive = workers.some((t) => t.id === activeTask);

    return (
      <Collapsible.Root
        key={task.id}
        className="topic-rail-row topic-rail-team"
        data-state={state}
        data-current={current || undefined}
        data-unread={unread || undefined}
        data-entry={(entry != null && !adopted) || undefined}
        defaultOpen={expansion.get(task.id) ?? childActive}
        onOpenChange={(open) => {
          if (open) expansion.set(task.id, true);
          else expansion.delete(task.id);
        }}
        onContextMenu={onContextMenu}
      >
        <div className="topic-rail-team-head">
          {rowButton}
          {more}
        </div>
        <Collapsible.Trigger
          className="topic-rail-sub-toggle"
          data-team-state={teamState}
          aria-label={uiText('subSessions') + ' · ' + titleText}
        >
          <ListTree size={12} className="topic-rail-sub-icon" aria-hidden="true" />
          <span className="topic-rail-sub-label">{uiText('subSessions')}</span>
          {!!workers.length && (
            <span className="topic-rail-sub-count">
              {completedCount}/{workers.length}
            </span>
          )}
          <ChevronDown size={13} className="topic-rail-sub-chevron" aria-hidden="true" />
        </Collapsible.Trigger>
        {pending && (
          <button
            type="button"
            className="topic-rail-pending-child"
            onClick={() => onSelectTask(pending, { attention: true, chatOnly: true })}
          >
            <Diamond size={12} />
            <span>{pending.attention?.title || pending.title}</span>
            <ArrowRight size={12} />
          </button>
        )}
        <Collapsible.Panel className="topic-rail-branch">
          <div className="topic-rail-children">
            {orderSessions(team, branches).map((node) => renderNode(node, true, history))}
          </div>
        </Collapsible.Panel>
      </Collapsible.Root>
    );
  }

  function renderRaceRound(round: BoardRace, child = false): React.ReactNode {
    const { race, groups, continuation } = round;
    const decided = Boolean(race.decision);
    const total = groups.length;
    const done = groups.filter(complete).length;
    const label = raceLabel(race.kind);
    const winner = continuation == null ? undefined : groups[continuation]?.[0];
    const hasActiveEntry = groups.some((g) => g.some((t) => t.id === activeTask));
    const compareTarget =
      groups.find((g) => g.some((t) => t.id === activeTask))?.[0] || groups.find((g) => g[0])?.[0];

    if (decided) {
      const resultText =
        race.decision === 'original'
          ? uiText('noSelection')
          : uiText('selected') + entryLabel(race.roots.indexOf(race.decision!));
      return (
        <div key={race.id + ':done'} className="topic-rail-race" data-decided="true" data-child={child || undefined}>
          {winner && renderTaskRow(winner, { child, entry: continuation, adopted: true })}
          <Collapsible.Root
            defaultOpen={expansion.get(race.id + ':done') ?? hasActiveEntry}
            onOpenChange={(open) => {
              if (open) expansion.set(race.id + ':done', true);
              else expansion.delete(race.id + ':done');
            }}
          >
            <Collapsible.Trigger className="topic-rail-race-bar">
              <Trophy size={12} aria-hidden="true" />
              <span className="topic-rail-race-label">{label}</span>
              <span className="topic-rail-race-result">{resultText}</span>
              <ChevronRight size={13} className="topic-rail-race-chevron" aria-hidden="true" />
            </Collapsible.Trigger>
            <Collapsible.Panel className="topic-rail-race-panel">
              <div className="topic-rail-race-entries">
                {groups.map(([root], i) => {
                  if (!root || race.roots[i] === race.decision) return null;
                  return renderTaskRow(root, { child, history: true, entry: i });
                })}
              </div>
            </Collapsible.Panel>
          </Collapsible.Root>
        </div>
      );
    }

    const passed = race.acceptance
      ? race.roots.filter((root) => checkState(race.acceptance!, root) === 'passed').length
      : 0;
    const attentionList = groups.map(raceAttention);

    return (
      <div key={race.id} className="topic-rail-race" data-child={child || undefined}>
        <div className="topic-rail-race-head">
          <span className="topic-rail-race-title">
            <Trophy size={12} aria-hidden="true" />
            <span>{label}</span>
            <span className="topic-rail-race-count">
              {done}/{total}
            </span>
          </span>
          {compareTarget && (
            <button
              type="button"
              className="topic-rail-compare"
              onClick={() => onSelectTask(compareTarget, { compare: true })}
            >
              {uiText('compareRace')}
            </button>
          )}
        </div>
        {race.acceptance && compareTarget && (
          <button
            type="button"
            className="topic-rail-checks"
            onClick={() => onSelectTask(compareTarget, { checks: true })}
          >
            <span>
              {uiText('acceptance')} · {passed}/{total}
            </span>
            <ChevronRight size={12} aria-hidden="true" />
          </button>
        )}
        <div className="topic-rail-race-entries">
          {groups.map((group, i) => {
            const root = group[0];
            if (!root) return null;
            const alert = attentionList[i];
            const status = raceStatus(group, alert);
            const current = group.some((t) => t.id === activeTask);
            const unread = group.some(isUnread) && !current;
            const agent = raceAgentDescription(root);
            const entryTitle = [agent.name, agent.modelEffort].filter(Boolean).join(' · ');
            const state = previewState(status);
            const needsAction = state === 'attention' || state === 'issue';
            return (
              <button
                key={root.id}
                type="button"
                className="topic-rail-race-entry"
                data-rail-task={root.id}
                data-board-task={root.id}
                data-state={state}
                data-current={current || undefined}
                data-unread={unread || undefined}
                aria-current={current || undefined}
                title={[entryLabel(i), agent.full, statusText(status)].filter(Boolean).join(' · ')}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                    e.preventDefault();
                    moveFocus(e.currentTarget, e.key === 'ArrowDown' ? 1 : -1);
                  }
                }}
                onClick={() =>
                  onSelectTask(alert || root, { attention: Boolean(alert), chatOnly: true })
                }
              >
                <span className="topic-rail-race-entry-main">
                  <RaceBadge index={i} status={status} />
                  <span className="topic-rail-row-name">{entryTitle}</span>
                  {unread && <span className="topic-rail-unread-dot" role="img" aria-label={uiText('unread')} />}
                </span>
                {needsAction && alert && (
                  <span className="topic-rail-row-sub" data-action="true">
                    <span className="topic-rail-row-sub-text">
                      {alert.attention?.title || statusText(status)}
                    </span>
                    <ArrowRight size={11} aria-hidden="true" />
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>
    );
  }

  function renderNode(node: SessionNode, child = false, history = false): React.ReactNode {
    if ('task' in node) return renderTaskRow(node.task, { child, history });
    return renderRaceRound(node.round, child);
  }

  const deviceOffline = topic.device?.state === 'offline' || topic.device?.state === 'unauthorized';
  const hasFooter = Boolean(topic.device?.name || topic.timing?.elapsed_ms != null || topic.usage?.total_tokens != null);

  return (
    <aside className="topic-fullscreen-rail" aria-label={title}>
      <div className="topic-rail-topbar">
        <button
          type="button"
          className="session-back topic-rail-back"
          aria-label={uiText('backToBoard')}
          title={uiText('backToBoard')}
          onClick={onBack}
        >
          <ArrowLeft size={16} strokeWidth={1.8} />
        </button>
        {project && (
          <span className="topic-rail-project" title={project.name}>
            <span className="topic-rail-project-icon" aria-hidden="true">
              {project.icon || <Folder size={13} />}
            </span>
            <span className="topic-rail-project-name">{project.name}</span>
          </span>
        )}
        <div className="topic-rail-topbar-actions">
          {schedules}
          <button
            type="button"
            className="topic-rail-icon-btn"
            aria-label={uiText('addTask')}
            title={uiText('addTask')}
            onClick={() => onAdd()}
          >
            <Plus size={15} />
          </button>
          <TopicActions
            anchor={anchor}
            closeContext={() => setAnchor(undefined)}
            canReview={shared.length > 0}
            onArchived={onArchived}
            onSources={onSources}
            topic={topic}
            api={api}
            refresh={refresh}
            startable={!tasks.length || tasks.some((t) => t.status === 'queued')}
          />
        </div>
      </div>

      <div className="topic-rail-header">
        <div className="topic-rail-heading-row">
          <h2
            className="topic-rail-title"
            title={title}
            onPointerDown={titleSelection.onPointerDown}
          >
            {title}
          </h2>
          {progress && (
            <span className="topic-rail-progress" title={progress + ' ' + uiText('progressDone')}>
              <ListChecks size={12} aria-hidden="true" />
              {progress}
            </span>
          )}
        </div>
        {(topicGit || Boolean(topic.source_summary?.target_count)) && (
          <div className="topic-rail-context-strip">
            {topicGit &&
              (receiver ? (
                <button
                  type="button"
                  className="topic-rail-git"
                  data-tone={topicGit.tone}
                  onClick={(e) => select({ anchor: e.currentTarget, id: receiver.id, whole: true })}
                >
                  <span>{topicGit.text}</span>
                  <ChevronDown size={11} aria-hidden="true" />
                </button>
              ) : (
                <span className="topic-rail-git" data-tone={topicGit.tone}>
                  {topicGit.text}
                </span>
              ))}
            <TopicSources topic={topic.id} summary={topic.source_summary} api={api} refresh={refresh} />
          </div>
        )}
      </div>

      {showSearch && (
        <div className="topic-rail-search-wrap">
          <label className="topic-rail-search">
            <Search size={13} aria-hidden="true" />
            <input
              ref={searchInput}
              value={query}
              aria-label={uiText('searchSessions')}
              placeholder={uiText('searchSessions')}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape' && query) {
                  e.stopPropagation();
                  setQuery('');
                }
              }}
            />
            {query && (
              <button
                type="button"
                aria-label={uiText('clearSearch')}
                onClick={() => {
                  setQuery('');
                  searchInput.current?.focus();
                }}
              >
                <X size={12} />
              </button>
            )}
          </label>
          <div className="topic-rail-filters" ref={filterTabsRef} id={filterId}>
            {(
              [
                ['all', 'all'],
                ['attention', 'sessionsAttention'],
                ['working', 'sessionsWorking'],
              ] as const
            ).map(([key, labelKey]) => {
              const count = key === 'all' ? matchedRows.length : matchedRows.filter((row) => row.state === key).length;
              return (
                <button
                  key={key}
                  type="button"
                  aria-pressed={filter === key}
                  onClick={() => setFilter(key)}
                >
                  {uiText(labelKey)}
                  <span>{count}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div
        ref={scrollRef}
        className="topic-rail-scroll scrollbar-thin"
        onMouseEnter={pinOrder}
        onMouseLeave={(e) => releaseOrder(e.currentTarget)}
        onFocus={pinOrder}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget) && !e.currentTarget.scrollTop) setHeld(undefined);
        }}
        onScroll={(e) => {
          if (e.currentTarget.scrollTop) pinOrder();
          else releaseOrder(e.currentTarget);
        }}
      >
        {filtering ? (
          filteredRows.length ? (
            <div className="topic-rail-tree">
              {filteredRows.map(({ task, name, context, agent, state }) => {
                const status = boardTaskStatus(task);
                const current = activeTask === task.id;
                const unread = isUnread(task) && !current;
                const Icon =
                  state === 'attention'
                    ? Diamond
                    : status === 'completed'
                      ? CheckCircle2
                      : status === 'running'
                        ? CircleDashed
                        : Circle;
                return (
                  <div
                    key={task.id}
                    className="topic-rail-row"
                    data-state={state}
                    data-current={current || undefined}
                    data-unread={unread || undefined}
                  >
                    <button
                      type="button"
                      className="topic-rail-row-btn"
                      data-rail-task={task.id}
                      data-board-task={task.id}
                      aria-current={current || undefined}
                      title={[name, context, agent.title].filter(Boolean).join(' · ')}
                      onKeyDown={(e) => {
                        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                          e.preventDefault();
                          moveFocus(e.currentTarget, e.key === 'ArrowDown' ? 1 : -1);
                        }
                      }}
                      onClick={() => onSelectTask(task, { attention: state === 'attention', chatOnly: true })}
                    >
                      <span className="topic-rail-row-head">
                        <Icon size={13} className="topic-rail-status-icon" aria-hidden="true" />
                        <span className="topic-rail-row-name">{name}</span>
                        {unread && <span className="topic-rail-unread-dot" role="img" aria-label={uiText('unread')} />}
                      </span>
                      <span className="topic-rail-row-sub">
                        <span className="topic-rail-row-sub-text">
                          {context ? (context.includes(agent.name) ? context : agent.name + ' · ' + context) : agent.title}
                        </span>
                      </span>
                    </button>
                  </div>
                );
              })}
            </div>
          ) : (
            <p className="topic-rail-empty" role="status">
              {uiText('noResults')}
            </p>
          )
        ) : displayTop.length ? (
          <div className="topic-rail-tree">{displayTop.map((node) => renderNode(node))}</div>
        ) : (
          <div className="topic-rail-empty-list">
            <button type="button" className="settings-button" onClick={() => onAdd()}>
              <Plus size={14} />
              {uiText('addTask')}
            </button>
          </div>
        )}
      </div>

      {hasFooter && (
        <footer className="topic-rail-footer" data-offline={deviceOffline || undefined}>
          {topic.device?.name && (
            <span className="topic-rail-foot-item topic-rail-foot-device" title={topic.device.name}>
              <Monitor size={11} aria-hidden="true" />
              <span>{topic.device.name}</span>
            </span>
          )}
          {topic.timing?.elapsed_ms != null && (
            <span className="topic-rail-foot-item">
              <Clock3 size={11} aria-hidden="true" />
              <span>{duration(topic.timing.elapsed_ms)}</span>
            </span>
          )}
          {topic.usage?.total_tokens != null && (
            <span className="topic-rail-foot-item">
              <Layers size={11} aria-hidden="true" />
              <span>{compactNumber(topic.usage.total_tokens)}</span>
            </span>
          )}
        </footer>
      )}

      {selection && selected && (
        <GitActions
          key={selected.id}
          canDelete={canDelete}
          onFork={
            canFork
              ? () => {
                  select(undefined);
                  onAdd(selected);
                }
              : undefined
          }
          session={selected}
          selection={selection}
          name={taskHeading(selected, undefined, topic)}
          git={finishedIds.has(selected.id) ? topic.git : undefined}
          api={api}
          refresh={refresh}
          enabled={finishedIds.has(selected.id) && topic.device?.state !== 'offline'}
          running={checkout.filter((t) => t.status === 'running').length}
          close={() => select(undefined)}
        />
      )}
    </aside>
  );
}

export function EmptyTopicPane({ title, onAdd }: { title: string; onAdd: () => void }) {
  return (
    <section className="session-page topic-fullscreen-empty" data-expanded="true" aria-label={title}>
      <div className="topic-fullscreen-empty-inner">
        <h2>{title}</h2>
        <button type="button" className="settings-primary" onClick={onAdd}>
          <Plus size={15} aria-hidden="true" />
          <span>{uiText('addTask')}</span>
        </button>
      </div>
    </section>
  );
}
