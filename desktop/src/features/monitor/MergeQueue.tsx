import React from 'react';
import { ArrowUpFromLine, ChevronDown, GitBranch, GitMerge, PenLine, CircleHelp } from 'lucide-react';
import type { mergeQueue, TopicGit } from '../spaces/boardModel';

type Queue = ReturnType<typeof mergeQueue>;
type Row = Queue['pending'][number];
type Props = { queue: Queue; zh: boolean; open: (item: Row) => void };

export function GitStatus({ git, zh, details = false }: { git?: TopicGit; zh: boolean; details?: boolean }) {
  if (!git || git.state === 'checking') return null;
  const branch = (git.local ? (zh ? '本地 ' : 'local ') : '') + (git.target ?? '');
  const [Icon, text] = (
    {
      dirty: [PenLine, zh ? '未提交' : 'Uncommitted'],
      pending: [GitBranch, (zh ? '待合入 ' : 'Awaiting merge into ') + branch],
      unpushed: [ArrowUpFromLine, (zh ? '待推送 ' : 'Push pending · ') + branch],
      merged: [GitMerge, (zh ? '已合入 ' : 'Merged into ') + branch],
      unknown: [CircleHelp, zh ? '待核实' : 'Unverified'],
    } as const
  )[git.state];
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

export function MergeList({ queue, zh, open, compact = false }: Props & { compact?: boolean }) {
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
            {[item.project, item.device?.name, item.device?.stale ? (zh ? '缓存' : 'Cached') : null]
              .filter(Boolean)
              .join(' · ')}
          </small>
        </span>
        <GitStatus git={item.git} zh={zh} />
      </button>
    ));
  }
  return (
    <div className="merge-list">
      <div className="wm-pop-head">
        <h2>
          {zh ? '待合入' : 'Pending merge'} · {zh ? '全部项目' : 'All projects'}
        </h2>
        {compact && <span className="wm-pop-count">{mergeCount(queue)}</span>}
      </div>
      {rows(queue.pending)}
      {queue.checking && <p role="status">{zh ? '正在检查 Git…' : 'Checking Git…'}</p>}
      {!queue.pending.length && !queue.checking && !queue.uncertain.length && (
        <p>{zh ? '暂无待合入改动' : 'No changes awaiting merge'}</p>
      )}
      {rows(queue.uncertain)}
      {!!queue.merged.length && (
        <details>
          <summary>
            {zh ? '已合入' : 'Merged'} · {queue.merged.length}
            <ChevronDown size={14} />
          </summary>
          {rows(queue.merged)}
        </details>
      )}
    </div>
  );
}
