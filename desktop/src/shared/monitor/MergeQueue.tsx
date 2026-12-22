import {uiText as t} from '../../i18n';
import { ArrowUpFromLine, ChevronDown, GitBranch, GitMerge, PenLine, CircleHelp, Layers } from 'lucide-react';
import type { mergeQueue, TopicGit } from '../spaces/boardModel';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { DeviceIcon } from '../settings/DeviceIcon';

type Queue = ReturnType<typeof mergeQueue>;
type Row = Queue['pending'][number];
type Props = { queue: Queue; open: (item: Row) => void };

export function gitPresentation(git?:TopicGit) {
  if (!git || git.state === 'checking') return null;
  const branch = git.local ? t('localBranch', {branch: git.target ?? ''}) : git.target ?? '';
  const [Icon, text, tone] = (
    {
      dirty: [PenLine, t('gitDirty'), 'pending'],
      pending: [GitBranch, t('gitAwaitingMerge', {branch}), 'pending'],
      unpushed: [ArrowUpFromLine, t('gitUnpushed', {branch}), 'pending'],
      merged: [GitMerge, t('gitMergedInto', {branch}), 'positive'],
      unknown: [CircleHelp, t('gitUnknown')],
    } as const
  )[git.state];
  return {Icon,text,tone};
}
export function GitStatus({ git, details = false }: { git?: TopicGit; details?: boolean }) {
  const presentation=gitPresentation(git);
  if(!git||!presentation)return null;
  const {Icon}=presentation;
  const text=details&&git.state==='dirty'?t('codeUncommitted'):presentation.text;
  return (
    <span className="topic-git" data-git={git.state} data-tone={presentation.tone} title={text}>
      <Icon size={14} aria-hidden="true" />
      <span>{text}</span>
      {details && git.oid && <code title={git.oid}>{git.oid.slice(0, 7)}</code>}
    </span>
  );
}

export function mergeCount(queue: Queue) {
  if (queue.pending.length) return queue.pending.length;
  if (queue.checking) return null;
  return queue.uncertain.length ? '?' : 0;
}

export function NotificationContext({ project, topic, device }: {
  project?: string;
  topic?: string;
  device?: Row['device'];
}) {
  if (!project && !topic && !device) return null;
  return (
    <small>
      {project && <ProjectLabel name={project} />}
      {topic && <span title={topic}><Layers size={12} aria-hidden="true" /><bdi>{topic}</bdi></span>}
      {device && (
        <span title={device.name}>
          <DeviceIcon kind={device.kind} size={13} />
          <bdi>{device.name}</bdi>
          {device.stale && <span>{t('cached')}</span>}
        </span>
      )}
    </small>
  );
}

export function MergeList({ queue, open }: Props) {
  function rows(items: Row[]) {
    return items.map((item) => (
      <button
        key={item.topicId}
        data-reading-id={item.topicId}
        className="merge-row"
        type="button"
        onClick={() => open(item)}
      >
        <span className="wm-pending-copy">
          <b title={item.title}>{item.title}</b>
          <NotificationContext project={item.project} device={item.device} />
        </span>
        <GitStatus git={item.git} />
      </button>
    ));
  }
  return (
    <div className="merge-list">
      {rows(queue.pending)}
      {queue.checking && <p role="status">{t('gitChecking')}</p>}
      {!queue.pending.length && !queue.checking && !queue.uncertain.length && (
        <p>{t('gitNoPending')}</p>
      )}
      {rows(queue.uncertain)}
      {!!queue.merged.length && (
        <details>
          <summary>
            <GitMerge size={14} aria-hidden="true" />
            {t('gitMerged')}
            <span className="item-count">{queue.merged.length}</span>
            <ChevronDown size={14} aria-hidden="true" />
          </summary>
          {rows(queue.merged)}
        </details>
      )}
    </div>
  );
}
