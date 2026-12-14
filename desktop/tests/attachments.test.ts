import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addAttachments, needsFile, type DraftAttachment } from '../src/api/attachments.ts';

test('reselecting files respects duplicate names, order and existing upload receipts', () => {
  const receipt = { id: 'saved', name: 'notes.md' };
  const draft = [receipt, { name: 'notes.md' }, { name: 'image.png' }, { name: 'notes.md' }];
  const first = new File(['one'], 'notes.md'), second = new File(['two'], 'notes.md');
  const image = new File(['image'], 'image.png');
  const partial = addAttachments(draft, [image, first])!;
  assert.deepEqual(partial.filter(needsFile), [{ name: 'notes.md' }]);
  const ready = addAttachments(partial, [second])!;
  assert.equal(ready.length, 4);
  assert.equal(ready[0], receipt);
  assert.equal(ready[1].file, first);
  assert.equal(ready[2].file, image);
  assert.equal(ready[3].file, second);
  assert.equal(ready.some(needsFile), false);
});

test('pending slots count towards the limit and a rejected batch leaves the draft untouched', () => {
  const draft: DraftAttachment[] = Array.from({ length: 8 }, (_, i) => ({ name: i+'.md' }));
  const files = draft.map(item => new File(['data'], item.name));
  assert.equal(addAttachments(draft, [files[0], new File([], 'extra.md')]), undefined);
  assert.ok(draft.every(needsFile));
  const ready = addAttachments(draft, files.reverse())!;
  assert.deepEqual(ready.map(item => item.file?.name), draft.map(item => item.name));
  assert.equal(addAttachments(ready, [files[0]]), undefined);
});
