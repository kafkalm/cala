// node scripts/desktop/forward-test.cjs draft | send | vanished | reminder | create | excerpt | start | queue | upload | reference
// CALA_REFERENCE_DESKTOP points at the built main desktop for reference captures.
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const {withCore, through} = require('./core.cjs');
const {native} = require('./native.cjs');
const zh = require('../../desktop/src/i18n/locales/zh-CN.json');

const original = '退款金额已核对';
const edited = '退款金额已核对，请比对支付流水。';
const prior = '保留原来的退款记录。';
const note = '请检查是否重复入账。';
const revised = '请按订单号汇总退款记录。';
const merged = prior + '\n\n' + note;
const query = '复核';
const events = async (c, task) => (await c.api('events?task_id=' + task.id + '&after=0')).events;
const prefs = c => JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR, 'desktop.json')));

async function prepare(c) {
  const {api, until} = c;
  const board = await api('workspace/spaces/personal/snapshot?cards=true');
  const project = board.projects.find(p => p.name === 'Checkout');
  const source = board.tasks.find(t => t.title === '核对退款金额');
  assert.equal(board.topics.find(t => t.id === source.topic_id).project_id, project.id);
  const frame = (await events(c, source)).find(e => e.kind === 'agent.frame' &&
    e.payload.method === 'item/completed' && e.payload.params.item.text === original);
  assert.ok(frame, 'Missing refund answer from the test provider');
  const same = await api('tasks', {topic_id:source.topic_id, title:'复核退款记录', prompt:'复核退款记录', agent:'codex'});
  await api('tasks/' + same.id + '/run', {});
  const {task:cross} = await api('topics/start', {
    project_id:project.id, title:'复核支付明细', prompt:'复核支付明细', agent:'codex',
  });
  assert.notEqual(cross.topic_id, source.topic_id);
  for (const task of [same, cross]) {
    await until(async () => (await api('tasks/' + task.id)).status === 'completed');
  }
  const snapshot = await api('workspace/spaces/personal/snapshot?cards=true');
  const candidates = snapshot.tasks.filter(t => t.id !== source.id && t.race_state !== 'inactive' &&
    snapshot.topics.some(topic => topic.id === t.topic_id && topic.status !== 'archived'));
  const scoped = candidates.filter(t => snapshot.topics.some(topic =>
    topic.id === t.topic_id && topic.project_id === project.id));
  return {source, same, cross, event:frame.id, count:candidates.length, scoped:scoped.length,
    projectIndex:snapshot.projects.findIndex(p => p.id === project.id) + 1};
}

function checkQuote(f, refs, text) {
  assert.equal(refs?.length, 1);
  const [ref] = refs;
  assert.equal(ref.source_task_id, f.source.id);
  assert.equal(ref.source_topic_id, f.source.topic_id);
  assert.equal(ref.source_event_id, f.event);
  assert.equal(ref.source_role, 'assistant');
  assert.equal(ref.source_title, f.source.title);
  assert.equal(ref.text, text);
  assert.equal(ref.excerpt, text !== original);
}

async function checkSent(c, f, task, prompt, text) {
  const turns = (await events(c, task)).filter(e => e.kind === 'started');
  assert.equal(turns.length, 2, 'Expected the original turn and exactly one forward');
  assert.equal(turns[1].payload.prompt, prompt);
  checkQuote(f, turns[1].payload.references, text);
  assert.equal((await events(c, f.source)).filter(e => e.kind === 'started').length, 1);
}

const shot = name => ['move=5,3', 'wait=450', 'forward-' + name];
const tap = key => 'tap=' + zh[key].replaceAll(' ', '~');
const start = ['until=connected:true', 'tap=Checkout', 'until=scoped:true', 'wait=450'];
const open = task => ['tap=' + task.title + '~·~已完成',
  'until=task_id:' + task.id + ',config_ready:true,answered_turn:true', 'wait=320'];
const chooser = f => [...open(f.source), 'tap=转发|bottom',
  'until=forward:true,forward_count:' + f.count + ',forward_target:' + f.same.id + ',forward_note:0'];
const addNote = ['key=tab', 'text=' + note, 'until=forward_note:' + note.length];
const receipt = (f, target, name) => [
  'until=forward:false,forward_receipt:true,task_id:' + f.source.id + ',error:false',
  ...(name ? shot(name) : []), tap('goToTarget'), 'until=task_id:' + target.id + ',config_loaded:true',
];

