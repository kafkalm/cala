import { useRef, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
import {
  AlertTriangle,
  Bell,
  Columns2,
  CheckCircle2,
  ChevronRight,
  GitMerge,
  MessageSquare,
  ShieldAlert,
} from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import type { mergeQueue, PendingTask } from '../../shared/spaces/boardModel';
import { mergeCount, MergeList, NotificationContext } from '../../shared/monitor/MergeQueue';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { TooltipButton } from '../../ui/TooltipButton';

type Queue = ReturnType<typeof mergeQueue>;
const panels = ['merge', 'attention'] as const;
type Panel = typeof panels[number];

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
  pending,
  openMerge,
  openPending,
  loading,
}: {
  appearance: Appearance;
  queue: Queue;
  pending: PendingTask[];
  openMerge: (item: Queue['pending'][number], trigger?: HTMLElement) => void;
  openPending: (item: PendingTask, trigger?: HTMLElement) => void;
  loading: boolean;
}) {
  const { t } = appearance;
  const [panel, setPanel] = useState<Panel>();
  const merge = useRef<HTMLButtonElement>(null);
  const attention = useRef<HTMLButtonElement>(null);
  const navigating = useRef(false);

  function select<T>(item: T, open: (item: T, trigger?: HTMLElement) => void) {
    navigating.current = true;
    setPanel(undefined);
    open(item, (panel === 'merge' ? merge : attention).current ?? undefined);
  }

  return (
    <div className="workspace-notifications">
      {panels.map((kind) => {
        const isMerge = kind === 'merge';
        const label = isMerge ? t('pendingMerge') : t('boardNeedsYou');
        const count = loading ? null : isMerge ? mergeCount(queue) : pending.length;
        const description = count === null ? label : label + ' ' + (count === '?' ? t('gitUnknown') : count);
        const capped = typeof count === 'number' && count > 99;
        const Icon = isMerge ? GitMerge : Bell;
        return (
          <Popover.Root
            key={kind}
            open={panel === kind}
            onOpenChange={(shown) => {
              if (shown) navigating.current = false;
              setPanel((current) => (shown ? kind : current === kind ? undefined : current));
            }}
          >
            <TooltipButton
              render={<Popover.Trigger ref={isMerge ? merge : attention} />}
              label={capped || count === '?' ? description : label}
              disabled={!!panel}
              className="notification-trigger"
              data-panel={kind}
              aria-label={description}
            >
              <Icon size={19} strokeWidth={1.75} aria-hidden="true" />
              {!!count && <strong key={count}>{capped ? '99+' : count}</strong>}
            </TooltipButton>
            <Popover.Portal container={document.querySelector('.workspace-app')}>
              <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
                <Popover.Popup
                  className={'wm-popover base-popup ' + (isMerge ? 'merge-pop' : 'wm-pending-pop')}
                  aria-label={label}
                  finalFocus={() => !navigating.current}
                >
                  <div className="wm-pop-head">
                    <h2><Icon size={16} aria-hidden="true" />{label}</h2>
                    <ProjectLabel />
                  </div>
                  {loading ? (
                    <div className="wm-pending-empty" role="status">
                      {t('spaceLoading')}
                    </div>
                  ) : isMerge ? (
                    <MergeList queue={queue} open={(item) => select(item, openMerge)} />
                  ) : (
                    <AttentionList
                      appearance={appearance}
                      pending={pending}
                      open={(item) => select(item, openPending)}
                    />
                  )}
                </Popover.Popup>
              </Popover.Positioner>
            </Popover.Portal>
          </Popover.Root>
        );
      })}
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
    <>
      {pending.length ? (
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
      ) : (
        <div className="wm-pending-empty">
          <CheckCircle2 size={20} strokeWidth={1.6} aria-hidden="true" />
          <span>{t('pendingEmpty')}</span>
        </div>
      )}
    </>
  );
}
