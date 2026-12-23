import { useRef, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
import { AlertTriangle, Bell, Columns2, CheckCircle2, MessageSquare, ShieldAlert } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import type { PendingTask } from '../../shared/spaces/boardModel';
import { ActivityResults, ActivityRow, type Activity } from '../../shared/monitor/ActivityResults';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { TooltipButton } from '../../ui/TooltipButton';

const requestIcons = {
  pendingApproval: ShieldAlert,
  pendingInput: MessageSquare,
  pendingRace: Columns2,
  pendingVerification: MessageSquare,
  pendingIssue: AlertTriangle,
};

export function WorkspaceNotifications({
  appearance,
  activity,
  openMerge,
  openPending,
  loading,
}: {
  appearance: Appearance;
  activity: Activity;
  openMerge: (item: { topicId: string; taskId: string }, trigger?: HTMLElement) => void;
  openPending: (item: PendingTask, trigger?: HTMLElement) => void;
  loading: boolean;
}) {
  const { t } = appearance;
  const [shown, setShown] = useState(false);
  const count = loading ? 0 : activity.count;
  const label = t('activity');
  const unread = !loading && activity.unread.length > 0;
  const pending = activity.needsYou;
  const attention = useRef<HTMLButtonElement>(null);
  const navigating = useRef(false);

  function select<T>(item: T, open: (item: T, trigger?: HTMLElement) => void) {
    navigating.current = true;
    setShown(false);
    open(item, attention.current ?? undefined);
  }

  return (
    <div className="workspace-notifications">
      <Popover.Root
        open={shown}
        onOpenChange={(next) => {
          navigating.current = false;
          setShown(next);
        }}
      >
        <TooltipButton
          render={<Popover.Trigger ref={attention} />}
          label={label}
          className="notification-trigger"
          data-panel="attention"
          aria-label={count ? label + ' · ' + count : unread ? label + ' · ' + t('unread') : label}
        >
          <Bell size={19} strokeWidth={1.75} aria-hidden="true" />
          {count > 0 ? (
            <strong key={count}>{count > 99 ? '99+' : count}</strong>
          ) : (
            unread && <span className="activity-dot" />
          )}
        </TooltipButton>
        <Popover.Portal container={document.querySelector('.workspace-app')}>
          <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
            <Popover.Popup
              className="wm-popover base-popup wm-pending-pop"
              aria-label={label}
              initialFocus={(type) => type === 'keyboard'}
              finalFocus={() => !navigating.current}
            >
              <div className="wm-pop-head">
                <h2>
                  <Bell size={16} aria-hidden="true" />
                  {label}
                </h2>
                <ProjectLabel />
              </div>
              {loading ? (
                <div className="wm-pending-empty" role="status">
                  {t('spaceLoading')}
                </div>
              ) : (
                <>
                  {!!pending.length && (
                    <section className="activity-section">
                      <div className="activity-heading">
                        <strong>
                          {t('boardNeedsYou')} · {pending.length}
                        </strong>
                      </div>
                      {pending.map((item) => {
                        const Icon = requestIcons[item.kind];
                        const title = item.requestTitle || item.title;
                        return (
                          <ActivityRow
                            key={item.key}
                            className="wm-pending-item"
                            icon={<Icon size={16} />}
                            unread={activity.hasUnread(item.id)}
                            title={title}
                            project={item.project}
                            device={item.device}
                            topic={item.topicTitle !== title ? item.topicTitle : undefined}
                            status={t(item.kind)}
                            open={() => select(item, openPending)}
                          />
                        );
                      })}
                    </section>
                  )}
                  <ActivityResults activity={activity} open={(item) => select(item, openMerge)} />
                  {activity.empty && (
                    <div className="wm-pending-empty">
                      <CheckCircle2 size={20} />
                      {t('youReAllCaughtUp')}
                    </div>
                  )}
                </>
              )}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}