async function draft(c, f) {
  const target = f.cross;
  const intact = 'draft_quotes:1,draft:' + merged.length + ',sent_quotes:0,turns:1';
  await native(c, [...start, ...open(target), 'text=' + prior, 'until=draft:' + prior.length,
    'key=escape', 'until=session:false', ...chooser(f), ...shot('dialog'),
    tap('trimQuote'), 'until=forward_editing:true', 'key=cmd-a', 'text=' + edited, ...shot('edit'),
    tap('doneEditing'), 'until=forward_editing:false', tap('project'), 'until=forward_filter:true',
    ...shot('filter'), 'key=home', ...Array(f.projectIndex).fill('key=down'), 'key=enter',
    'until=forward_filter:false,forward_count:' + f.scoped, 'text=' + query,
    'until=forward_count:2,forward_target:' + f.same.id,
    'key=down', 'until=forward_target:' + target.id, 'key=up', 'until=forward_target:' + f.same.id,
    'key=down', 'until=forward_target:' + target.id, ...addNote, ...shot('search'),
    tap('saveToDraft'), ...receipt(f, target, 'draft-receipt'), 'until=' + intact, ...shot('draft'),
  ]);
  const saved = prefs(c);
  assert.equal(saved.drafts[target.id], merged);
  checkQuote(f, saved.draft_references[target.id], edited);
  // Do not let native() replace desktop.json on the second launch.
  await native(c, ['until=connected:true', ...(saved.project ? [] : ['tap=Checkout']),
    'until=scoped:true', ...open(target), 'expect=' + intact, ...shot('restored'),
    'key=enter', 'until=turns:2,draft:0,draft_quotes:0,sent_quotes:1,unconfirmed:false,error:false',
    'until=answered_turn:true,status:completed', ...shot('draft-sent'),
  ], null, null);
  assert.equal(prefs(c).draft_references[target.id], undefined);
  await checkSent(c, f, target, merged, edited);
}

async function send(c, f) {
  const keys = [];
  await through(c, req => {
    if (req.method === 'POST' && req.url === '/v1/tasks/' + f.same.id + '/reply') {
      keys.push(req.headers['idempotency-key']);
    }
    return false;
  }, client => native(client, [...start, ...chooser(f), ...addNote, 'key=cmd-enter',
      ...receipt(f, f.same, 'receipt'), 'until=turns:2,sent_quotes:1,draft_quotes:0,unconfirmed:false',
      'until=status:completed,answered_turn:true', ...shot('sent'), tap('openSourceSession'),
      'until=task_id:' + f.source.id + ',turns:1,sent_quotes:0,error:false', ...shot('source'),
    ]));
  assert.equal(keys.length, 1);
  assert.ok(keys[0], 'Missing idempotency key');
  const operation = await c.api('operations/' + keys[0]);
  assert.equal(operation.state, 'finished');
  assert.equal(operation.status, 200);
  assert.equal(operation.result.id, f.same.id);
  await checkSent(c, f, f.same, note, original);
}

const chooseCross = f => [...start, ...chooser(f), 'text=' + query,
  'until=forward_count:2,forward_target:' + f.same.id,
  'key=down', 'until=forward_target:' + f.cross.id, ...addNote];

async function vanished(c, f) {
  const unselected = 'forward:true,forward_count:1,forward_target:null,forward_visible:false,' +
    'forward_receipt:false,error:false,forward_note:' + note.length;
  await native(c, [...chooseCross(f), 'probe=archive', 'until=' + unselected,
    'key=cmd-enter', ...shot('vanished'), 'expect=' + unselected,
    'key=shift-tab', 'key=down', 'until=forward_target:' + f.same.id,
    'key=cmd-enter', ...receipt(f, f.same),
    'until=status:completed,turns:2,sent_quotes:1,unconfirmed:false,error:false',
  ], async step => {
    if (step === 'archive') await c.api('topics/' + f.cross.topic_id + '/archive', {});
  });
  await checkSent(c, f, f.same, note, original);
  assert.equal((await turns(c, f.cross)).length, 1);
}

