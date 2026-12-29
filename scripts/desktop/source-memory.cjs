// A real Rust source file or a long Markdown document, in the private test checkout. This measures process
// footprint rather than keeping snapshots or protocol traces in either app.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {electron}=require('./electron.cjs');
const {native}=require('./native.cjs');
const {sample}=require('./performance.cjs');
const markdown=process.env.DOCUMENT_KIND==='markdown';
const file=markdown?'entries.md':'accounting.rs';
const count=markdown?2400:20000;
const end='本月核对完毕';

async function prepare(c){
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const task=board.tasks.find(t=>t.title==='核对退款金额');
  const cwd=fs.realpathSync((await c.api('tasks/'+task.id+'/files?path=')).root.path);
  assert(cwd.startsWith(fs.realpathSync(c.dir)+path.sep));
  const source=markdown?'# 对账清单\n\n'+Array.from({length:count},(_,i)=>
    '第 '+(i+1)+' 笔回单 · 核对 **到账时间** 和流水号。单据 '+(12931+i)+' 已归档。').join('\n\n')+'\n\n'+end+'。'
    :Array.from({length:count},(_,i)=>
    'pub const ORDER_'+String(i+1).padStart(5,'0')+': u32 = '+(i+1)+'; // 退款金额（分）').join('\n');
  fs.writeFileSync(path.join(cwd,file),source);
  c.bytes=Buffer.byteLength(source);
  console.log(c.bytes,'bytes',count,markdown?'paragraphs':'lines');
}
async function gpui(c){
  c.client='GPUI';
  await native({...c,timeout:120000},[
    'wait=730','wait=1990','click=65,354','wait=400','click=1150,302','wait=820',
    'click=1403,87','wait=480','click=1362,88','wait=820','expect=files:true','probe=tree',
    'click=1296,211','wait=740','until=tab:file,file_bytes:'+c.bytes,
    ...(markdown?[
      'until=preview:true,preview_blocks:'+(count+3),'wait=2500','expect=file_scroll:0','probe=read',
      'scroll=-18,867,434','wait=450','expect=preview_scrolled:true,preview_end:false','probe=wheel',
      'key=cmd-f','wait=260','text='+end,'until=file_hits:1,preview_end:true','wait=1320','probe=last',
      'key=escape','wait=720','expect=find_file:false','probe=hidden',
    ]:[
      'until=source_top:1','wait=2000','until=source_colored:true','wait=400','probe=read',
      'click=913,276','key=end','wait=1300','until=source_bottom:'+count,'probe=bottom',
      'tap=编辑','wait=2650','expect=file_edit:true,dirty:false','probe=edit',
    ]),
    'key=cmd-w','wait=3100','expect=tabs:0','probe=closed',
  ],(phase,pid)=>sample(c,phase,[[pid,'GPUI']]));
}
async function chromium(c){
  c.client='Electron';
  await electron(c,async({app,page,open,one})=>{
    const take=async phase=>{
      const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>[p.pid,p.type]));
      sample(c,phase,ids.filter(([p])=>p!==c.corePid));
    };
    const wait=ms=>page.waitForTimeout(ms);
    await open();
    await wait(2100);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await wait(400);
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await wait(820);
    await page.mouse.click(1403,87);
    await wait(480);
    await page.mouse.click(1362,88);
    await wait(820);
    const fileRow=page.locator('.files-row').filter({hasText:file}).first();
    await fileRow.waitFor();
    await take('tree');
    await fileRow.click();
    if(markdown){
      const pane=one('.tool-document-scroll');
      const tail=pane.locator('p').last();
      await tail.filter({hasText:end}).waitFor();
      await wait(3240);
      assert.equal(await pane.evaluate(el=>el.scrollTop),0);
      await take('read');
      await page.mouse.move(867,434);
      for(let i=0;i<18;i++){
        await page.mouse.wheel(0,86);
        await wait(18);
      }
      await wait(450);
      assert(await pane.evaluate(el=>el.scrollTop>0&&el.scrollTop+el.clientHeight<el.scrollHeight));
      await take('wheel');
      await page.keyboard.press('Meta+f');
      await wait(260);
      await one('.file-find input').fill(end);
      await wait(1320);
      assert(await tail.evaluate(el=>{
        const p=el.closest('.tool-document-scroll').getBoundingClientRect(),r=el.getBoundingClientRect();
        return CSS.highlights.get('cala-file-current')?.size===1&&p.y<=r.y&&r.bottom<=p.bottom;
      }));
      await take('last');
      await page.keyboard.press('Escape');
      await wait(720);
      await one('.file-find input').waitFor({state:'detached'});
      await take('hidden');
    }else{
      await one('.cm-line .tok-keyword').waitFor();
      await wait(3140);
      await take('read');
      await one('.cm-scroller').evaluate(el=>el.scrollTop=el.scrollHeight);
      await wait(1300);
      await page.locator('.cm-line').filter({hasText:'ORDER_20000'}).waitFor();
      await take('bottom');
      await one('.file-modes [aria-label="编辑"]').click();
      await wait(2650);
      await one('.cm-content[contenteditable=true]').waitFor();
      await take('edit');
    }
    await page.keyboard.press('Meta+w');
    await wait(3100);
    await one(markdown?'.tool-document-scroll':'.cm-scroller').waitFor({state:'detached'});
    await take('closed');
  });
}
(async()=>{
  for(let trial=1;trial<=Number(process.env.TRIALS||1);trial++){
    await withCore(async c=>{
      c.trial=trial;
      await prepare(c);
      for(const client of trial%2?[gpui,chromium]:[chromium,gpui]){
        if(process.argv.length>2&&!process.argv.includes(client.name))continue;
        await client(c);
      }
    });
  }
})().catch(e=>{console.error(e);process.exitCode=1});

