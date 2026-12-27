import {uiText as t} from '../../i18n';
import { ArrowUpFromLine, GitBranch, GitMerge, PenLine, CircleHelp, Layers } from 'lucide-react';
import type { mergeQueue, TopicGit } from '../spaces/boardModel';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { DeviceIcon } from '../settings/DeviceIcon';

type Queue = ReturnType<typeof mergeQueue>;
type Row = Queue['pending'][number];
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
  const suffix = git.stale ? ` · ${t('cached')}` : '';
  return {Icon, text: text + suffix, tone, branch, suffix};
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
