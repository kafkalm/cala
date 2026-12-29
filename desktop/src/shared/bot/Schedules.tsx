import { useEffect, useMemo, useRef, useState } from 'react';
import { Switch } from '@base-ui/react/switch';
import {
  Archive,
  CalendarClock,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  FileText,
  Folder,
  LoaderCircle,
  MessageSquare,
  Pencil,
  Play,
  Plus,
  Trash2,
} from 'lucide-react';
import { currentLocale, uiText as t } from '../../i18n';
import { newId } from '../../ui/newId';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import { type Controls, type Navigation, type Schedule, type State, status, stamp, timeZone } from './model';
import { Choice, CollectionHeader, End, SearchBox, useList } from './lists';
import { TooltipButton } from '../../ui/TooltipButton';
import { ProjectLabel } from '../../ui/ProjectLabel';

type ScheduleNav = Pick<Navigation, 'inspect' | 'refresh' | 'jump' | 'latest' | 'reveal'>;
export type ScheduleControls = Pick<Controls, 'workspace' | 'revision' | 'agent'> & { nav: ScheduleNav };
const week = [1, 2, 3, 4, 5, 6, 7];
const weekdays = week.slice(0, 5);
const weekends = week.slice(5);
// Keep a retry bound to the original commit when the reply was lost.
function useScheduleWrite() {
  const attempt = useRef<{ key: string; body: string }>(undefined);
  return async (route: string, payload: Record<string, unknown>) => {
    const body = JSON.stringify(payload);
    if (attempt.current?.body !== body) attempt.current = { body, key: newId() };
    const receipt = await api<{ operation_id?: string }>(route, {
      ...payload,
      idempotencyKey: attempt.current.key,
    });
    if (receipt.operation_id) throw Error(t('operationUnknown', { id: receipt.operation_id }));
    attempt.current = undefined;
  };
}
const weekday = (day: number) =>
  new Date(2026, 5, day).toLocaleDateString(currentLocale(), { weekday: 'short' });
function repeatPreset(days: number[]) {
  if (days.join() === week.join()) return 'daily';
  if (days.join() === weekdays.join()) return 'work';
  if (days.join() === weekends.join()) return 'weekends';
  return 'custom';
}

function frequency({ rule, days, time }: Schedule) {
  if (rule) {
    if ('every' in rule) return t('botEveryMinutes', { count: rule.every });
    if ('at' in rule) return rule.at.replace('T', ' ');
    return rule.cron;
  }
  const labels = { daily: 'botEveryDay', work: 'botWeekdays', weekends: 'botWeekends' } as const;
  const preset = repeatPreset(days);
  const label = preset === 'custom' ? days.map(weekday).join(' · ') : t(labels[preset]);
  return label + ' ' + time;
}

function Toggle({ item, nav }: { item: Schedule; nav: ScheduleNav }) {
  const write = useScheduleWrite();
  const [busy, set] = useState(false);
  const [error, fail] = useState('');
  async function save(enabled: boolean) {
    set(true);
    fail('');
    try {
      await write('botSaveSchedule', { id: item.id, enabled, updated: item.updated });
      nav.refresh();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      set(false);
    }
  }
  return (
    <div className="bot-toggle">
      {error && (
        <button type="button" onClick={() => void save(!item.enabled)} title={error} aria-label={t('retry')}>
          <CircleAlert size={15} />
        </button>
      )}
      <Switch.Root
        className="topic-switch"
        checked={item.enabled}
        disabled={busy}
        aria-label={item.name}
        onCheckedChange={save}
      >
        <Switch.Thumb>{busy && <LoaderCircle size={12} className="spin" />}</Switch.Thumb>
      </Switch.Root>
    </div>
  );
}

export function NewSchedule({ nav }: { nav: ScheduleNav }) {
  return (
    <TooltipButton
      className="bot-icon"
      label={t('botNewSchedule')}
      onClick={() => nav.inspect({ kind: 'editor' })}
    >
      <Plus size={18} />
    </TooltipButton>
  );
}

const blockLabels = {
  approval: 'needsApproval',
  input: 'pendingInput',
  session: 'scheduleSessionBusy',
  firstTurn: 'sessionHasNotStarted',
  attention: 'needsYou',
  maintenance: 'scheduleMaintenance',
} as const;

