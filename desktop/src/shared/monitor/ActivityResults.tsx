import { useState, type ComponentProps, type ReactNode } from 'react';
import { ChevronDown } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { isUnmerged } from '../spaces/boardModel';
import type { useWorkspace } from '../spaces/useWorkspace';
import { gitPresentation, NotificationContext, UnmergedIcon } from './MergeQueue';

export type Activity = ReturnType<typeof useWorkspace>['activity'];

type RowProps = ComponentProps<typeof NotificationContext> & {
  title: string;
  className: string;
  icon?: ReactNode;
  unread?: boolean;
  status?: string;
  readingId?: string;
  open: (trigger: HTMLElement) => void;
};

export function ActivityRow({
  title,
  icon,
  unread,
  status,
  className,
  readingId,
  open,
  ...context
}: RowProps) {
  return (
    <button
      type="button"
      className={'activity-row ' + className}
      data-reading-id={readingId}
      onClick={(event) => open(event.currentTarget)}
    >
      <span className="activity-icon">
        {icon}
        {unread && <span className="activity-dot" role="img" aria-label={t('unread')} />}
      </span>
      <span className="wm-pending-copy">
        <b title={title}>{title}</b>
        <span className="activity-meta">
          <NotificationContext {...context} />
          {status && (
            <span className="activity-status" title={status}>
              {status}
            </span>
          )}
        </span>
      </span>
    </button>
  );
}

export function ActivityResults({
  activity,
  open,
}: {
  activity: Activity;
  open: (item: { topicId: string; taskId: string }, trigger: HTMLElement) => void;
}) {
  const [busy, setBusy] = useState(false);
  const { merges, uncertain, merged, unread, checking } = activity;
  function gitRow(item: Activity['merges'][number]) {
    const presentation = gitPresentation(item.git);
    if (!presentation) return null;
    const { text } = presentation;
    const Icon = isUnmerged(item.git) ? UnmergedIcon : presentation.Icon;
    return (
      <ActivityRow
        key={item.taskId}
        className="merge-row"
        readingId={item.topicId}
        title={item.title}
        project={item.project}
        device={item.device}
        icon={<Icon size={16} />}
        status={text}
        open={(trigger) => open(item, trigger)}
      />
    );
  }

  function gitGroup(title: string, items: Activity['merges'], className: string, expanded: boolean) {
    if (!items.length) return null;
    return (
      <details className={'activity-section ' + className} open={expanded}>
        <summary className="activity-heading">
          <strong>{title} · {items.length}</strong>
          <ChevronDown size={15} aria-hidden="true" />
        </summary>
        {items.map(gitRow)}
      </details>
    );
  }

  return (
    <>
      {unread.length > 0 && (
        <section className="activity-section">
          <div className="activity-heading">
            <strong>
              {t('unread')} · {unread.length}
            </strong>
            <button
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await activity.markAllRead();
                } finally {
                  setBusy(false);
                }
              }}
            >
              {busy ? t('loading') : t('markAllRead')}
            </button>
          </div>
          {unread.map((item) => (
            <ActivityRow
              key={item.taskId}
              className="unread-result"
              unread
              title={item.title}
              project={item.project}
              topic={item.topic}
              device={item.device}
              open={(trigger) => open(item, trigger)}
            />
          ))}
        </section>
      )}
      {gitGroup(t('gitUnmerged'), merges, 'merge-list', true)}
      {gitGroup(t('gitUnknown'), uncertain, 'activity-unknown', true)}
      {checking && <p className="activity-section git-checking" role="status">{t('gitChecking')}</p>}
      {gitGroup(t('gitMerged'), merged, 'activity-merged', false)}
    </>
  );
}