async function reminder(c, f) {
  const route = 'tasks/' + f.cross.id;
  const {completed_event} = await c.api(route);
  assert.ok(completed_event);
  await c.api(route + '/reply-review', {completed_event});
  assert.equal((await c.api(route)).attention.kind, 'reply');
  await native(c, [...chooseCross(f), ...shot('reminder'),
    'key=cmd-enter', ...receipt(f, f.cross),
    'until=status:completed,turns:2,sent_quotes:1,queue:0,unconfirmed:false,error:false',
  ]);
  await checkSent(c, f, f.cross, note, original);
}

async function create(c, f) {
  await native(c, [...start, ...chooser(f), ...addNote, tap('newSessionOrTopic'),
    'until=form:true,form_kind:Topic,prompt:' + note.length + ',submit:true',
    'button=' + zh.removePrefix.trim() + '~' + f.source.title, ...shot('create'),
    'key=cmd-a', 'text=' + revised, 'until=prompt:' + revised.length, tap('backToSessions'),
    'until=forward:true,form:false,forward_target:' + f.same.id + ',forward_note:' + revised.length,
    ...shot('back'), tap('saveToDraft'), 'until=forward_receipt:true,forward:false,error:false',
  ]);
  const saved = prefs(c);
  assert.equal(saved.drafts[f.same.id], revised);
  checkQuote(f, saved.draft_references[f.same.id], original);
  assert.equal((await events(c, f.same)).filter(e => e.kind === 'started').length, 1);
}

async function excerpt(c, f) {
  // Drag over the first three ideographs of the answer at the default capture size.
  await native(c, [...start, ...open(f.source), 'drag=992,283,1036,283',
    'wait=400', 'forward-selection', tap('forwardSelection'),
    'until=forward:true,forward_note:0,forward_target:' + f.same.id, ...shot('excerpt'),
    'key=cmd-enter', ...receipt(f, f.same, 'excerpt-receipt'),
    'until=status:completed,turns:2,sent_quotes:1,unconfirmed:false,error:false',
  ]);
  await checkSent(c, f, f.same, '', original.slice(0, 3));
}

async function newTopic(c, f) {
  const keys = [];
  await through(c, (req, status) => {
    if (req.method === 'POST' && req.url === '/v1/topics/start') {
      keys.push(req.headers['idempotency-key']);
      console.log('Start topic with just a quote', status);
    }
    return false;
  }, client => native(client, [...start, ...chooser(f), tap('newSessionOrTopic'),
    'until=form:true,form_kind:Topic,prompt:0,submit:true',
    'key=cmd-enter', 'until=form:false,session:true,error:false',
    'until=status:completed,turns:1,answered_turn:true,sent_quotes:1,error:false',
    ...shot('created'), tap('openSourceSession'), 'until=task_id:' + f.source.id + ',turns:1',
  ]));
  assert.equal(keys.length, 1);
  assert.ok(keys[0]);
  const op = await c.api('operations/' + keys[0]);
  assert.equal(op.state, 'finished');
  assert.equal(op.status, 200);
  const {topic, task} = op.result;
  assert.notEqual(topic.id, f.source.topic_id);
  assert.equal(task.topic_id, topic.id);
  const turns = (await events(c, task)).filter(e => e.kind === 'started');
  assert.equal(turns.length, 1);
  assert.equal(turns[0].payload.prompt, '');
  checkQuote(f, turns[0].payload.references, original);
}

async function turns(c, target) {
  const {events} = await c.api('events?task_id=' + target.id + '&after=0');
  return events.filter(e => e.kind === 'started').map(e => e.payload);
}

async function delivered(c, f, target, key) {
  assert.ok(key, 'Missing reply key');
  const op = await c.api('operations/' + key);
  assert.equal(op.state, 'finished');
  assert.equal(op.status, 200);
  assert.equal(op.result.id, target.id);
  const messages = await turns(c, target);
  assert.equal(messages.length, 2, 'Expected exactly one additional turn');
  checkQuote(f, messages[1].references, original);
  return messages[1].prompt;
}

