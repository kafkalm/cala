// node scripts/desktop/native-agents-test.cjs native | reference | both
// For the main UI, set CALA_REFERENCE_DESKTOP to the built Electron checkout.
const assert = require('node:assert/strict');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {electron} = require('./electron.cjs');

async function prepare({api, until}) {
  const parent = (await api('snapshot')).tasks.find(t => t.title === '核对退款金额');
  assert.equal(parent?.session.agent, 'codex');
  const route = 'tasks/' + parent.id;
  const events = 'events?task_id=' + parent.id + '&after=';
  const cursor = (await api(events + '0')).events.at(-1).id;
  await api(route + '/reply', {prompt: '请复核退款回单，并查看每日对账任务。', expected_idle: true});
  const rows = await until(async () => {
    const {events: rows} = await api(events + cursor);
    const terminal = rows.find(e => ['completed', 'failed', 'interrupted'].includes(e.kind));
    if (!terminal) return false;
    assert.equal(terminal.kind, 'completed');
    return rows;
  });
  // Verify the provider's public event stream before opening either client.
  assert.ok(!rows.some(e => e.kind === 'session.child'));
  const frames = rows.filter(e => e.kind === 'agent.frame' && e.payload.method === 'item/completed')
    .map(e => e.payload.params);
  const activity = frames.find(f => f.item.type === 'subAgentActivity');
  assert.equal(activity?.item.agentPath, '/root/回单复核');
  assert.notEqual(activity.item.agentThreadId, activity.threadId);
  const items = frames.filter(f => f.threadId === activity.threadId && f.turnId === activity.turnId)
    .map(f => f.item);
  const child = activity.item.agentThreadId;
  assert.deepEqual(items.find(i => i.tool === 'spawnAgent')?.receiverThreadIds, [child]);
  const result = items.find(i => i.tool === 'wait')?.agentsStates[child];
  assert.equal(result?.status, 'completed');
  assert.match(result.message, /回单金额一致/);
  const card = items.find(i => i.tool === 'automations.list')?.result.structuredContent.automations[0];
  assert.equal(card?.title, '每日退款对账');
  const answer = items.find(i => i.type === 'agentMessage').text;
  const widget = answer.match(/\uE200genui\uE202(.+?)\uE201/);
  assert.equal(JSON.parse(widget[1]).display_automation.id, card.id);
  return parent.id;
}

async function gpui(ctx, id) {
  assert.equal(process.platform, 'darwin', 'The capture driver uses AppKit button labels');
  const parent = 'task_id:' + id + ',turns:2,status:completed,child_events:0,error:false';
  const worker = '回单复核~·~已完成';
  await native(ctx, [
    'until=connected:true', 'button=核对退款金额~·~已完成', 'tap=核对退款金额~·~已完成',
    'until=' + parent, 'wait=560', 'tap=展开会话', 'until=session_full:true',
    'button=' + worker, 'move=5,3', 'wait=650', 'agents-parent',
    'tap=' + worker, 'button=在侧栏查看', 'move=5,3', 'wait=550', 'agents-inline',
    'tap=在侧栏查看', 'button=关闭详情', 'move=5,3', 'wait=650', 'agents-detail',
    'expect=split_ratio:56', 'drag=1022,472,891,471', 'until=split_ratio:42', 'button=关闭详情',
    'tap=关闭详情', 'move=5,3', 'wait=400', 'button=' + worker,
    'until=' + parent + ',session_full:true', 'wait=650', 'agents-restored',
    'tap=收回会话', 'until=' + parent + ',session_full:false',
  ]);
}

async function reference(ctx) {
  await electron(ctx, async ({open, page, one, shot}) => {
    await open(process.env.THEME || 'light');
    await page.locator('.project-name').filter({hasText: /^Checkout$/}).first().click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-expand').click();
    await one('.topic-rail-topbar').waitFor();
    const worker = one('.native-agents-single[data-status="completed"] button.native-agent-row');
    const card = page.locator('.automation-receipt').filter({hasText: '每日退款对账'});
    await worker.waitFor();
    assert.match(await worker.innerText(), /回单复核/);
    assert.equal((await card.innerText()).trim(), '每日退款对账');
    await shot('agents-parent');
    await worker.click();
    const inline = one('.native-agent-inline-detail');
    assert.match(await inline.locator('.native-agent-result').innerText(), /回单金额一致/);
    await shot('agents-inline');
    await inline.getByRole('button', {name: '在侧栏查看'}).click();
    const pane = one('.native-agent-inspector');
    await pane.waitFor();
    assert.match(await pane.locator('.native-agent-result').innerText(), /回单金额一致/);
    await shot('agents-detail');
    await pane.getByRole('button', {name: '关闭详情'}).click();
    await pane.waitFor({state: 'detached'});
    await worker.waitFor();
    assert.equal(await worker.getAttribute('aria-expanded'), 'false');
    await card.waitFor();
    assert.match(await page.locator('.chat-user').last().innerText(), /复核退款回单/);
    await shot('agents-restored');
  });
}

async function main() {
  const mode = process.argv[2] || (process.env.REFERENCE_ONLY ? 'reference' : process.env.NATIVE_ONLY ? 'native' : 'both');
  assert.ok(['native', 'reference', 'both'].includes(mode), 'Choose native, reference or both');
  process.env.CALA_DESKTOP_BENCH = '1';
  await withCore(async ctx => {
    const id = await prepare(ctx);
    if (mode !== 'reference') await gpui(ctx, id);
    if (mode !== 'native') await reference(ctx);
  });
}

if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
