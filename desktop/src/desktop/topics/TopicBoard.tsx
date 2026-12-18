import React from 'react';
import { BoardColumn, boardColumns, type BoardProps } from '../../shared/topics/BoardColumn';

export function TopicBoard({ header, ...board }: BoardProps & { header: React.ReactNode }) {
  return (
    <main className="board-viewport scrollbar-thin">
      {header}
      <div className="stage-grid">
        {boardColumns(board).map((column) => (
          <BoardColumn key={column.id} column={column} board={board} />
        ))}
      </div>
    </main>
  );
}
