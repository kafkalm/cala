import React, { useRef, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
import {
  AlertTriangle,
  Bell,
  CheckCircle2,
  ChevronRight,
  GitMerge,
  MessageSquare,
  ShieldAlert,
} from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import type { mergeQueue, PendingTask } from '../spaces/boardModel';
import { mergeCount, MergeList } from './MergeQueue';

type Queue = ReturnType<typeof mergeQueue>;
type Panel = 'merge' | 'attention';

const requestIcons = {
  pendingApproval: ShieldAlert,
  pendingInput: MessageSquare,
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
  const zh = appearance.locale === 'zh-CN';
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
      {(['merge', 'attention'] as const).map((kind) => {
        const isMerge = kind === 'merge';
        const label = isMerge ? (zh ? '待合入' : 'Pending merge') : t('boardNeedsYou');
        const count = loading ? '…' : isMerge ? mergeCount(queue) : pending.length;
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
            <Popover.Trigger
              ref={isMerge ? merge : attention}
              className="notification-trigger"
              data-panel={kind}
              aria-label={label + ' ' + (count === '?' ? (zh ? '待核实' : 'Unverified') : count)}
            >
              <Icon size={17} strokeWidth={1.75} aria-hidden="true" />
              <span>{label}</span>
              {count !== 0 && <strong key={count}>{count}</strong>}
            </Popover.Trigger>
            <Popover.Portal container={document.querySelector('.workspace-app')}>
              <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
                <Popover.Popup
                  className={'wm-popover base-popup ' + (isMerge ? 'merge-pop' : 'wm-pending-pop')}
                  aria-label={label}
                  finalFocus={() => !navigating.current}
                >
                  {loading ? (
                    <div className="wm-pending-empty" role="status">
                      {t('spaceLoading')}
                    </div>
                  ) : isMerge ? (
                    <MergeList queue={queue} zh={zh} open={(item) => select(item, openMerge)} />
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
  const zh = appearance.locale === 'zh-CN';
  return (
    <>
      <div className="wm-pop-head">
        <h2>
          {t('boardNeedsYou')} · {zh ? '全部项目' : 'All projects'}
        </h2>
      </div>
      {pending.length ? (
        <div className="wm-pending-items">
          {pending.map((item) => {
            const RequestIcon = requestIcons[item.kind];
            const title = item.requestTitle || item.title;
            const context = [
              item.project,
              item.topicTitle !== title && item.topicTitle,
              item.device?.name,
              item.device?.stale && (zh ? '缓存' : 'Cached'),
            ]
              .filter(Boolean)
              .join(' · ');
            return (
              <button type="button" className="wm-pending-item" key={item.key} onClick={() => open(item)}>
                <span className="wm-pending-icon">
                  <RequestIcon size={16} strokeWidth={1.7} aria-hidden="true" />
                </span>
                <span className="wm-pending-copy">
                  <b title={title}>{title}</b>
                  <small title={context}>{context}</small>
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
