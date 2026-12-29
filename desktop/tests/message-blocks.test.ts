import { test } from 'node:test';
import assert from 'node:assert/strict';
import { answerPreview, copyAnswer, messageBlocks } from '../src/shared/session/messageBlocks.ts';

const ref = (path: string) =>
  '\uE200visualize\uE202' + JSON.stringify({ path, title: '路径', mode: 'wide' }) + '\uE201';
const html = '<button>切换</button>\n<script>update()</script>';
const start = '```visualize 网络路径\n' + html;
const inline = start + '\n```';

test('assistant references and inline fragments keep their place between paragraphs', () => {
  const path = '/project/中文 1.html';
  const text = '第一段\n' + ref(path) + '\n下一段\n\n' + inline + '\n\n**结论**';
  const blocks = messageBlocks(text, true);
  assert.deepEqual(
    blocks.map((b) => b.type),
    ['prose', 'visual', 'prose', 'visual', 'prose'],
  );
  assert.deepEqual(blocks[1], { type: 'visual', path, title: '路径', wide: true });
  assert.deepEqual(blocks[3], { type: 'visual', html, title: '网络路径', pending: false });
  assert.equal(answerPreview(text).replace(/\s+/g, ' '), '第一段 路径 下一段 网络路径 **结论**');
});

test('a streaming fragment stays inert until a matching fence closes', () => {
  for (const [text, pending] of [
    [start, true],
    [start + '\n``', true],
    [inline, false],
    ['~'.repeat(4) + 'visualize\nexample\n~~~', true],
    ['~~~visualize\nexample\n~~~~', false],
  ] as const) {
    const [block] = messageBlocks(text, true);
    assert.ok('pending' in block);
    assert.equal(block.pending, pending);
  }
});

test('user input, document Markdown, normal HTML and quoted examples do not activate a frame', () => {
  assert.deepEqual(
    messageBlocks(inline + '\n\n' + ref('diagram.html')).map((b) => b.type),
    ['code', 'prose'],
  );
  for (const text of [
    '```html\n' + html + '\n```',
    '```text\n' + ref('flow.html') + '\n```',
    '> ' + ref('flow.html'),
    'Use ' + ref('flow.html'),
    ref('https://remote/file.html'),
    ref('notes.md'),
    '\uE200visualize\uE202{invalid}\uE201',
  ]) {
    assert.equal(
      messageBlocks(text, true).some((b) => b.type === 'visual'),
      false,
      text,
    );
  }
});

test('automation widgets render and copy a title without leaking streamed protocol text', () => {
  const title = '跟进店铺人群分析三组卡点';
  const titles = new Map([['Automation_a', title]]);
  const card = '\uE200genui\uE202{"display_automation":{"id":"Automation_a"}}\uE201';
  const text = '跟进中。\n\n' + card + '\n\n下一段';
  assert.deepEqual(messageBlocks(text, true, titles)[1], { type: 'automation', title });
  assert.equal(copyAnswer(text, titles), text.replace(card, title));
  assert.equal(answerPreview(card), 'Schedules');
  assert.equal(answerPreview('\uE200genui\uE202{"list_automations":{}}\uE201'), 'Schedules');
  for (let n = 1; n < card.length; n++) {
    assert.deepEqual(messageBlocks(card.slice(0, n), true), []);
  }
  assert.equal(messageBlocks(card)[0].type, 'prose');
  const sample = '~~~text\n' + card + '\n~~~\n\n> ' + card;
  assert.equal(copyAnswer(sample, titles), sample);
  assert.deepEqual(messageBlocks(sample, true).map(x => x.type), ['code', 'prose']);
});
