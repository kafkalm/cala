// Only explicit rejections can be retried. A lost acknowledgement may mean the message was delivered.
export async function sendTurn(turn: string | undefined, delivery: {
  scheduled?: boolean;
  steer: (turn: string) => Promise<unknown>;
  reply: () => Promise<unknown>;
  enqueue: () => void;
  samePairing: () => boolean;
  workspaceError: (error: unknown) => string;
}) {
  // A scheduled turn must never inherit the user's schedule-management rights.
  // The persisted composer queue starts a separate idle-only user turn.
  if (delivery.scheduled) {
    if (delivery.samePairing()) delivery.enqueue();
    return;
  }
  if (turn) {
    try {
      await delivery.steer(turn);
      return;
    } catch (error) {
      const message = delivery.workspaceError(error);
      if (!/^HTTP 409\b.*(?:No active turn|No live session|Active turn changed)/.test(message)) throw error;
      if (!delivery.samePairing()) return;
    }
  }
  try {
    await delivery.reply();
  } catch (error) {
    // A turn or compaction started before the idle-only reply reached Core.
    if (!/^HTTP 409\b.*(?:Task is still active|Session compaction in progress)/.test(delivery.workspaceError(error))) throw error;
    if (delivery.samePairing()) delivery.enqueue();
  }
}
