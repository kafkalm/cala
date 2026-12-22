import React from 'react';
import { BoardColumn, useBoardColumns, type BoardProps } from '../../shared/topics/BoardColumn';

export function TopicBoard({ header, ...board }: BoardProps & { header: React.ReactNode }) {
  const columns = useBoardColumns(board);
  return (
    <main className="board-viewport scrollbar-thin">
      {header}
      <div className="stage-grid">
        {columns.map((column) => (
          <BoardColumn key={column.id} column={column} board={board} />
        ))}
      </div>
    </main>
  );
}