export function scheduleState(item: Schedule) {
  if (item.archived) return t('scheduleArchive');
  if (!item.busy && !item.enabled) return t('botPaused');
  const reason = item.busy ? t('botWorking')
    : item.blockedReason ? t(blockLabels[item.blockedReason])
    : item.blocked ? t(item.taskStatus === 'queued' ? 'sessionHasNotStarted' : 'needsYou') : '';
  return item.deferred ? [reason, t('scheduleDeferred')].filter(Boolean).join(' · ') : reason;
}

// No event arrives when a deadline passes during an ongoing conversation.
export function useScheduleClock(items: Schedule[], refresh: () => void) {
  const callback = useRef(refresh);
  callback.current = refresh;
  useEffect(() => {
    let delay = Infinity;
    for (const item of items) {
      if (item.archived) continue;
      if (item.busy || item.deferred || (item.enabled && item.blocked)) delay = Math.min(delay, 5000);
      else if (item.enabled) delay = Math.min(delay, Math.max(1000, item.next - Date.now() + 100));
    }
    if (!Number.isFinite(delay)) return;
    const timer = setTimeout(() => callback.current(), Math.min(delay, 2_147_483_647));
    return () => clearTimeout(timer);
  }, [items]);
}

export function ScheduleRows({
  items,
  nav,
  scoped = false,
}: {
  items: Schedule[];
  nav: ScheduleNav;
  scoped?: boolean;
}) {
  return items.map((item) => {
    const paused = !item.enabled && !item.archived;
    const blocked = item.enabled && !item.archived && Boolean(item.blocked);
    const state = scheduleState(item);
    const timing = item.busy || item.deferred ? state
      : item.enabled && !item.archived && !scoped ? state || stamp(item.next, item.zone)
      : blocked ? state + ' · ' + frequency(item) : frequency(item);
    return (
      <div
        key={item.id}
        className="bot-schedule"
        data-paused={paused || undefined}
        data-archived={item.archived || undefined}
        data-busy={item.busy || undefined}
      >
        <button
          type="button"
          className="bot-record schedule-row-btn"
          title={item.name}
          onClick={() => nav.inspect({ kind: 'schedule', id: item.id })}
        >
          <span className="schedule-row-body">
            <strong className="schedule-row-name">{item.name}</strong>
            <small className="bot-metadata schedule-row-meta">
              <span
                className="schedule-row-time"
                data-tone={item.busy ? 'running' : blocked ? 'warn' : undefined}
              >
                {item.busy && <LoaderCircle size={11} className="spin" />}
                {timing}
              </span>
              {!scoped && (
                <>
                  <span className="schedule-sep" aria-hidden="true">·</span>
                  {item.task ? (
                    <span className="schedule-row-source" title={item.taskName}>
                      <MessageSquare size={12} />
                      <span>{item.taskName}</span>
                    </span>
                  ) : (
                    <span className="schedule-row-source">
                      <ProjectLabel name={item.projectName} />
                      <span>{t('scheduleIndependent')}</span>
                    </span>
                  )}
                </>
              )}
            </small>
          </span>
        </button>
        {!item.archived && (
          <button
            type="button"
            className="schedule-quick-edit"
            title={t('botEditSchedule')}
            aria-label={t('botEditSchedule') + ' · ' + item.name}
            onClick={() => nav.inspect({ kind: 'editor', schedule: item })}
          >
            <Pencil size={13} />
          </button>
        )}
        {item.archived ? <ChevronRight size={15} className="schedule-row-chevron" /> : <Toggle item={item} nav={nav} />}
      </div>
    );
  });
}

