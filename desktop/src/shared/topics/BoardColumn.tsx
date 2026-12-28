import { sessionDrag } from '../session/replyReview';
import React, { useRef, useState } from 'react';
import { useTopicWindow } from './useTopicWindow';
import { Toggle } from '@base-ui/react/toggle';
import { CircleDashed, Diamond, CheckCircle2 } from 'lucide-react';
import { UnmergedIcon } from '../monitor/MergeQueue';
import { boardStage, type Topic } from './topic';
import type { Appearance } from '../../useAppearance';
import { capturePosition, restorePosition, type ReadingPosition } from '../../ui/readingPosition';
import { RollingCount } from '../../ui/RollingCount';

export interface BoardProps {
  projectId: string;
  moveSession?: (id: string, done: boolean) => Promise<void>;
  appearance: Appearance;
  receipts?: Map<string, React.ReactNode>;
  locationVisit?: { id: string };
  selected?: string;
  renderCard: (card: Topic) => React.ReactNode;
  cards: Topic[];
}
type DoneFilter = Pick<BoardProps, 'projectId' | 'locationVisit'> & {
  active: boolean;
  previous: ReadingPosition;
};

type StackProps = {
  filtered: boolean;
  cards: Topic[];
  receipts: BoardProps['receipts'];
  list: React.RefObject<HTMLDivElement | null>;
  children: React.ReactNode;
};
type StackPosition = { index: number; top: number; height: number };
type StackSnapshot = {
  positions: Map<string, StackPosition>;
  scrollTop: number;
  active: HTMLButtonElement | null;
};

export function focusBoardTask(board: Element | null, taskId: string) {
  const task = board?.querySelector<HTMLButtonElement>('[data-board-task="' + CSS.escape(taskId) + '"]');
  if (!task) return false;
  const card = task.closest('details');
  if (card) card.open = true;
  task.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  task.focus({ preventScroll: true });
  return true;
}

// Capture the visible rows before React replaces a card with Undo or moves it to another lane.
class StageCards extends React.Component<StackProps> {
  getSnapshotBeforeUpdate(previous: StackProps) {
    const { cards, receipts } = this.props;
    // A filter switch restores its own scroll anchor. A reorder animation would move it again.
    if (previous.filtered !== this.props.filtered || (previous.cards === cards && previous.receipts === receipts)) return null;
    const start = previous.cards.findIndex(
      ({ id }, i) => cards[i]?.id !== id || previous.receipts?.has(id) !== receipts?.has(id),
    );
    const list = this.props.list.current!;
    if (start < 0 || list.closest('[inert]')) return null;
    const clip = list.getBoundingClientRect(),
      positions = new Map<string, StackPosition>();
    if (clip.right <= 0 || clip.left >= innerWidth) return null;
    const active = list.querySelector<HTMLButtonElement>('[data-board-task]:focus');
    for (const node of list.children) {
      const i = Number((node as HTMLElement).dataset.index);
      if (i < start || !previous.cards[i]) continue;
      const { top, bottom, height } = node.getBoundingClientRect();
      if (top >= clip.bottom) break;
      if (bottom > clip.top && node.firstElementChild)
        positions.set(previous.cards[i].id, { index: i, top, height });
    }
    return { positions, scrollTop: list.scrollTop, active };
  }
  componentDidUpdate(previous: StackProps, _state: unknown, snapshot: StackSnapshot | null) {
    if (!snapshot) return;
    const { cards, receipts } = this.props;
    const list = this.props.list.current!;
    // A late snapshot can move the just-focused task after the session has closed.
    const { active } = snapshot;
    if (active?.dataset.boardTask && !active.isConnected && document.activeElement === document.body) {
      focusBoardTask(list.closest('.stage-grid'), active.dataset.boardTask);
    }
    if (!snapshot.positions.size) return;
    const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
    Array.from(list.children).forEach((node) => {
      const row = node as HTMLElement;
      const i = Number(row.dataset.index);
      const id = cards[i]?.id;
      const from = snapshot.positions.get(id);
      if (!from) return;
      const replaced = previous.receipts?.has(id) !== receipts?.has(id);
      if (!replaced && from.index === i) return;
      row
        .getAnimations()
        .find((animation) => animation.id === 'topic-shift')
        ?.cancel();
      // The restored card is on screen. Its first layout must use its own height,
      // even when motion is off and content-visibility would estimate 150px.
      if (replaced) row.style.contentVisibility = 'visible';
      if (reduce) return;
      const timing = { id: 'topic-shift', duration: 290, easing: 'cubic-bezier(.22,1,.36,1)' };
      if (replaced) {
        const height = row.getBoundingClientRect().height;
        row.animate(
          [
            { height: from.height + 'px', overflow: 'clip' },
            { height: height + 'px', overflow: 'clip' },
          ],
          timing,
        );
        // Measuring the shorter receipt can clamp the scroll position at the end of a lane.
        list.scrollTop = snapshot.scrollTop;
      } else {
        const delta = from.top - row.getBoundingClientRect().top;
        if (delta) row.animate([{ translate: '0 ' + delta + 'px' }, { translate: '0 0' }], timing);
      }
    });
  }
  render() {
    return (
      <div ref={this.props.list} className="stage-cards flex-1 overflow-y-auto space-y-3 scrollbar-thin">
        {this.props.children}
      </div>
    );
  }
}

