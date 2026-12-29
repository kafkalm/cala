import { useState, type ReactNode } from 'react';
import {
  CalendarClock,
  ChevronLeft,
  ChevronRight,
  MessageCircleQuestion,
  ShieldQuestion,
} from 'lucide-react';
import { uiText as t } from '../../i18n';
import {
  type Controls,
  type Delivery,
  type Detail,
  type Job,
  type Pane,
  type Schedule,
  stamp,
  step,
} from './model';
import { DeviceLabel, JobStep, StateIcon } from './Jobs';
import { Deliveries, FileCard, FileDetail } from './Deliveries';
import { NewSchedule, ScheduleDetail, ScheduleForm, Schedules, scheduleState, useScheduleClock } from './Schedules';
import { ActivityEntry, Recent, SearchRecords } from './History';
import { Memories, Preferences } from './Preferences';
import { Choice, CollectionHeader, End, LoadMore, SearchBox, useList } from './lists';
import type { PendingTask } from '../spaces/boardModel';
import { useOverviewRows } from './useOverviewRows';

type ActivityItem = Job | PendingTask;

function activityContext(item: ActivityItem, workspace: Controls['workspace']) {
  if ('topicId' in item) return item;
  if (item.request) return item.request;
  // A Flow can start work on several hosts. Only label a single executor.
  if (item.tasks && item.tasks.length > 1) return { project: item.projectName, device: undefined };
  const task = item.tasks?.[0];
  const { project, device } = workspace.taskContext(task, item.project);
  return {
    project: project ?? item.projectName,
    device: device ?? (!task && item.ownerName ? { name: item.ownerName } : undefined),
  };
}

function ActivityLabel({
  label,
  project,
  device,
}: {
  label: string;
  project?: string;
  device?: PendingTask['device'];
}) {
  return (
    <span className="bot-activity-label">
      <span className="bot-activity-title">{label}</span>
      {(project || device?.name) && (
        <span className="bot-activity-meta">
          {project && <span className="bot-activity-project">{project}</span>}
          {project && device?.name && <span aria-hidden="true">·</span>}
          {device?.name && <DeviceLabel device={device} />}
        </span>
      )}
    </span>
  );
}

function JobRow({ job, controls }: { job: Job; controls: Controls }) {
  const { nav, workspace } = controls;
  const { project, device } = activityContext(job, workspace);
  return (
    <button
      type="button"
      className="bot-line bot-job"
      data-state={job.state}
      title={[job.title, project, device?.name, step(job)].filter(Boolean).join(' · ')}
      onClick={() =>
        !['running', 'stopping', 'stopped'].includes(job.state) && job.result
          ? nav.jump(job.result)
          : nav.jump(job.anchor, job.id)
      }
    >
      <StateIcon job={job} />
      <ActivityLabel label={job.title} project={project} device={device} />
      <small>
        <JobStep job={job} />
      </small>
      <ChevronRight size={13} />
    </button>
  );
}

function activity({ workspace, active, jobs }: Controls, group?: string): ActivityItem[] {
  if (group)
    return jobs.filter(
      (j) => j.anchor === group && (j.parent || ['waiting', 'error', 'interrupted'].includes(j.state)),
    );
  return [
    ...active.filter((j) => j.state === 'waiting'),
    ...workspace.pending,
    ...active.filter((j) => j.state !== 'waiting'),
  ];
}

function ActivityRow({ item, controls }: { item: ActivityItem; controls: Controls }) {
  if (!('topicId' in item)) return <JobRow job={item} controls={controls} />;
  const label = item.topicTitle || item.title;
  const detail = [label, item.project, item.device?.name, item.requestTitle || item.title];
  return (
    <button
      className="bot-line bot-job"
      data-state="waiting"
      title={detail.filter(Boolean).join(' · ')}
      onClick={() =>
        controls.nav.reveal({ topicId: item.topicId, taskId: item.id, requestId: item.requestId })
      }
    >
      {item.kind === 'pendingApproval' ? <ShieldQuestion size={16} /> : <MessageCircleQuestion size={16} />}
      <ActivityLabel label={label} project={item.project} device={item.device} />
      <small>{t(item.kind)}</small>
      <ChevronRight size={13} />
    </button>
  );
}

