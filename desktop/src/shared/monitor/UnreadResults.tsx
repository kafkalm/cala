import { useState } from 'react';
import { uiText as t } from '../../i18n';
import type { useWorkspace } from '../spaces/useWorkspace';
import { NotificationContext } from './MergeQueue';

export type Activity = ReturnType<typeof useWorkspace>['activity'];

export function UnreadResults({
  activity,
  open,
}: {
  activity: Activity;
  open: (item: Activity['unread'][number], trigger: HTMLElement) => void;
}) {
  const [busy, setBusy] = useState(false);
  if (!activity.unread.length) return null;
  return (
    <section>
      <div className="activity-heading">
        <strong>
          {t('unread')} · {activity.unread.length}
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
      {activity.unread.map((item) => (
        <button
          className="merge-row unread-result"
          key={item.taskId}
          onClick={(e) => open(item, e.currentTarget)}
        >
          <span className="activity-dot" />
          <span className="wm-pending-copy">
            <b>{item.title}</b>
            <NotificationContext project={item.project} topic={item.topic} device={item.device} />
          </span>
        </button>
      ))}
    </section>
  );
}