export function useBoardColumns({ appearance: { t, locale }, cards, receipts }: BoardProps) {
  return React.useMemo(() => {
    const columns = [
      { id: 'HITL', label: t('boardNeedsYou'), Icon: Diamond },
      { id: 'EXECUTING', label: t('boardWorking'), Icon: CircleDashed },
      { id: 'SHIPPED', label: t('boardDone'), Icon: CheckCircle2 },
    ].map((column) => ({
      ...column,
      cards: [] as Topic[],
      count: 0,
      unmerged: 0,
    }));
    const byStage = new Map(columns.map((column) => [column.id, column]));
    for (const card of cards) {
      const column = byStage.get(boardStage(card.column))!;
      column.cards.push(card);
      if (receipts?.has(card.id)) continue;
      column.count++;
      if (card.unmerged) column.unmerged++;
    }

    return columns;
  }, [cards, receipts, t, locale]);
}
type Column = ReturnType<typeof useBoardColumns>[number];
export function BoardColumn({
  column,
  board,
  active,
  empty,
}: {
  column: Column;
  board: BoardProps;
  active?: boolean;
  empty?: React.ReactNode;
}) {
  const { id, label, Icon, count, unmerged } = column;
  const { receipts, renderCard, projectId, locationVisit, selected } = board;
  const located = locationVisit?.id;
  const list = useRef<HTMLDivElement>(null);
  const [over, setOver] = useState(false);
  const [saving, setSaving] = useState(false);
  const done = id === 'SHIPPED';
  const [filter, setFilter] = useState<DoneFilter>();
  const unmergedOnly = !!filter?.active;
  const cards = React.useMemo(
    () => unmergedOnly ? column.cards.filter(card => card.unmerged) : column.cards,
    [column.cards, unmergedOnly],
  );
  // A new search (even for the same Topic) must be able to reveal a filtered-out destination.
  if (filter && (filter.projectId !== projectId || filter.locationVisit !== locationVisit)) {
    setFilter(undefined);
  } else if (filter?.active && !cards.length) {
    setFilter({ ...filter, active: false });
  }

  function setUnmergedOnly(pressed: boolean) {
    if (pressed) {
      setFilter({ projectId, locationVisit, active: true, previous: capturePosition(list.current!, false) });
    } else if (filter) {
      setFilter({ ...filter, active: false });
    }
  }

  const type = sessionDrag(done);
  const { moveSession } = board;
  const drop = (id === 'HITL' || done) && moveSession ? {
    onDragOver(event: React.DragEvent) {
      if (!event.dataTransfer.types.includes(type)) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      setOver(true);
    },
    onDragLeave(event: React.DragEvent) {
      if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setOver(false);
    },
    onDrop(event: React.DragEvent) {
      setOver(false);
      const task = event.dataTransfer.getData(type);
      if (!task) return;
      event.preventDefault();
      setSaving(true);
      void moveSession(task, done).finally(() => setSaving(false));
    },
  } : undefined;
  const [interacting, setInteracting] = useState('');
  const anchor = unmergedOnly ? undefined : filter?.previous.id;
  // Keep keyboard focus, a menu or a search target mounted even across a
  // distant scroll. Other rows can be recycled once they leave the overscan.
  const pinned = React.useMemo(() => {
    const indices: number[] = [];
    if (located || selected || interacting || anchor || receipts?.size) {
      for (let i = 0; i < cards.length - 1; i++) {
        const { id } = cards[i];
        if (id === located || id === selected || id === interacting || id === anchor || receipts?.has(id)) indices.push(i);
      }
    }
    return indices;
  }, [cards, receipts, located, selected, interacting, anchor]);
  const renderRows = useTopicWindow({ list, items: cards, pinned, estimate: 150, gap: 12 });
  // Filtering can disable virtualization. Restore the visible Topic after the virtualizer reattaches.
  React.useLayoutEffect(() => {
    const node = list.current;
    if (!node || !filter) return;
    if (filter.active) {
      node.scrollTop = 0;
      return;
    }
    restorePosition(node, filter.previous);
    // Once nearby rows replace their estimated heights, the end of the list may have moved.
    const frame = requestAnimationFrame(() => {
      restorePosition(node, filter.previous);
      setFilter(undefined);
    });
    return () => cancelAnimationFrame(frame);
  }, [filter]);
  return (
    <section
      {...drop}
      data-drop={over || saving || undefined}
      aria-busy={saving || undefined}
      data-stage={id}
      data-current={active}
      className="stage-column min-w-0 flex flex-col overflow-hidden"
    >
      <header className="stage-heading">
        <Icon size={19} />
        <h2>{label}</h2>
        {(unmerged > 0 || unmergedOnly) && (
          <div className="done-filter" role="group" aria-label={label}>
            <button type="button" className="done-all" aria-pressed={!unmergedOnly} onClick={() => setUnmergedOnly(false)}>
              {board.appearance.t('all')}
            </button>
            <Toggle
              className="unmerged-filter"
              pressed={unmergedOnly}
              aria-label={board.appearance.t('gitUnmerged') + ' ' + unmerged}
              title={board.appearance.t('gitUnmerged')}
              onPressedChange={setUnmergedOnly}
            >
              <UnmergedIcon size={14} />
              <span>{board.appearance.t('gitUnmerged')}</span>
              {unmerged}
            </Toggle>
          </div>
        )}
        <RollingCount className="stage-count" value={count} />
      </header>
      <StageCards list={list} cards={cards} receipts={receipts} filtered={unmergedOnly}>
        {!cards.length && empty}
        {renderRows((card, _, layout) => {
          const receipt = receipts?.get(card.id);
          return (
            <div
              key={card.id}
              {...layout}
              id={receipt ? undefined : 'topic-' + card.id}
              data-reading-id={card.id}
              tabIndex={-1}
              className={located === card.id ? 'goto-located' : undefined}
              onFocusCapture={() => setInteracting(card.id)}
              onPointerDownCapture={() => setInteracting(card.id)}
            >
              {receipt ?? renderCard(card)}
            </div>
          );
        })}
      </StageCards>
    </section>
  );
}
