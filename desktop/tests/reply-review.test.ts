import assert from 'node:assert/strict';
import { test } from 'node:test';
import { replyAction, replyChange } from '../src/shared/session/replyReview.ts';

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

test('failed and interrupted turns can move to Done and back by issue ID', () => {
  for (const status of ['failed', 'interrupted']) {
    const issue = {...task, status, attention: {id: 'issue:50', kind: 'issue'}};
    assert.deepEqual(replyChange(issue), {review: 'issue:50', dismissed: true});
    assert.equal(replyAction(issue, true), 'markAsHandled');
    assert.deepEqual(replyChange({...issue, attention: {...issue.attention, dismissed: true}}),
      {review: 'issue:50', dismissed: false});
    assert.equal(replyChange({...issue, race_state: 'inactive'}), undefined);
    assert.equal(replyChange({...issue, status: 'needs_input'}), undefined);
  }
});

test('moving a session cannot dismiss approvals, questions or unfinished work', () => {
  for (const status of ['waiting_for_approval', 'needs_input', 'running', 'failed', 'interrupted'])
    assert.equal(replyChange({...task, status}), undefined);
  assert.equal(replyChange({...task, race_state: 'inactive'}), undefined);
});
