// Real database, loopback Core and isolated Codex protocol fixture.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { withCore } = require('./core.cjs');
const { native } = require('./native.cjs');
const { ready, settings, tap } = require('./settings-steps.cjs');

const snapshot = ctx => ctx.api('workspace/spaces/personal/snapshot?cards=true');
async function projectPath(ctx) {
  const project = (await snapshot(ctx)).projects.find(p => p.name === 'Checkout');
  return 'projects/' + project.id;
}

// The project row includes its temporary workdir. AppKit only resolves buttons
// and checkboxes, so click the row and the text field inside the private window.
const entry = [
  ready, settings.general, tap('项目', '365,530'), 'until=settings:6 wait=350',
  'click=655,372 until=project_details:true wait=350 click=588,221',
  'until=project_tab:1,radar_running:true,sources_view:true move=5,3 wait=350',
];
const feedback = tap('反馈', '596,281');
const sourcesTab = tap('来源', '598,101');
const issue = tap('保存草稿后闪退', '544,262');
const evidenceSearch = tap('搜索此问题的反馈', '1366,310');
const foreground = process.platform === 'darwin' ? 'native=activate window=state' : 'window=state';
const steps = (...actions) => [...entry, ...actions].join(' ').trim().split(/\s+/);

async function seed(ctx) {
  const project = await projectPath(ctx);
  const base = project + '/radar';
  await ctx.api(project, { default_model: 'radar-codex' }, 'PATCH');
  const reports = [['应用内反馈', '保存草稿后闪退'], ['用户群', '切换项目后再点保存草稿，应用就闪退了。']];
  for (const [i, [target, text]] of reports.entries()) {
    const { id } = await ctx.api(base + '/sources', { kind: 'push', target });
    await ctx.api(base + '/sources/' + id + '/messages', { external_id: 'message' + i, text });
    await ctx.until(async () => (await ctx.api(base)).findings.some(f => f.evidence_count === i + 1));
  }
  // Start the real Topic with the interactive fixture, not the classifier.
  await ctx.api(project, { default_model: 'fixture-worker' }, 'PATCH');
  return base;
}

async function screens(ctx) {
  await seed(ctx);
  await native(ctx, steps(
    feedback, 'until=radar:true,issue_count:1,issue:false wait=350 radar-list',
    issue, 'until=issue:true,evidence:2 move=5,3 wait=350 radar-detail',
    sourcesTab, 'until=sources_view:true,sources:2 move=5,3 wait=320 radar-sources',
    tap('应用内反馈', '634,263'), 'until=sources_open:true wait=350 radar-config',
  ));
}

async function sources(ctx) {
  const base = (await projectPath(ctx)) + '/radar';
  const policy = tap('自动处理', '1375,207');
  const run = tap('雷达运行', '1375,165');
  await native(ctx, steps(
    'project-radar', tap('添加来源', '1324,341'), 'until=sources_open:true wait=340 radar-add',
    tap('飞书 / Lark 群', '786,289'), 'wait=710 radar-feishu',
    tap('邮箱 · IMAP', '803,373'), 'wait=810 radar-imap',
    tap('推送', '799,381'), 'wait=520 radar-push click=720,568 text=客户反馈 wait=420 radar-typed',
    tap('添加来源|bottom', '713,662'), 'until=sources:1,sources_open:false move=5,3 wait=350 radar-one',
    feedback, 'until=radar:true,sources:1,sources_view:false wait=350 radar-board probe=source',
    tap('雷达 运行中', '1350,104'), 'until=radar_controls:true',
    policy, 'until=radar_auto:true,radar_saving:false',
    policy, 'until=radar_auto:false,radar_saving:false',
    run, 'until=radar_running:false,radar_saving:false probe=paused',
    run, 'until=radar_running:true,radar_saving:false key=escape until=radar_controls:false',
    sourcesTab, 'until=sources_view:true move=5,3 wait=350 radar-sources-one',
    tap('暂停 客户反馈', '1334,272'), 'until=radar_enabled_sources:0 probe=disabled',
    tap('客户反馈', '425,272'), 'until=sources_open:true wait=350 radar-source-off',
  ), async stage => {
    const state = await ctx.api(base);
    if (stage === 'source') assert.equal(state.sources[0].target, '客户反馈');
    if (stage === 'paused') {
      assert.equal(state.running, false);
      assert.equal(state.auto_start, false);
    }
    if (stage === 'disabled') assert.equal(state.sources[0].enabled, false);
  });
}