async function queue(c, f) {
  // readme_board.py keeps this turn running until the fixture receives a steer.
  const target = (await c.api('snapshot')).tasks.find(t => t.title === '排查重复的支付回调');
  assert.equal(target?.status, 'running');
  const route = 'tasks/' + target.id;
  const active = (await c.api(route + '?metrics=true')).session.active_turn_id;
  assert.ok(active);
  await native(c, [...start, ...chooser(f), 'text=' + target.title,
    'until=forward_count:1,forward_target:' + target.id + ',forward_note:0',
    'button=' + zh.addToQueue, ...shot('queue-target'), 'tap=' + zh.addToQueue,
    ...receipt(f, target), 'until=status:running,queue:1,sent_quotes:0,draft_quotes:0',
    'button=' + zh.restoreQueuedMessage, ...shot('queued'),
  ], null, {queue_default:true});

  const saved = prefs(c);
  assert.equal(saved.queue.length, 1);
  const [item] = saved.queue;
  assert.equal(item.task, target.id);
  assert.equal(item.stage, 'Waiting');
  assert.equal(item.text, '');
  checkQuote(f, item.references, original);
  assert.equal((await turns(c, target)).length, 1);
  assert.equal((await c.api(route + '?metrics=true')).session.active_turn_id, active);

  // Reopen the real outbox before releasing the provider. Only GPUI sends the queued reply.
  const writes = [];
  await through(c, req => {
    if (req.method === 'POST' && req.url === '/v1/' + route + '/reply') {
      writes.push(req.headers['idempotency-key']);
    }
    return false;
  }, client => native(client, [
    'until=connected:true', ...(saved.project ? [] : ['tap=Checkout']), 'until=scoped:true',
    'tap=' + target.title + '~·~' + zh.boardWorking,
    'until=task_id:' + target.id + ',status:running,queue:1,sent_quotes:0', 'probe=release',
    'until=queue:0,sent_quotes:1,unconfirmed:false,error:false',
    'until=status:completed,answered_turn:true', ...shot('queue-sent'),
  ], async step => {
    if (step === 'release') await c.api(route + '/steer', {expected_turn_id:active, prompt:'继续'});
  }, null));
  assert.deepEqual(writes, [item.id]);
  assert.equal(await delivered(c, f, target, item.id), '');
  assert.deepEqual(prefs(c).queue, []);
}

async function upload(c, f) {
  const file = path.join(c.dir, '退款明细.csv');
  const body = '订单号,退款金额\nR-1037,128.00\n';
  fs.writeFileSync(file, body);
  const id = createHash('sha256').update(body).digest('hex');
  const target = f.same;
  const note = '请核对附件中的退款金额。';
  const prior = '保留这笔订单的对账草稿。';
  const writes = [];
  let uploads = 0;
  await through(c, (req, status) => {
    if (req.method !== 'POST') return false;
    if (req.url === '/v1/attachments') {
      uploads++;
      assert.ok(status >= 200 && status < 300);
    }
    if (req.url === '/v1/tasks/' + target.id + '/reply') {
      const key = req.headers['idempotency-key'];
      writes.push(key);
      const pending = prefs(c).unknown[target.id];
      assert.equal(pending.item.id, key);
      assert.deepEqual(pending.item.uploads, [{id, name:path.basename(file)}]);
      checkQuote(f, pending.item.references, original);
    }
    return false;
  }, client => native(client, [
    ...start, ...chooser(f), 'key=tab', 'text=' + note, 'until=forward_note:' + note.length,
    // Full target list, 1440 x 868 capture. Drop inside the forward composer.
    'drop=720,650,' + file, 'until=forward_files:1,staged:0,error:false', ...shot('upload'),
    'key=cmd-enter', ...receipt(f, target),
    'until=sent_quotes:1,attachments:1,staged:0,draft_quotes:0,draft:' + prior.length,
    'until=status:completed,answered_turn:true,unconfirmed:false,error:false', ...shot('upload-sent'),
  ], null, {drafts:{[target.id]:prior}}));
  assert.equal(uploads, 1);
  assert.equal(writes.length, 1);
  const prompt = await delivered(c, f, target, writes[0]);
  const stored = path.join(fs.realpathSync(c.env.CALA_DATA_DIR), 'attachments', id, path.basename(file));
  assert.equal(prompt, note + '\nCala attachment: ' + stored);
  assert.equal(fs.readFileSync(stored, 'utf8'), body);
  assert.equal(prefs(c).drafts[target.id], prior);
}

