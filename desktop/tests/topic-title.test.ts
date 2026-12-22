import {test} from 'node:test';
import assert from 'node:assert/strict';
import {titleFromPrompt} from '../src/shared/topics/topicTitle.ts';

test('topic titles skip a leading list marker and keep the first sentence',()=>{
  assert.equal(titleFromPrompt('1. All Project 的地方也支持 New Topic\n2. 继续优化 session'),'All Project 的地方也支持 New Topic');
  assert.equal(titleFromPrompt('12.\n  修复标题。 后续'),'修复标题。');
  assert.equal(titleFromPrompt('1.2 release. Check it.'),'1.2 release.');
  assert.equal(titleFromPrompt('🚀'.repeat(70)),'🚀'.repeat(64));
});
