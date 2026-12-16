import {uiText as t} from '../../i18n';
import React from 'react';
import { ArrowUpFromLine, ChevronDown, GitBranch, GitMerge, ChevronRight, PenLine, CircleHelp } from 'lucide-react';
import type { mergeQueue, TopicGit } from '../spaces/boardModel';

type Queue = ReturnType<typeof mergeQueue>;
type Row = Queue['pending'][number];
type Props = { queue: Queue; open: (item: Row) => void };

export function gitPresentation(git?:TopicGit) {
  if (!git || git.state === 'checking') return null;
  const branch = git.local ? t('localBranch', {branch: git.target ?? ''}) : git.target ?? '';
  const [Icon, text] = (
    {
      dirty: [PenLine, t('gitDirty')],
      pending: [GitBranch, t('gitAwaitingMerge', {branch})],
      unpushed: [ArrowUpFromLine, t('gitUnpushed', {branch})],
      merged: [GitMerge, t('gitMergedInto', {branch})],
      unknown: [CircleHelp, t('gitUnknown')],
    } as const
  )[git.state];
  return {Icon,text};
}
export function GitStatus({ git, details = false }: { git?: TopicGit; details?: boolean }) {
  const presentation=gitPresentation(git);
  if(!git||!presentation)return null;
  const {Icon}=presentation;
  const text=details&&git.state==='dirty'?t('codeUncommitted'):presentation.text;
  return (
    <span className="topic-git" data-git={git.state} title={text}>
      <Icon size={14} aria-hidden="true" />
      <span>{text}</span>
      {details && git.oid && <code title={git.oid}>{git.oid.slice(0, 7)}</code>}
    </span>
  );
}

export function mergeCount(queue: Queue) {
  if (queue.pending.length) return queue.pending.length;
  if (queue.checking) return '…';
  return queue.uncertain.length ? '?' : 0;
}

export function MergeList({ queue, open, compact = false }: Props & { compact?: boolean }) {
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
          <small>
            {[item.project, item.device?.name, item.device?.stale ? t('cached') : null]
              .filter(Boolean)
              .join(' · ')}
          </small>
        </span>
        <GitStatus git={item.git} />
      </button>
    ));
  }
  const content = (
    <div className="merge-list">
      {!compact && <div className="wm-pop-head">
        <h2>{t('pendingMerge')} · {t('allProjects')}</h2>
      </div>}
      {rows(queue.pending)}
      {queue.checking && <p role="status">{t('gitChecking')}</p>}
      {!queue.pending.length && !queue.checking && !queue.uncertain.length && (
        <p>{t('gitNoPending')}</p>
      )}
      {rows(queue.uncertain)}
      {!!queue.merged.length && (
        <details>
          <summary>
            {t('gitMerged')} · {queue.merged.length}
            <ChevronDown size={14} />
          </summary>
          {rows(queue.merged)}
        </details>
      )}
    </div>
  );
  return compact ? (
    <details className="mobile-card mobile-merges">
      <summary><GitMerge size={18}/><strong>{t('pendingMerge')}</strong>
        <span className="mobile-count">{mergeCount(queue)}</span><ChevronRight size={17}/>
      </summary>
      {content}
    </details>
  ) : content;
}