function Current({ controls }: { controls: Controls }) {
  const { nav } = controls;
  const [q, set] = useState(''),
    [state, filter] = useState('');
  const [limit, setLimit] = useState(40);
  const source = activity(controls, nav.group);
  const status = (item: ActivityItem) => ('topicId' in item ? 'waiting' : item.state);
  const term = q.trim().toLocaleLowerCase();
  const items = source.filter((item) => {
    if (state && state !== status(item)) return false;
    if (!term) return true;
    const { project, device } = activityContext(item, controls.workspace);
    const fields =
      'topicId' in item
        ? [item.topicTitle, item.requestTitle]
        : [item.projectName, item.progress?.step, ...(item.tasks ?? []).map((task) => task.name)];
    return [item.title, project, device?.name, ...fields].join(' ').toLocaleLowerCase().includes(term);
  });
  return (
    <>
      <section className="bot-section">
        <CollectionHeader title={t('botCurrent')} nav={nav}>
          <SearchBox
            q={q}
            set={(value) => {
              set(value);
              setLimit(40);
            }}
            placeholder={t('botFindJob')}
          />
          <div className="bot-filters">
            <Choice
              label={t('all')}
              value={state}
              onChange={(value) => {
                filter(value);
                setLimit(40);
              }}
              items={(
                [
                  ['', t('all')],
                  ['running', t('botRunning')],
                  ['waiting', t('boardNeedsYou')],
                  ['stopping', t('botStopping')],
                  ['idle', t('botDone')],
                  ['error', t('botFailed')],
                  ['stopped', t('botStopped')],
                  ['interrupted', t('botInterrupted')],
                ] as [string, string][]
              ).filter(([key]) => !key || key === state || source.some((item) => status(item) === key))}
            />
          </div>
        </CollectionHeader>
        {items.slice(0, limit).map((item) => (
          <ActivityRow key={'topicId' in item ? item.key : item.id} item={item} controls={controls} />
        ))}
        {items.length > limit && <LoadMore next={limit} more={() => setLimit((v) => v + 40)} />}
        {!items.length && <p className="bot-empty">{t('botEmpty')}</p>}
      </section>
      {!nav.group && !q && !state && (
        <>
          <Recent controls={controls} tab="following" />
          <Recent controls={controls} tab="decisions" />
        </>
      )}
    </>
  );
}

function OverviewTitle({
  controls: { nav, workspace },
  pane,
  title,
  more,
}: {
  controls: Controls;
  pane: 'jobs' | 'files' | 'schedules';
  title: string;
  more?: string;
}) {
  return (
    <h3 className="bot-overview-title">
      <button type="button" data-pane={pane} onClick={() => nav.open(pane)}>
        {workspace.overviewIcons?.[pane]}
        <span>{title}</span>
        {more && <small>{more}</small>}
        <ChevronRight size={15} />
      </button>
      {pane === 'schedules' && <NewSchedule nav={nav} />}
    </h3>
  );
}

