import { useRef, useLayoutEffect } from 'react';
import { uiText } from '../../i18n';
import { boardStage } from '../../shared/topics/topic';
import { RollingCount } from '../../ui/RollingCount';
import { BoardColumn, useBoardColumns, type BoardProps } from '../../shared/topics/BoardColumn';

export function TopicBoard({
  lane,
  selectLane,
  inert,
  ...board
}: BoardProps & { lane: string; selectLane: (lane: string) => void; inert: boolean }) {
  const { t } = board.appearance;
  const columns = useBoardColumns(board);
  const grid = useRef<HTMLDivElement>(null);
  const stage = boardStage(lane);
  const clicked = useRef(false);
  useLayoutEffect(() => {
    const track = grid.current;
    if (!track) return;
    const align = (animate = false) => {
      const column = track.querySelector<HTMLElement>('[data-current=true]');
      if (!column || track.scrollWidth <= track.clientWidth) return;
      track.scrollTo({
        left: column.offsetLeft,
        behavior: animate && !matchMedia('(prefers-reduced-motion:reduce)').matches ? 'smooth' : 'instant',
      });
    };
    align(clicked.current);
    clicked.current = false;
    // A resize can interrupt a smooth swipe before its final scroll event.
    let timer: number,
      width = track.clientWidth;
    const resize = new ResizeObserver(() => {
      if (width === track.clientWidth) return;
      window.clearTimeout(timer);
      width = track.clientWidth;
      align();
    });
    resize.observe(track);
    // A previous scrollend can arrive after a second tap. Only commit a settled swipe.
    const followSwipe = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (!width || width !== track.clientWidth) return;
        const columns = Array.from(track.querySelectorAll<HTMLElement>('.stage-column'));
        const visible = columns.filter(
          (column) =>
            column.offsetLeft >= track.scrollLeft - 2 &&
            column.offsetLeft + column.offsetWidth <= track.scrollLeft + width + 2,
        );
        if (!visible.length || visible.some((column) => column.dataset.stage === stage)) return;
        const next = track.scrollLeft < 2 ? visible[0] : visible.at(-1)!;
        selectLane(next.dataset.stage!);
      }, 80);
    };
    track.addEventListener('scroll', followSwipe);
    return () => {
      resize.disconnect();
      track.removeEventListener('scroll', followSwipe);
      window.clearTimeout(timer);
    };
  }, [stage]);
  function selectStage(id: string) {
    clicked.current = id !== stage;
    selectLane(id);
  }

  return (
    <main inert={inert} className="board-viewport scrollbar-thin">
      <div className="mobile-stages" role="group" aria-label={t('boardStage')}>
        {columns.map(({ id, label, count }) => (
          <button
            key={id}
            aria-label={label + ' ' + count}
            data-stage={id}
            aria-pressed={stage === id}
            onClick={() => selectStage(id)}
          >
            {label}
            <RollingCount className="stage-count" value={count} />
          </button>
        ))}
      </div>

      <div ref={grid} className="stage-grid" tabIndex={0} role="region" aria-label={t('boardStage')}>
        {columns.map((column) => (
          <BoardColumn
            key={column.id}
            column={column}
            board={board}
            active={stage === column.id}
            empty={<p className="mobile-empty-stage">{uiText('noTasksHere')}</p>}
          />
        ))}
      </div>
    </main>
  );
}
