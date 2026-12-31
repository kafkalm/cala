import { useState, useSyncExternalStore } from 'react';
import { WorkingTime } from '../WorkingTime';
import type { Timeline } from './useConversation';
import {
  ArrowDown,
  Check,
  ChevronDown,
  ChevronRight,
  Circle,
  CircleAlert,
  CircleCheck,
  CircleStop,
  LoaderCircle,
  MessageCircleQuestion,
  Reply,
  ShieldQuestion,
} from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceApi as api } from '../../api/workspace';
import { type Controls, type Job, step, stepParts, title } from './model';
import type { ExecutionDevice } from '../topics/TopicExecutionCard';
import { DeviceIcon } from '../settings/DeviceIcon';

export function DeviceLabel({ device }: { device: ExecutionDevice }) {
  return (
    <span className="bot-task-device">
      <DeviceIcon kind={device.kind} size={14} />
      <span>{device.name}</span>
    </span>
  );
}

function TaskLabel({ device, label }: { device?: ExecutionDevice; label: string }) {
  if (!device?.name) return <span>{label}</span>;
  return (
    <span className="bot-task-label">
      <DeviceLabel device={device} />
      <span aria-hidden="true">·</span>
      <span>{label}</span>
    </span>
  );
}

export function JobStep({ job }: { job: Job }) {
  const [label, count] = stepParts(job);
  if (!count) return label;
  return (
    <>
      <span className="bot-step-label">{label} </span>
      {count}
    </>
  );
}

export function StateIcon({ job }: { job: Job }) {
  if (job.request?.kind === 'pendingApproval') return <ShieldQuestion size={16} />;
  if (job.state === 'running' || job.state === 'stopping') {
    const value = job.progress;
    const fraction = value?.total ? (value.completed || 0) / value.total : undefined;
    return (
      <svg
        aria-hidden
        className={'bot-ring' + (fraction === undefined ? ' spin' : '')}
        viewBox="0 0 18 18"
        width={17}
        height={17}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.85}
      >
        <circle cx={9} cy={9} r={7.2} opacity={0.17} />
        <circle
          cx={9}
          cy={9}
          r={7.2}
          transform="rotate(-90 9 9)"
          pathLength={100}
          strokeDasharray={(fraction ?? 0.72) * 100 + ' 100'}
          strokeLinecap="round"
        />
      </svg>
    );
  }
  const Icon =
    job.state === 'waiting'
      ? MessageCircleQuestion
      : job.state === 'idle'
        ? CircleCheck
        : job.state === 'stopped'
          ? CircleStop
          : CircleAlert;
  return <Icon size={16} />;
}

const readLabels: Record<string, Parameters<typeof t>[0]> = {
  search: 'botReadSearch',
  history: 'botReadHistory',
  changes: 'botReadChanges',
  files: 'botReadFiles',
  sessions: 'botReadSessions',
  board: 'botReadBoard',
  race: 'botReadRace',
  requests: 'botReadRequests',
};

