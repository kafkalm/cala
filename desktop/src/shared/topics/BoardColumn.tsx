import React, { useCallback, useState } from 'react';
import { CircleDashed, Diamond, CheckCircle2 } from 'lucide-react';
import { boardStage, type Topic } from './topic';
import type { Appearance } from '../../useAppearance';
import { RollingCount } from '../../ui/RollingCount';

export interface BoardProps {
  appearance: Appearance;
  receipts?: Map<string, React.ReactNode>;
  located?: string;
  selected?: string;
  renderCard: (card: Topic) => React.ReactNode;
  cards: Topic[];
}
// Keep an addressable row for Go To. Recycle untouched cards outside the
// viewport without changing their measured height or dropping user state.
function TopicRow({
  card,
  renderCard,
  eager,
  located,
  receipt,
}: {
  card: Topic;
  renderCard: BoardProps['renderCard'];
  eager: boolean;
  located: boolean;
  receipt?: React.ReactNode;
}) {
  const [height, setHeight] = useState(eager ? 0 : 150);
  const [activated, setActivated] = useState(false);
  const observe = useCallback((node: HTMLDivElement | null) => {
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        const { isIntersecting, boundingClientRect } = entries.at(-1)!;
        if (isIntersecting) setHeight(0);
        else if (boundingClientRect.height && node.firstElementChild && !node.matches(':focus-within')) {
          // Reserve the space before removing the article. WebKit anchors scroll
          // during removal, before React applies new styles to the empty row.
          node.style.height = boundingClientRect.height + 'px';
          setHeight(boundingClientRect.height);
        }
      },
      { root: node.parentElement, rootMargin: '1200px 0px' },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  if (receipt) return receipt;
  const show = eager || activated || !height;
  return (
    <div
      id={'topic-' + card.id}
      data-reading-id={card.id}
      tabIndex={-1}
      ref={eager || activated ? undefined : observe}
      className={located ? 'goto-located' : undefined}
      onClickCapture={() => setActivated(true)}
      style={show ? undefined : { height }}
    >
      {show && renderCard(card)}
    </div>
  );
}

type StackProps = { cards: Topic[]; receipts: BoardProps['receipts']; children: React.ReactNode };
type StackPosition = { index: number; top: number; height: number };
type StackSnapshot = { positions: Map<string, StackPosition>; scrollTop: number; active: HTMLButtonElement | null };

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
  list = React.createRef<HTMLDivElement>();
  getSnapshotBeforeUpdate(previous: StackProps) {
    const { cards, receipts } = this.props;
    const start = previous.cards.findIndex(
      ({ id }, i) => cards[i]?.id !== id || previous.receipts?.has(id) !== receipts?.has(id),
    );
    const list = this.list.current!;
    if (start < 0 || list.closest('[inert]')) return null;
    const clip = list.getBoundingClientRect(),
      positions = new Map<string, StackPosition>();
    if (clip.right <= 0 || clip.left >= innerWidth) return null;
    const active = list.querySelector<HTMLButtonElement>('[data-board-task]:focus');
    for (let i = start; cards.length && i < previous.cards.length; i++) {
      const node = list.children[i];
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
    const list = this.list.current!;
    // A late snapshot can move the just-focused task after the session has closed.
    const { active } = snapshot;
    if (active?.dataset.boardTask && !active.isConnected && document.activeElement === document.body) {
      focusBoardTask(list.closest('.stage-grid'), active.dataset.boardTask);
    }
    if (!snapshot.positions.size) return;
    const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
    cards.forEach(({ id }, i) => {
      const from = snapshot.positions.get(id);
      if (!from) return;
      const row = list.children[i] as HTMLElement;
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
      <div ref={this.list} className="stage-cards flex-1 overflow-y-auto space-y-3 scrollbar-thin">
        {this.props.children}
      </div>
    );
  }
}

export function boardColumns({ appearance: { t }, cards, receipts }: BoardProps) {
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
}
type Column = ReturnType<typeof boardColumns>[number];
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
  return (
    <section data-stage={id} data-current={active} className="stage-column min-w-0 flex flex-col overflow-hidden">
      <header className="stage-heading">
        <Icon size={19} />
        <h2>{label}</h2>
        <RollingCount className="stage-count" value={count} />
      </header>
      <StageCards cards={cards} receipts={receipts}>
        {!cards.length && empty}
        {cards.map((card, index) => (
          <TopicRow
            key={card.id}
            card={card}
            renderCard={renderCard}
            receipt={receipts?.get(card.id)}
            located={located === card.id}
            eager={index < 12 || index === cards.length - 1 || card.id === selected || card.id === located}
          />
        ))}
      </StageCards>
    </section>
  );
}
