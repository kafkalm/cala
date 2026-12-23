import { useRef, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
import {
  AlertTriangle,
  Bell,
  Columns2,
  CheckCircle2,
  ChevronRight,
  MessageSquare,
  ShieldAlert,
} from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import type { mergeQueue, PendingTask } from '../../shared/spaces/boardModel';
import { UnreadResults, type Activity } from '../../shared/monitor/UnreadResults';
import { MergeList, NotificationContext } from '../../shared/monitor/MergeQueue';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { TooltipButton } from '../../ui/TooltipButton';

type Queue = ReturnType<typeof mergeQueue>;
const requestIcons = {
  pendingApproval: ShieldAlert,
  pendingInput: MessageSquare,
  pendingRace: Columns2,
  pendingVerification: MessageSquare,
  pendingIssue: AlertTriangle,
};

export function WorkspaceNotifications({
  appearance,
  queue,
  activity,
  pending,
  openMerge,
  openPending,
  loading,
}: {
  appearance: Appearance;
  queue: Queue;
  activity: Activity;
  pending: PendingTask[];
  openMerge: (item: { topicId: string; taskId: string }, trigger?: HTMLElement) => void;
  openPending: (item: PendingTask, trigger?: HTMLElement) => void;
  loading: boolean;
}) {
  const { t } = appearance;
  const [shown, setShown] = useState(false);
  const count = loading ? 0 : activity.count;
  const label = t('activity');
  const unread = !loading && activity.unread.length > 0;
  const hasMerge = queue.pending.length || queue.uncertain.length || queue.merged.length || queue.checking;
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
          aria-label={
            count
              ? label + ' · ' + t('boardNeedsYou') + ' ' + count
              : unread
                ? label + ' · ' + t('unread')
                : label
          }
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
                  {count > 0 && (
                    <div className="activity-heading">
                      <strong>
                        {t('boardNeedsYou')} · {count}
                      </strong>
                    </div>
                  )}
                  {!!pending.length && (
                    <AttentionList
                      appearance={appearance}
                      pending={pending}
                      open={(item) => select(item, openPending)}
                    />
                  )}
                  {!!hasMerge && <MergeList queue={queue} open={(item) => select(item, openMerge)} />}
                  <UnreadResults activity={activity} open={(item) => select(item, openMerge)} />
                  {!count && !unread && !hasMerge && (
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

function AttentionList({
  appearance,
  pending,
  open,
}: {
  appearance: Appearance;
  pending: PendingTask[];
  open: (item: PendingTask) => void;
}) {
  const { t } = appearance;
  return (
    <div className="wm-pending-items">
      {pending.map((item) => {
        const RequestIcon = requestIcons[item.kind];
        const title = item.requestTitle || item.title;
        return (
          <button type="button" className="wm-pending-item" key={item.key} onClick={() => open(item)}>
            <span className="wm-pending-icon">
              <RequestIcon size={16} strokeWidth={1.7} aria-hidden="true" />
            </span>
            <span className="wm-pending-copy">
              <b title={title}>{title}</b>
              <NotificationContext
                project={item.project}
                topic={item.topicTitle !== title ? item.topicTitle : undefined}
                device={item.device}
              />
            </span>
            <em className="wm-pending-tag">{t(item.kind)}</em>
            <ChevronRight size={14} className="wm-pending-go" aria-hidden="true" />
          </button>
        );
      })}
    </div>
  );
}