async function launched(ctx, base) {
  base ||= (await projectPath(ctx)) + '/radar';
  await ctx.until(async () => {
    const finding = (await ctx.api(base + '/findings')).findings[0];
    if (!finding?.topic_id) return false;
    const state = await snapshot(ctx);
    const tasks = state.tasks.filter(t => t.topic_id === finding.topic_id);
    if (!tasks.length || tasks[0].status !== 'completed') return false;
    assert.equal(tasks.length, 1);
    const topics = state.topics.filter(t => t.id === finding.topic_id);
    assert.equal(topics.length, 1);
    if (topics[0].status !== 'done') return false;
    return true;
  });
  console.log('PASS radar linked one completed task');
}

async function decision(ctx) {
  const base = await seed(ctx);
  const finding = async () => (await ctx.api(base + '/findings')).findings[0];
  const initial = await finding();
  assert.equal(initial.source_count, 2);
  assert.equal(initial.evidence_count, 2);
  await native(ctx, steps(
    feedback, 'until=radar:true,issue_count:1', issue, 'until=evidence:2 wait=350',
    evidenceSearch, 'wait=300 text=切换 until=evidence:1 wait=320 radar-evidence-search',
    evidenceSearch, 'until=evidence:2', tap('归档|right', '868,805'),
    'until=issue_count:0,undo_issue:true,error:false wait=350 radar-archived probe=archived',
    tap('撤销归档', '1366,162'), 'until=issue_count:1,undo_issue:false wait=350 radar-restored probe=restored',
    issue, 'until=evidence:2 wait=350', foreground, tap('启动 Topic', '1325,805'),
    'until=bot_view:kanban,scoped:true,error:false probe=launched',
    'until=done_cards:2,error:false move=5,3 wait=1100 radar-launched',
    'expect=bot_view:kanban,scoped:true,done_cards:2,error:false',
  ), async stage => {
    if (stage === 'launched') return launched(ctx, base);
    const record = await finding();
    assert.equal(record.status, stage === 'archived' ? 'archived' : 'pending');
    assert.equal(record.id, initial.id);
  });
  await launched(ctx, base);
  console.log('Two Core source reports, search, archive, undo and one linked Topic verified.');
}

async function seedPages(ctx) {
  const project = await projectPath(ctx);
  const base = project + '/radar';
  await ctx.api(project, { default_model: 'radar-codex' }, 'PATCH');
  const source = await ctx.api(base + '/sources', { kind: 'push', target: '测试通道' });
  const findings = async () => (await ctx.api(base + '/findings?limit=95')).findings;
  // The classifier returns groups in reverse order. Commit the first 43 before
  // adding the shared issue so that it is visible on page one for any batch size.
  for (let i = 0; i < 88; i++) {
    if (i === 43) await ctx.until(async () => (await findings()).length === 43);
    const text = i < 43 ? '问题' + i + '闪退' : 'Login failed on path ' + i;
    await ctx.api(base + '/sources/' + source.id + '/messages', { external_id: 'item' + i, text });
  }
  await ctx.until(async () => {
    const rows = await findings();
    return rows.length === 44 && rows[0].title === 'Login fails' && rows[0].evidence_count === 45;
  });
}

async function paging(ctx) {
  await seedPages(ctx);
  await native(ctx, steps(
    feedback, 'until=issue_count:40 move=5,3 wait=380 radar-many',
    tap('Login fails', '544,262'), 'until=evidence:40 wait=350',
    'scroll=-58,1181,638 move=5,3 until=evidence:45 wait=350 radar-more-reports',
    'scroll=-48,613,608 move=5,3 until=issue_count:44 wait=350 radar-more-issues',
    tap('刷新列表', '1385,161'), 'until=radar_pages_busy:false expect=issue_count:44,evidence:45,issue:true',
    'click=1180,166 text=问题4 until=issue_count:4 text=1 until=issue_count:1,issue:false wait=350 radar-one-result',
    tap('清空搜索|right', '1335,161'), 'until=issue_count:40,issue:false,radar_pages_busy:false',
    tap('已归档|right', '630,166'), 'until=radar_filter:4,issue_count:0,radar_pages_busy:false',
    tap('待处理|right', '308,166'), 'until=radar_filter:0,issue_count:40,radar_pages_busy:false',
  ));
  console.log('Cursor paging verified across 44 findings and 45 reports, including refresh and search.');
}