// Each comparison starts with the same visits, transcripts and unread state as native.
async function reference(c, f, mode) {
  const {electron} = require('./electron.cjs');
  await electron(c, async ({page, one, open, shot}) => {
    const capture = name => shot('forward-' + name);
    const click = selector => one(selector).click();
    const task = t => click('.board-task-link[data-board-task="' + t.id + '"]');
    const composer = one('.session-compose textarea');
    const answer = page.locator('.chat-assistant').filter({hasText:original}).first();
    const field = one('.forward-footer textarea');
    const selected = t => page.locator('.forward-target-row[aria-selected=true]')
      .filter({hasText:t.title}).waitFor();
    const go = async (kind, name) => {
      const pill = '.message-actions[data-receipt="' + kind + '"] .forward-receipt-go';
      await one(pill).waitFor();
      await capture(name);
      await click(pill);
    };
    await open(process.env.THEME || 'light');
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    if (mode === 'draft') {
      await task(f.cross);
      await composer.fill(prior);
      await click('.session-back');
    }
    await task(f.source);
    await answer.hover();
    await answer.locator('.message-forward-btn').click();
    await selected(f.same);
    assert.equal(await one('.forward-quote-text').innerText(), original);
    if (mode === 'create') {
      await field.fill(note);
      await click('.forward-new-session');
      const intent = one('.topic-create-fields .topic-intent');
      await intent.waitFor();
      assert.equal(await intent.inputValue(), note);
      assert.equal(await one('.topic-create-fields .draft-reference-snippet').innerText(), original);
      await capture('create');
      await intent.fill(revised);
      await click('.forward-back-button');
      await selected(f.same);
      assert.equal(await field.inputValue(), revised);
      assert.equal(await one('.forward-quote-text').innerText(), original);
      await capture('back');
      return;
    }
    if (mode === 'draft') {
      await capture('dialog');
      await click('.forward-quote-edit');
      await one('.forward-quote-editor').fill(edited);
      await capture('edit');
      await click('.forward-quote-edit');
      await click('.forward-project-filter .agent-picker-trigger');
      const checkout = page.locator('.choice-menu-label').filter({hasText:/^Checkout$/});
      await checkout.waitFor();
      await capture('filter');
      await checkout.click();
      const search = one('.forward-search-field input');
      await search.fill(query);
      assert.equal(await page.locator('.forward-target-row').count(), 2);
      for (const [key, target] of [['ArrowDown', f.cross], ['ArrowUp', f.same], ['ArrowDown', f.cross]]) {
        await search.press(key);
        await selected(target);
      }
      await field.fill(note);
      await capture('search');
      await click('.forward-draft-button');
      await go('draft', 'draft-receipt');
      for (const name of ['draft', 'restored']) {
        if (name === 'restored') {
          await click('.session-back');
          await task(f.cross);
        }
        await one('.session-compose .draft-reference-snippet').waitFor();
        assert.equal(await one('.session-compose .draft-reference-snippet').innerText(), edited);
        assert.equal(await composer.inputValue(), merged);
        await capture(name);
      }
      await composer.press('Enter');
    } else {
      await field.fill(note);
      await click('.forward-footer-actions .settings-primary');
      await go('sent', 'receipt');
    }
    const isDraft = mode === 'draft';
    const target = isDraft ? f.cross : f.same;
    await one('.sent-reference-source').waitFor();
    await c.until(async () => (await c.api('tasks/' + target.id)).status === 'completed');
    await checkSent(c, f, target, isDraft ? merged : note, isDraft ? edited : original);
    await capture(isDraft ? 'draft-sent' : 'sent');
    if (!isDraft) {
      await click('.sent-reference-source');
      await answer.waitFor();
      await capture('source');
    }
  });
}

async function main(mode) {
  const cases = {draft, send, vanished, reminder, create, excerpt, start:newTopic, queue, upload};
  assert.ok(Object.hasOwn(cases, mode) || mode === 'reference', 'Unknown forward case ' + mode);
  if (mode !== 'reference') process.env.CALA_TEST_AX = '1';
  for (const name of mode === 'reference' ? ['draft', 'send', 'create'] : [mode]) {
    await withCore(async c => {
      const f = await prepare(c);
      if (mode === 'reference') await reference(c, f, name);
      else await cases[name](c, f);
      console.log('PASS forward', mode, name);
    });
  }
}
main(process.argv[2] || 'draft').catch(error => { console.error(error); process.exitCode = 1; });
