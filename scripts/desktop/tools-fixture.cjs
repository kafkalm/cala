// Use the same Core task and fullscreen defaults as fullscreen-test.cjs.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const session=['wait=600','wait=1950','click=65,354','wait=360','click=1150,302','wait=720','anchor=end'];
const fullscreen=[...session,'tap=展开会话','until=session_full:true,rail_width:240,tools:true,files:true,explorer_preferred:true','wait=650'];
// The PTY grid, selection drags and document pixel checks use the full stage.
const collapse=['tap=收起~Topic~侧栏','until=rail_width:0','wait=360'];
const menu=['tap=工具|bottom','until=tool_menu:true','wait=220'];
const options=['tap=文件选项','wait=220'];
const context=name=>['right_button='+name.replaceAll(' ','~'),'wait=220'];
async function workspace(ctx){
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const task=board.tasks.find(t=>t.title==='核对退款金额');
  const root=fs.realpathSync((await ctx.api('tasks/'+task.id+'/files?path=')).root.path);
  assert(root.startsWith(fs.realpathSync(ctx.dir)+path.sep),'Expected isolated checkout');
  return {root,task};
}
module.exports={fullscreen,collapse,menu,options,context,workspace};
