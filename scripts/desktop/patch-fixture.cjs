// Generate the same real Git history before launch in both renderers.
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
module.exports=async function preparePatch(ctx,tabs=false){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const root='tasks/'+board.tasks.find(t=>t.title==='核对退款金额').id;
  const cwd=fs.realpathSync((await ctx.api(root+'/files?path=')).root.path);
  if(!cwd.startsWith(fs.realpathSync(ctx.dir)+path.sep))throw Error('Expected isolated workspace');
  const git=(...args)=>execFileSync('git',args,{cwd,env:ctx.env,stdio:'pipe'});
  const file=path.join(cwd,'totals.txt');
  const rows=Array.from({length:220},(_,i)=>'订单 '+String(i+1).padStart(3,'0')+'   ¥'+(i*29+3)+'.00');
  if(tabs) rows[1]='订单\t核对🦀';
  fs.writeFileSync(file,rows.join('\n')+'\n');
  git('add','--','totals.txt');
  git('commit','-qm','test(checkout): record totals');
  for(const n of [4,24,44,64,84,104,124,144,164,184,204])rows[n-1]+=' 已复核';
  fs.writeFileSync(file,rows.join('\n')+'\n');
  const head=await ctx.api(root+'/changes?head=true&path=totals.txt');
  if(!head.text.includes('订单 204')||head.text.includes('已复核'))throw Error('Expected committed text');
  const blocks=[];
  for(let start=0;start<220;start+=20){
    const block=rows.slice(start,start+7);
    block.splice(3,0,block[3].replace(' 已复核',''));
    blocks.push(block.join('\n'));
  }
  return {file,rows,selection:blocks.join('\n\n')};
};

async function recordsFile(ctx, text){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const file='tasks/'+board.tasks.find(t=>t.title==='核对退款金额').id+'/file';
  const resp=await fetch(ctx.env.CALA_URL+'/v1/'+file+'?path=totals.txt',{headers:{Authorization:'Bearer '+ctx.env.CALA_TOKEN}});
  if(!resp.ok)throw Error('Read search input failed');
  await ctx.api(file,{path:'totals.txt',text,expected:await resp.text()},'PUT');
}
async function reader(ctx) {
  const first='订单\t核对🦀', second='这是中文换行选择检查'.repeat(4);
  const text=[first, second, ...Array.from({length:398},(_,i)=>'金额记录 '+(i+3))].join('\r\n');
  await recordsFile(ctx,text);
  return {first,second,text};
}
module.exports.recordsFile=recordsFile;
module.exports.reader=reader;
