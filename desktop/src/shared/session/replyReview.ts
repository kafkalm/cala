import type { SessionTask } from './transcript';

export function replyChange(task: SessionTask) {
  if (task.race_state === 'inactive') return;
  const review = task.attention;
  if ((task.status === 'failed' || task.status === 'interrupted') && review?.kind === 'issue' && review.id)
    return { review: review.id, dismissed: !review.dismissed };
  if (task.status !== 'completed') return;
  if (review?.id && (review.kind === 'reply' || review.kind === 'unknown'))
    return { review: review.id, dismissed: !review.dismissed };
  if ((!review || review.kind === 'checking') && task.completed_event) return { completed_event: task.completed_event };
}

export function replyAction(task: SessionTask, dismiss: boolean) {
  if (!dismiss) return 'addNeedsYou';
  return task.attention?.kind === 'issue' ? 'markAsHandled' : 'noReplyNeeded';
}

export function sessionDrag(done: boolean) {
  return done ? 'application/x-cala-done' : 'application/x-cala-needs-you';
}