function Work({
  replies,
  job,
  expanded,
  toggle,
  controls,
}: {
  replies: Timeline['replies'];
  job: Job;
  expanded: boolean;
  toggle: () => void;
  controls: Controls;
}) {
  const { selection, nav, jobs } = controls;
  const [stopping, setStopping] = useState(false);
  const selected = selection?.flow === job.id && selection.appendTo === job.anchor;
  const label = title(job, jobs);
  const p = job.progress;
  const running = job.state === 'running';
  const reads = useSyncExternalStore(replies.subscribe, () => running ? replies.reads(job.id) : undefined);
  const actions = reads?.flatMap(([kind, count]) => {
    const key = readLabels[kind];
    return key ? [t(key) + (count > 1 ? ' × ' + count : '')] : [];
  });
  const automatic = running && !p && !job.request;
  const named = job.parent || job.schedule;
  const latest = actions?.at(-1);
  const headline = automatic && !named ? latest ?? step(job) : label;
  const destination = !running && job.state !== 'stopping' && job.state !== 'stopped' ? job.result : undefined;
  const show = expanded && (running || job.state === 'stopping');
  async function stop() {
    setStopping(true);
    try {
      await api('botStop', { id: job.id, anchor: job.anchor });
      nav.refresh();
    } catch (e) {
      nav.error(e);
    } finally {
      setStopping(false);
    }
  }
  return (
    <div className="bot-work" data-job={job.id} data-state={job.state}>
      {(!job.tasks?.length || (job.state!=='idle' && !job.request)) && <button
        type="button"
        className="bot-chip"
        aria-expanded={running ? show : undefined}
        aria-disabled={!running && !destination}
        title={label + ' · ' + (automatic && latest ? latest : step(job))}
        onClick={() => (destination ? nav.jump(destination) : running && toggle())}
      >
        <StateIcon job={job} />
        <strong>{headline}</strong>
        <span>
          {automatic ? (
            <>
              {named && latest ? latest + ' · ' : null}
              <WorkingTime clock since={job.at} />
            </>
          ) : <JobStep job={job} />}
        </span>
        {destination ? (
          <ArrowDown size={14} />
        ) : running ? (
          show ? (
            <ChevronDown size={14} />
          ) : (
            <ChevronRight size={14} />
          )
        ) : null}
      </button>}
      {job.tasks?.map((task) => {
        const pending = controls.workspace.pending.find((p) => p.id === task.id);
        const { device } = controls.workspace.taskContext(task);
        return (
          <button
            key={task.id}
            type="button"
            className="bot-linked-task"
            title={[device?.name, task.title].filter(Boolean).join(' · ')}
            data-pending={!!pending}
            onClick={() => nav.reveal({ taskId: task.id, requestId: pending?.requestId })}
          >
            <TaskLabel device={device} label={task.title} />
            <b>{pending?.kind === 'pendingApproval' ? t('botApprove') : t('openSession')}</b>
            <ChevronRight size={14} />
          </button>
        );
      })}
      {(running || job.state === 'stopping') && (
        <div className="bot-expand" data-open={show} inert={!show} aria-hidden={!show}>
          <div>
            <div className="bot-steps">
              <ol>
                {(p?.past ?? actions)?.map((item, i) => (
                  <li key={i}>
                    <CircleCheck size={15} />
                    {item}
                  </li>
                ))}
                <li aria-current="step">
                  <StateIcon job={job} />
                  <b>{p?.step || step(job)}</b>
                  {p?.total ? (
                    <em>
                      {p.completed} / {p.total}
                    </em>
                  ) : null}
                </li>
                {p?.next.map((item, i) => (
                  <li key={i}>
                    <Circle size={14} />
                    {item}
                  </li>
                ))}
              </ol>
              <div className="bot-job-actions">
                <button
                  type="button"
                  aria-pressed={selected}
                  disabled={!running}
                  onClick={() => nav.quote({ flow: job.id, appendTo: job.anchor, name: label })}
                >
                  {selected ? <Check size={15} /> : <Reply size={15} />}
                  {selected ? t('botQuoted') : t('botAdd')}
                </button>
                <button type="button" disabled={stopping || !running} onClick={stop}>
                  {stopping ? <LoaderCircle className="spin" size={14} /> : <CircleStop size={15} />}
                  {t('stop')}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export function Jobs({
  replies,
  items,
  expanded,
  setExpanded,
  controls,
}: {
  replies: Timeline['replies'];
  items: Job[];
  expanded?: string;
  setExpanded: (id?: string) => void;
  controls: Controls;
}) {
  const visible = items.slice(0, 3);
  if (expanded && !visible.some((j) => j.id === expanded)) {
    const target = items.find((j) => j.id === expanded);
    if (target) visible[2] = target;
  }
  return (
    <div className="bot-work-list">
      {visible.map((job) => (
        <Work
          key={job.id}
          replies={replies}
          job={job}
          controls={controls}
          expanded={expanded === job.id}
          toggle={() => setExpanded(expanded === job.id ? undefined : job.id)}
        />
      ))}
      {items.length > 3 && (
        <button
          className="bot-more"
          onClick={() => controls.nav.open('jobs', items[0].anchor)}
        >
          {t('botAllJobs', { count: items.length })}
        </button>
      )}
    </div>
  );
}
