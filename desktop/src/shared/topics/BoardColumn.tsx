import { sessionDrag } from '../session/replyReview';
import React, { useRef, useState } from 'react';
import { useTopicWindow } from './useTopicWindow';
import { CircleDashed, Diamond, CheckCircle2 } from 'lucide-react';
import { boardStage, type Topic } from './topic';
import type { Appearance } from '../../useAppearance';
import { RollingCount } from '../../ui/RollingCount';

export interface BoardProps {
  moveSession?: (id: string, done: boolean) => Promise<void>;
  appearance: Appearance;
  receipts?: Map<string, React.ReactNode>;
  located?: string;
  selected?: string;
  renderCard: (card: Topic) => React.ReactNode;
  cards: Topic[];
}
type StackProps = {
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
    if (previous.cards === cards && previous.receipts === receipts) return null;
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
    ].map((column) => ({ ...column, cards: [] as Topic[], count: 0 }));
    const byStage = new Map(columns.map((column) => [column.id, column]));
    for (const card of cards) {
      const column = byStage.get(boardStage(card.column))!;
      column.cards.push(card);
      if (!receipts?.has(card.id)) column.count++;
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
  const { id, label, Icon, cards, count } = column;
  const { receipts, renderCard, located, selected } = board;
  const list = useRef<HTMLDivElement>(null);
  const [over, setOver] = useState(false);
  const [saving, setSaving] = useState(false);
  const done = id === 'SHIPPED';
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
  // Keep keyboard focus, a menu or a search target mounted even across a
  // distant scroll. Other rows can be recycled once they leave the overscan.
  const pinned = React.useMemo(() => {
    const indices: number[] = [];
    if (located || selected || interacting || receipts?.size) {
      for (let i = 0; i < cards.length - 1; i++) {
        const { id } = cards[i];
        if (id === located || id === selected || id === interacting || receipts?.has(id)) indices.push(i);
      }
    }
    return indices;
  }, [cards, receipts, located, selected, interacting]);
  const renderRows = useTopicWindow({ list, items: cards, pinned, estimate: 150, gap: 12 });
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
        <RollingCount className="stage-count" value={count} />
      </header>
      <StageCards list={list} cards={cards} receipts={receipts}>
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
