import { useState, type ComponentProps, type ReactNode } from 'react';
import { ChevronDown } from 'lucide-react';
import { uiText as t } from '../../i18n';
import type { useWorkspace } from '../spaces/useWorkspace';
import { gitPresentation, NotificationContext } from './MergeQueue';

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
  const { merges, merged, unread, checking } = activity;
  function gitRow(item: Activity['merges'][number]) {
    const presentation = gitPresentation(item.git);
    if (!presentation) return null;
    const { Icon, text, branch } = presentation;
    const status = item.git.state === 'pending' ? t('activityMerge', { branch }) + presentation.suffix : text;
    return (
      <ActivityRow
        key={item.taskId}
        className="merge-row"
        readingId={item.topicId}
        title={item.title}
        project={item.project}
        topic={item.topic}
        device={item.device}
        icon={<Icon size={16} />}
        unread={activity.hasUnread(item.taskId)}
        status={status}
        open={(trigger) => open(item, trigger)}
      />
    );
  }

  return (
    <>
      {(merges.length > 0 || checking) && (
        <section className="activity-section merge-list">
          <div className="activity-heading">
            <strong>
              {t('pendingMerge')}
              {merges.length > 0 && ' · ' + merges.length}
            </strong>
          </div>
          {merges.map(gitRow)}
          {checking && <p role="status">{t('gitChecking')}</p>}
        </section>
      )}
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
      {merged.length > 0 && (
        <details className="activity-section activity-merged">
          <summary className="activity-heading">
            <strong>
              {t('gitMerged')} · {merged.length}
            </strong>
            <ChevronDown size={15} aria-hidden="true" />
          </summary>
          {merged.map(gitRow)}
        </details>
      )}
    </>
  );
}