function Pulse({ controls, shortcuts }: Pick<Props, 'controls' | 'shortcuts'>) {
  const { nav, revision } = controls;
  const rows = activity(controls);
  const files = useList<Delivery>('botFiles', { limit: 3 }, revision);
  const plans = useList<Schedule>('botSchedules', {archived:'false'}, revision);
  useScheduleClock(plans.items, nav.refresh);
  const shown = useOverviewRows(rows.length, plans.items.length, !!shortcuts);
  return (
    <div className="bot-pulse" ref={shown.overview}>
      <section className="bot-section">
        <OverviewTitle
          controls={controls}
          pane="jobs"
          title={t('botPulse')}
          more={rows.length > shown.activity ? t('botAllJobs', { count: rows.length }) : undefined}
        />
        <div className="bot-activity-rows">
          {rows.slice(0, shown.activity).map((item) => (
            <ActivityRow key={'topicId' in item ? item.key : item.id} item={item} controls={controls} />
          ))}
        </div>
      </section>
      <section className="bot-section" aria-busy={files.loading}>
        <OverviewTitle
          controls={controls}
          pane="files"
          title={t('botFiles')}
          more={files.next ? t('botViewAll') : undefined}
        />
        {files.error && <End list={files} />}
        {!!files.items.length && (
          <div className="bot-tiles">
            {files.items.map((file) => (
              <FileCard
                key={file.id}
                file={file}
                tile
                open={() => nav.inspect({ kind: 'file', id: file.id })}
              />
            ))}
          </div>
        )}
      </section>
      <section className="bot-section" aria-busy={plans.loading}>
        <OverviewTitle
          controls={controls}
          pane="schedules"
          title={t('botSchedules')}
          more={plans.archivedCount || plans.next || plans.items.length > shown.schedules ? t('botViewAll') : undefined}
        />
        {plans.error && <End list={plans} />}
        <div className="bot-plan-rows">
          {plans.items.slice(0, shown.schedules).map((item) => (
            <button
              className="bot-line"
              key={item.id}
              title={item.name}
              onClick={() => nav.inspect({ kind: 'schedule', id: item.id })}
            >
              <CalendarClock size={16} />
              <span>{item.name}</span>
              <small>
                {scheduleState(item) || stamp(item.next, item.zone)}
              </small>
            </button>
          ))}
        </div>
      </section>
      {shortcuts}
    </div>
  );
}

type Props = {
  controls: Controls;
  shortcuts?: ReactNode;
  pane: Pane;
  details: Detail[];
  back: () => void;
  single: boolean;
};
export function paneTitle(pane: Pane) {
  return {
    pulse: t('overview'),
    files: t('botFiles'),
    schedules: t('botSchedules'),
    search: t('botHistory'),
    jobs: t('botCurrent'),
    memory: t('botMemory'),
    settings: t('settings'),
  }[pane];
}
export function BotTools({ controls, shortcuts, pane, details, back, single }: Props) {
  const { nav } = controls;
  return (
    <aside className="bot-tools" aria-label={paneTitle(pane)}>
      <div className="bot-tool-scroll" key={pane + (nav.group || '')} inert={!!details.length}>
        {!single && pane === 'memory' && (
          <button className="bot-back" onClick={back}>
            <ChevronLeft size={15} />
            {t('settings')}
          </button>
        )}
        {pane === 'pulse' && <Pulse controls={controls} shortcuts={shortcuts} />}
        {pane === 'jobs' && <Current controls={controls} />}
        {pane === 'search' && <SearchRecords controls={controls} single={single} />}
        {pane === 'files' && <Deliveries controls={controls} />}
        {pane === 'schedules' && <Schedules controls={controls} />}
        {pane === 'settings' && <Preferences controls={controls} />}
        {pane === 'memory' && <Memories controls={controls} />}
      </div>
      {details.map((detail, i) => {
        const ownBar = !single && (detail.kind === 'schedule' || detail.kind === 'editor');
        const backLabel = i ? t('back') : paneTitle(pane);
        return (
          <div
            className={ownBar ? 'bot-tool-scroll bot-tool-sheet' : 'bot-tool-scroll'}
            key={i}
            inert={i < details.length - 1}
          >
            {!single && !ownBar && (
              <button type="button" className="bot-back" onClick={back}>
                <ChevronLeft size={15} />
                {backLabel}
              </button>
            )}
            {detail.kind === 'entry' && <ActivityEntry controls={controls} entry={detail.entry} query={detail.query} />}
            {detail.kind === 'file' && <FileDetail id={detail.id} nav={nav} />}
            {detail.kind === 'schedule' && (
              <ScheduleDetail id={detail.id} controls={controls} back={back} backLabel={ownBar ? backLabel : undefined} />
            )}
            {detail.kind === 'editor' && (
              <ScheduleForm
                item={detail.schedule}
                controls={controls}
                back={back}
                backLabel={ownBar ? backLabel : undefined}
              />
            )}
          </div>
        );
      })}
    </aside>
  );
}