export function Schedules({ controls: { nav, revision } }: { controls: Controls }) {
  const [q, search] = useState('');
  const [showArchive, setArchive] = useState(false);
  const expanded = !!q || showArchive;
  const list = useList<Schedule>('botSchedules', { archived: 'false', ...(q ? { q } : {}) }, revision);
  useScheduleClock(list.items, nav.refresh);
  return (
    <>
      <CollectionHeader nav={nav} title={t('botSchedules')} action={<NewSchedule nav={nav} />}>
        {(q || list.items.length > 7 || (list.archivedCount || 0) > 7) && (
          <search>
            <SearchBox q={q} set={search} placeholder={t('scheduleFind')} />
          </search>
        )}
      </CollectionHeader>
      {[true, false].map((enabled) => {
        const rows = list.items.filter((s) => s.enabled === enabled);
        return rows.length ? (
          <section key={String(enabled)} className="bot-section schedule-list-section">
            <h3 className="schedule-section-label">
              <span>{enabled ? t('botUpcoming') : t('botPaused')}</span>
              <span className="schedule-group-count">{rows.length}</span>
            </h3>
            <ScheduleRows items={rows} nav={nav} />
          </section>
        ) : null;
      })}
      <End list={list} empty={list.archivedCount ? '' : q ? t('scheduleNoMatch') : t('botEmpty')} />
      {!!list.archivedCount && (
        <section className="bot-section schedule-archive-section">
          <button
            type="button"
            className="bot-line"
            aria-expanded={expanded}
            disabled={!!q}
            onClick={() => setArchive(!showArchive)}
          >
            <Archive size={15} />
            <span>{t('archived')}</span>
            <small>{list.archivedCount}</small>
            {expanded ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
          </button>
          {expanded && <ArchiveRows nav={nav} q={q} revision={revision} />}
        </section>
      )}
      {!list.loading && !list.error && !list.items.length && !list.archivedCount && !q && (
        <button type="button" className="bot-primary" onClick={() => nav.inspect({ kind: 'editor' })}>
          <Plus size={16} />
          {t('botNewSchedule')}
        </button>
      )}
    </>
  );
}

function ArchiveRows({ nav, q, revision }: { nav: ScheduleNav; q: string; revision: number }) {
  const list = useList<Schedule>('botSchedules', { archived: 'true', ...(q ? { q } : {}) }, revision);
  return (
    <>
      <ScheduleRows items={list.items} nav={nav} />
      <End list={list} />
    </>
  );
}

type Run = {
  task?: string;
  start?: number;
  topic?: string;
  id: string;
  at: number;
  state: State;
  file?: string;
  result?: string;
};
export function ScheduleDetail({
  id,
  controls,
  back,
  backLabel,
}: {
  id: string;
  controls: ScheduleControls;
  back: () => void;
  backLabel?: string;
}) {
  const write = useScheduleWrite();
  const { nav, revision } = controls;
  const [item, set] = useState<Schedule>(),
    [busy, wait] = useState(false),
    [confirm, ask] = useState(false);
  const [error, fail] = useState('');
  const history = useList<Run>('botRuns', { id }, revision);
  useEffect(() => {
    let active = true;
    void api<Schedule>('botSchedule', { id }).then(
      (r) => {
        if (active) {
          set(r);
          fail('');
        }
      },
      (e) => {
        if (active) fail(workspaceError(e));
      },
    );
    return () => {
      active = false;
    };
  }, [id, revision]);
  async function run() {
    wait(true);
    try {
      await write('botRun', { id });
      nav.refresh();
      if (item?.task) nav.reveal({ taskId: item.task, topicId: item.topic, space: item.space });
      else nav.latest();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }
  async function remove() {
    wait(true);
    try {
      await api('botDeleteSchedule', { id });
      controls.workspace.scheduleChanged?.();
      nav.refresh();
      back();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }

  const bar = backLabel ? (
    <header className="schedule-bar">
      <button type="button" className="schedule-back" onClick={back}>
        <ChevronLeft size={16} />
        <span>{backLabel}</span>
      </button>
      {item && !item.archived && (
        <div className="schedule-bar-actions">
          {confirm ? (
            <>
              <button
                type="button"
                className="schedule-bar-btn"
                disabled={busy}
                onClick={() => ask(false)}
              >
                {t('cancelEdit')}
              </button>
              <button
                type="button"
                className="schedule-bar-btn schedule-bar-danger"
                disabled={busy}
                onClick={() => void remove()}
              >
                {busy ? <LoaderCircle size={13} className="spin" /> : t('confirmDelete')}
              </button>
            </>
          ) : (
            <button
              type="button"
              className="schedule-icon-btn schedule-icon-danger"
              title={t('delete')}
              aria-label={t('delete')}
              disabled={busy}
              onClick={() => ask(true)}
            >
              <Trash2 size={15} />
            </button>
          )}
        </div>
      )}
    </header>
  ) : null;

  if (!item) {
    return (
      <div className="schedule-detail-shell">
        {bar}
        <div className="schedule-detail-body">
          {error ? (
            <p className="bot-empty" role="alert">{error}</p>
          ) : (
            <div className="bot-loading">
              <LoaderCircle className="spin" size={17} />
            </div>
          )}
        </div>
      </div>
    );
  }

  const statusTone = item.busy ? 'running' : item.archived || !item.enabled ? 'muted'
    : item.blocked || item.deferred ? 'warn' : 'active';
  const statusCopy = scheduleState(item) || t('botNext') + ' · ' + stamp(item.next, item.zone);

  return (
    <div className="schedule-detail-shell">
      {bar}
      <div className="schedule-detail-body">
        <div className="schedule-hero">
          <div className="schedule-hero-top">
            <h2 className="schedule-title">{item.name}</h2>
            {item.archived ? (
              <span className="schedule-state-badge">
                <Archive size={13} />
                {t('archived')}
              </span>
            ) : (
              <Toggle item={item} nav={nav} />
            )}
          </div>
          <p className="schedule-status" data-tone={statusTone}>
            <span className="schedule-status-dot" aria-hidden="true" />
            <span>{statusCopy}</span>
          </p>
        </div>

        <div className="schedule-spec">
          <div className="schedule-spec-row">
            <span className="schedule-spec-label">
              <CalendarClock size={14} />
              {t('botWhen')}
            </span>
            <span className="schedule-spec-value">
              <strong>{frequency(item)}</strong>
              <small>{item.zone}</small>
            </span>
          </div>
          {item.task ? (
            <button
              type="button"
              className="schedule-spec-row schedule-spec-link"
              onClick={() => nav.reveal({ taskId: item.task, topicId: item.topic, space: item.space })}
            >
              <span className="schedule-spec-label">
                <MessageSquare size={14} />
                {t('chatSession')}
              </span>
              <span className="schedule-spec-value">
                <strong>{item.taskName}</strong>
                <ChevronRight size={14} className="schedule-spec-chevron" />
              </span>
            </button>
          ) : (
            <div className="schedule-spec-row">
              <span className="schedule-spec-label">
                <Folder size={14} />
                {t('scheduleMode')}
              </span>
              <span className="schedule-spec-value">
                <strong>{item.projectName || t('allProjects')}</strong>
                <small>{t('scheduleIndependent')}</small>
              </span>
            </div>
          )}
        </div>

        <section className="schedule-block">
          <h3 className="schedule-block-label">{t('botPrompt')}</h3>
          <div className="schedule-prompt-box">
            <p className="bot-prose">{item.prompt}</p>
          </div>
        </section>

        {!item.archived && (
          <div className="schedule-actions">
            <button
              type="button"
              className="bot-primary"
              onClick={() => void run()}
              disabled={busy || item.busy || item.blocked}
              title={item.blocked || item.busy ? scheduleState(item) : undefined}
            >
              {busy ? <LoaderCircle className="spin" size={14} /> : <Play size={14} />}
              {item.busy ? t('botWorking') : t('botRun')}
            </button>
            <button
              type="button"
              className="bot-secondary"
              onClick={() => nav.inspect({ kind: 'editor', schedule: item })}
            >
              <Pencil size={14} />
              {t('botEditSchedule')}
            </button>
          </div>
        )}
        {error && (
          <p className="schedule-alert" role="alert">
            {error}
          </p>
        )}

        <section className="schedule-block schedule-runs-block">
          <div className="schedule-block-head">
            <h3 className="schedule-block-label">{t('botRuns')}</h3>
            {history.items.length > 0 && <span className="schedule-group-count">{history.items.length}</span>}
          </div>
          {history.items.length > 0 ? (
            <div className="schedule-runs-list">
              {history.items.map((r) => (
                <button
                  type="button"
                  key={r.id}
                  className="bot-record schedule-run-row"
                  data-state={r.state}
                  onClick={() =>
                    r.task
                      ? nav.reveal({ taskId: r.task, topicId: r.topic, event: r.start, space: item.space })
                      : r.file && r.state === 'idle'
                        ? nav.inspect({ kind: 'file', id: r.file })
                        : nav.jump(r.result || r.id)
                  }
                >
                  {r.state === 'idle' ? (
                    <CircleCheck size={15} />
                  ) : r.state === 'running' ? (
                    <LoaderCircle className="spin" size={15} />
                  ) : (
                    <CircleAlert size={15} />
                  )}
                  <span className="schedule-run-text">
                    <strong>{stamp(r.at, item.zone)}</strong>
                    <small>
                      {r.file && <FileText size={12} />}
                      {status(r.state)}
                    </small>
                  </span>
                  <ChevronRight size={14} />
                </button>
              ))}
              <End list={history} empty="" />
            </div>
          ) : history.loading ? (
            <div className="schedule-runs-empty">
              <LoaderCircle className="spin" size={15} />
            </div>
          ) : history.error ? (
            <End list={history} />
          ) : (
            <p className="schedule-runs-empty">{t('botEmpty')}</p>
          )}
        </section>

        {!backLabel && !item.archived && (
          <div className="bot-links schedule-mobile-delete">
            {confirm && (
              <button type="button" className="bot-secondary" onClick={() => ask(false)}>
                {t('cancelEdit')}
              </button>
            )}
            <button
              type="button"
              className="bot-secondary bot-remove"
              disabled={busy}
              onClick={() => (confirm ? void remove() : ask(true))}
            >
              <Trash2 size={15} />
              {confirm ? t('confirmDelete') : t('delete')}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export function ScheduleForm({
  initialTask,
  topic,
  item,
  controls,
  back,
  backLabel,
}: {
  initialTask?: string;
  topic?: string;
  item?: Schedule;
  controls: ScheduleControls;
  back: () => void;
  backLabel?: string;
}) {
  const write = useScheduleWrite();
  const { nav, workspace, agent } = controls;
  const [name, setName] = useState(item?.name || ''),
    [prompt, setPrompt] = useState(item?.prompt || '');
  const [targets] = useState(() => workspace.scheduleTargets?.().filter((s) => !topic || s.topic === topic));
  const [task, selectTask] = useState(item ? item.task || '' : initialTask || '');
  const [follow, setFollow] = useState(!!task || !!topic);
  const selected = targets?.find((s) => s.id === task);
  const [project, choose] = useState(
    item ? item.project || '' : selected?.project || (!workspace.host && workspace.project) || '',
  );
  const [days, pick] = useState(item?.days.length ? item.days : weekdays),
    [time, setTime] = useState(item?.time || '09:00');
  const [zone, setZone] = useState(item?.zone || timeZone());
  const [next, setNext] = useState(0),
    [error, fail] = useState(''),
    [busy, wait] = useState(false);
  const [zones] = useState(() => [
    ...new Set([zone, timeZone(), 'UTC', ...(Intl.supportedValuesOf?.('timeZone') || [])]),
  ]);
  const dayList = days.join(',');
  const rule = item?.rule;
  const [preset, setPreset] = useState(() => rule ? Object.keys(rule)[0] : repeatPreset(days));
  const [minutes, setMinutes] = useState(String(rule && 'every' in rule ? rule.every : 5));
  const [cron, setCron] = useState(rule && 'cron' in rule ? rule.cron : '');
  const [at, setAt] = useState(rule && 'at' in rule ? rule.at : '');
  const timing = useMemo(() => {
    if (preset === 'every') return { every: Number(minutes) };
    if (preset === 'cron') return { cron: cron.trim() };
    if (preset === 'at') return { at };
    return null;
  }, [preset, minutes, cron, at]);
  useEffect(() => {
    let active = true;
    setNext(0);
    fail('');
    const fields = timing || { days: dayList, time };
    if (!zone || !Object.values(fields).every(Boolean)) return;
    if (timing?.every && (!Number.isInteger(timing.every) || timing.every < 1)) return;
    if (timing?.every && item?.enabled && rule && 'every' in rule && timing.every === rule.every) {
      setNext(item.next);
      return;
    }
    const timer = setTimeout(
      () =>
        void api<{ next: number }>('botNext', { ...fields, zone }).then(
          (r) => {
            if (active) setNext(r.next);
          },
          (e) => {
            if (active) fail(workspaceError(e));
          },
        ),
      100,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [timing, dayList, time, zone, item, rule]);
  async function save() {
    wait(true);
    fail('');
    try {
      await write('botSaveSchedule', {
        ...agent,
        id: item?.id,
        updated: item?.updated,
        space: item?.space || workspace.space,
        task: follow ? task : null,
        project: follow ? undefined : project || null,
        name,
        prompt,
        ...(timing ? { rule: timing } : { time, days }),
        zone,
      });
      workspace.scheduleChanged?.();
      nav.refresh();
      back();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }
  const heading = item ? t('botEditSchedule') : t('botNewSchedule');
  return (
    <form
      className="bot-editor schedule-form-shell"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {backLabel ? (
        <header className="schedule-bar">
          <button type="button" className="schedule-back" onClick={back}>
            <ChevronLeft size={16} />
            <span>{backLabel}</span>
          </button>
          <h2 className="schedule-bar-title">{heading}</h2>
        </header>
      ) : null}

      <div className="schedule-form-body">
        {!backLabel && <h2>{heading}</h2>}
        <label className="schedule-field">
          <span>{t('botName')}</span>
          <input required maxLength={120} value={name} onChange={(e) => setName(e.target.value)} />
        </label>

        <div className="schedule-field">
          {targets && (
            <>
              <span>{t('scheduleMode')}</span>
              <div role="group" className="schedule-mode" aria-label={t('scheduleMode')}>
                {[true, false].map((value) => (
                  <button
                    type="button"
                    key={String(value)}
                    aria-pressed={follow === value}
                    disabled={follow !== value && (item?.busy || item?.blockedReason === 'approval' || item?.blockedReason === 'input')}
                    onClick={() => setFollow(value)}
                  >
                    {t(value ? 'scheduleFollow' : 'scheduleIndependent')}
                  </button>
                ))}
              </div>
            </>
          )}
          {follow ? (
            task && (item?.task || initialTask) ? (
              <div className="schedule-bound-target">
                <MessageSquare size={14} />
                <span>{item?.taskName || selected?.title}</span>
              </div>
            ) : (
              <Choice
                label={t('schedulePick')}
                value={task}
                onChange={(id) => {
                  selectTask(id);
                  choose(targets?.find((s) => s.id === id)?.project || '');
                }}
                items={[
                  ['', t('schedulePick')],
                  ...(targets || []).map((s) => [s.id, topic ? s.title : s.label] as [string, string]),
                ]}
              />
            )
          ) : (
            <>
              {!targets && <span>{t('project')}</span>}
              <Choice
                label={t('project')}
                value={project}
                onChange={choose}
                items={[
                  ['', t('allProjects')],
                  ...workspace.projects.map((p) => [p.id, p.name] as [string, string]),
                ]}
              />
            </>
          )}
        </div>

        <div className="schedule-field">
          <div className="schedule-field-head">
            <span>{t('botWhen')}</span>
            <Choice label={t('botZone')} value={zone} onChange={setZone} items={zones.map((z) => [z, z])} />
          </div>
          <div className="bot-links schedule-time-row">
            <Choice
              label={t('botRepeat')}
              value={preset}
              onChange={(s) => {
                setPreset(s);
                if (s === 'daily') pick(week);
                if (s === 'work') pick(weekdays);
                if (s === 'weekends') pick(weekends);
              }}
              items={[
                ['work', t('botWeekdays')],
                ['daily', t('botEveryDay')],
                ['weekends', t('botWeekends')],
                ['custom', t('botCustom')],
                ['every', t('botInterval')],
                ['at', t('botOnce')],
                ['cron', t('botCron')],
              ]}
            />
            {preset === 'every' ? (
              <>
                <input type="number" inputMode="numeric" aria-label={t('botMinutes')} min={1} required
                  value={minutes} onChange={(e) => setMinutes(e.target.value)} />
                <span>{t('botMinutes')}</span>
              </>
            ) : preset === 'cron' ? (
              <input type="text" aria-label={t('botCron')} required spellCheck={false} autoCapitalize="none"
                value={cron} onChange={(e) => setCron(e.target.value)} />
            ) : preset === 'at' ? (
              <input type="datetime-local" aria-label={t('botWhen')} required
                value={at} onChange={(e) => setAt(e.target.value)} />
            ) : (
              <input type="time" aria-label={t('botWhen')} required
                value={time} onChange={(e) => setTime(e.target.value)} />
            )}
          </div>
          {preset === 'custom' && (
            <div className="bot-days">
              {week.map((d) => (
                <button
                  key={d}
                  type="button"
                  aria-pressed={days.includes(d)}
                  onClick={() =>
                    pick((prev) => (prev.includes(d) ? prev.filter((n) => n !== d) : [...prev, d].sort()))
                  }
                >
                  {weekday(d)}
                </button>
              ))}
            </div>
          )}
          <div className="schedule-next-preview">
            <CalendarClock size={13} />
            <span>
              {t('botNext')} · {next ? stamp(next, zone) : '—'}
            </span>
          </div>
        </div>

        <label className="schedule-field">
          <span>{t('botPrompt')}</span>
          <textarea required rows={5} value={prompt} onChange={(e) => setPrompt(e.target.value)} />
        </label>
      </div>

      <footer className="schedule-form-footer">
        {error && (
          <p className="schedule-alert" role="alert">
            {error}
          </p>
        )}
        <div className="bot-links">
          <button type="button" className="bot-secondary" disabled={busy} onClick={back}>
            {t('cancelEdit')}
          </button>
          <button
            type="submit"
            className="bot-primary"
            disabled={(follow && !task) || !name.trim() || !prompt.trim() || busy || !next}
          >
            {busy ? <LoaderCircle size={15} className="spin" /> : error ? t('retry') : t('save')}
          </button>
        </div>
      </footer>
    </form>
  );
}
