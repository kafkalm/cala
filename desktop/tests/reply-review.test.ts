import assert from 'node:assert/strict';
import { test } from 'node:test';
import { replyChange } from '../src/shared/session/replyReview.ts';

const task = {
  id: 's', topic_id: 't', title: 'Review', session: {agent: 'codex'},
  completed_event: 42, status: 'completed',
};

test('Needs You tracks the completed turn and toggles the current reminder', () => {
  assert.deepEqual(replyChange(task), {completed_event: 42});
  assert.deepEqual(replyChange({...task, attention: {kind: 'checking'}}), {completed_event: 42});
  for (const kind of ['reply', 'unknown']) {
    const attention = {id: 'r', kind};
    assert.deepEqual(replyChange({...task, attention}), {review: 'r', dismissed: true});
    assert.deepEqual(replyChange({...task, attention: {...attention, dismissed: true}}),
      {review: 'r', dismissed: false});
  }
});

test('moving a session cannot dismiss approvals, questions or unfinished work', () => {
  for (const status of ['waiting_for_approval', 'needs_input', 'running', 'failed', 'interrupted'])
    assert.equal(replyChange({...task, status}), undefined);
  assert.equal(replyChange({...task, race_state: 'inactive'}), undefined);
});
