// Exercise a real merge and its immutable diff inside the disposable checkout.
const {strict: assert} = require('node:assert');
const {execFileSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');

withCore(async ctx => {
  const task = (await ctx.api('snapshot')).tasks.find(t => t.title === '核对退款金额');
  const {root} = await ctx.api('tasks/' + task.id + '/files?path=');
  const cwd = fs.realpathSync(root.path);
  assert(cwd.startsWith(fs.realpathSync(ctx.dir) + path.sep));
  const git = (...args) => execFileSync('git', args, {cwd, encoding:'utf8'}).trim();
  const commit = (name, subject) => {
    fs.writeFileSync(path.join(cwd, name), 'export const ready = true;\n');
    git('add', name);
    git('commit', '-qm', subject);
  };
  commit('receipt.ts', 'Show receipt details');
  git('checkout', '-qb', 'review/rounding');
  commit('refund.ts', 'Fix partial refunds');
  commit('discount.ts', 'Handle coupon rounding');
  git('tag', 'v1.4.0');
  git('checkout', '-q', root.branch);
  commit('checkout.ts', 'Keep the cart on retry');
  git('merge', '-q', '--no-ff', 'review/rounding', '-m', 'Merge refund rounding fixes');
  const merge = git('rev-parse', 'HEAD');
  commit('price.ts', 'Refresh the receipt after checkout');
  fs.writeFileSync(path.join(cwd, 'discount.ts'), 'local changes\nsecond line\n');
  const start = git('rev-parse', 'HEAD');
  const count = git('rev-list', '--count', 'HEAD');
  const mainline = git('rev-list', '--first-parent', '--count', 'HEAD');
  await native(ctx, [
    'until=connected:true','wait=1700','tap=Checkout','until=scoped:true',
    'tap=核对退款金额~·~已完成','until=session:true','wait=600','tap=展开会话',
    'until=session_full:true,files:true','wait=700','tap=Git~Graph',
    'until=tab:graph,graph_files:1,graph_count:'+count,'tap=Merge~refund~rounding~fixes',
    'until=graph_selected:1,graph_files:2,graph_added:2,graph_removed:0','move=5,5','wait=460','git-merge',
    'tap=discount.ts|left','until=tab:file,document_diff:true,diff_added:1,editable:false,diff_scope:'+merge,
    'wait=420','git-diff','key=cmd-w','until=tab:graph,graph_selected:1',
    'key=cmd-f','wait=230','text=partial','until=graph_count:1,graph_files:1','wait=400','git-query',
    'tap=清空搜索|left','until=graph_count:'+count,'tap=当前与主分支','wait=400','tap=仅主线',
    'until=graph_scope:mainline,graph_count:'+mainline,'wait=350','git-mainline',
    'tap=仅主线','wait=400','tap=全部分支','until=graph_scope:all,graph_count:'+count,
    'key=cmd-w','until=tabs:0,files:true',
  ],null,{theme:'dark', locale:'zh-CN'});
  assert.equal(git('rev-parse', 'HEAD'), start);
  assert.equal(fs.readFileSync(path.join(cwd,'discount.ts'),'utf8'), 'local changes\nsecond line\n');
}).catch(e=>{ console.error(e); process.exitCode=1; });
