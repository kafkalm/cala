import type { SessionTask } from './transcript';

export function replyChange(task: SessionTask) {
  if (task.status !== 'completed' || task.race_state === 'inactive') return;
  const review = task.attention;
  if (review?.id && (review.kind === 'reply' || review.kind === 'unknown'))
    return { review: review.id, dismissed: !review.dismissed };
  if ((!review || review.kind === 'checking') && task.completed_event) return { completed_event: task.completed_event };
}

export function sessionDrag(done: boolean) {
  return done ? 'application/x-cala-done' : 'application/x-cala-needs-you';
}