// The existing classifier fixture holds one batch, then omits just one ID.
// A real restart must change the batch ID and a retry must only resend that ID.
async function analysis(ctx) {
  // Trace mode replaces fixture-lead in the catalog, so the standard workspace
  // race cannot start. Keep the same project order without seeding unrelated tasks.
  for (const name of ['Cala', 'Checkout']) {
    const workdir = path.join(ctx.dir, name);
    fs.mkdirSync(workdir);
    await ctx.api('projects', { name, workdir, space_id: 'personal' });
  }
  const trace = ctx.env.CALA_TEST_RADAR_TRACE;
  const project = await projectPath(ctx);
  const base = project + '/radar';
  await ctx.api(project, { default_model: 'radar-codex' }, 'PATCH');
  const { id } = await ctx.api(base + '/sources', { kind: 'push', target: '测试通道' });
  for (const text of ['hold analysis', 'incomplete', 'Add PDF export']) {
    await ctx.api(base + '/sources/' + id + '/messages', { external_id: text, text });
  }
  const first = await ctx.until(async () => (await ctx.api(base)).analysis_id);
  const restart = tap('重启分析', '1267,101');
  await native(ctx, steps(
    feedback, 'until=radar:true,radar_analysis:Analyzing,radar_analysis_pending:3',
    foreground, restart, 'probe=restarted until=radar_analysis:Waiting,radar_analysis_pending:1,issue_count:1',
    'probe=partial', restart, 'until=radar_analysis:Idle,radar_analysis_pending:0,issue_count:2,error:false',
  ), async stage => {
    if (stage === 'restarted') {
      await ctx.until(async () => {
        const state = await ctx.api(base);
        return state.running && state.analysis_id && state.analysis_id !== first;
      });
      fs.writeFileSync(trace + '.release', '');
      await ctx.until(async () => {
        const state = await ctx.api(base);
        return !state.analysis_id && state.analysis_pending === 1 && state.findings.length === 1;
      });
      console.log('Core restarted analysis and committed one finding with one pending report.');
    } else {
      const state = await ctx.api(base);
      assert.equal(state.findings[0].title, 'Export as PDF');
      assert.deepEqual(state.analysis_errors.map(e => e.external_id), ['incomplete']);
      fs.writeFileSync(trace + '.retry', '');
    }
  });
  const state = await ctx.api(base);
  assert.equal(state.running, true);
  assert.deepEqual(state.analysis_errors, []);
  assert.deepEqual(state.findings.map(f => f.evidence_count), [1, 1]);
  assert.deepEqual(JSON.parse(fs.readFileSync(trace, 'utf8').trim().split('\n').at(-1)).reports, ['incomplete']);
}

async function runAnalysis() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-radar-'));
  const previous = process.env.CALA_TEST_RADAR_TRACE;
  const empty = process.env.EMPTY;
  process.env.EMPTY = '1';
  process.env.CALA_TEST_RADAR_TRACE = path.join(dir, 'analysis.jsonl');
  try {
    await withCore(analysis);
  } finally {
    if (empty === undefined) delete process.env.EMPTY;
    else process.env.EMPTY = empty;
    if (previous === undefined) delete process.env.CALA_TEST_RADAR_TRACE;
    else process.env.CALA_TEST_RADAR_TRACE = previous;
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

module.exports = { seed, seedPages, launched };
const cases = { screens, sources, decision, paging, analysis };
if (require.main === module) (async () => {
  for (const key of process.argv.length > 2 ? process.argv.slice(2) : Object.keys(cases)) {
    if (key === 'analysis') await runAnalysis();
    else await withCore(cases[key]);
  }
})().catch(e => { console.error(e); process.exitCode = 1; });
