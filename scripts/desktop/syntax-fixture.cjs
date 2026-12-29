const fs = require('node:fs');
const path = require('node:path');
const original = [
  '// 退款与手续费，单位为分',
  'const FEE: u32 = 20;',
  '',
  'fn refund(total: u32) -> u32 {',
  '    let amount = total - FEE;',
  '    println!("退款金额 {amount}");',
  '    amount',
  '}',
  '',
  '#[test]',
  'fn check_refund() {',
  '    assert_eq!(refund(700), 680);',
  '}',
  '',
].join('\n');
const updated = original.replace('= 20;', '= 35;').replace('680);', '665);')
  .replace('退款金额', '退款后金额').replace('let amount', '// 同步流水\n    let amount');
async function seed(ctx) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const task = board.tasks.find(t => t.title === '核对退款金额');
  const cwd = fs.realpathSync((await ctx.api('tasks/' + task.id + '/files?path=')).root.path);
  if (!cwd.startsWith(fs.realpathSync(ctx.dir) + path.sep)) throw Error('Expected isolated workspace');
  ctx.sourceFile = path.join(cwd, 'accounting.rs');
  fs.writeFileSync(ctx.sourceFile, original);
}
module.exports = { seed, original, updated };
