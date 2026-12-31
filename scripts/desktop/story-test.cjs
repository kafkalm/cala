// Replay protocol events into the same disposable Core the Electron references use.
const {strict: assert}=require('node:assert');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
async function verifyAttachment({env,until}){
 const fs=require('node:fs');
 const file=require('node:path').join(env.HOME,'Downloads','raw.bin');
 await until(()=>fs.existsSync(file)&&fs.statSync(file).size===4);
 assert.deepEqual(fs.readFileSync(file),Buffer.from([0,1,255,0]));
 console.log('Verified attachment in isolated Downloads, all four bytes unchanged');
}
async function prepareStory(c,prompt){
 const {api,until}=c;
 const board=()=>api("workspace/spaces/personal/snapshot?cards=true");
 const task=(await board()).tasks.find(s=>s.title==="核对退款金额");
 await api('tasks/'+task.id+'/reply',{prompt,expected_idle:true});
 await until(async()=>{const t=await api('tasks/'+task.id);if(t.status==='failed')throw Error('failed story');return t.status==='completed'&&(await board()).topics.some(s=>s.id===task.topic_id&&s.status==='done')});
 return task;
}
const selections=require('./selection-fixture.cjs');
const {collapse,menu}=require('./tools-fixture.cjs');
const documentStage=['until=session_full:true,rail_width:240,tools:true,files:true',...collapse].join(' ');
const wideStage=['tap=展开会话',documentStage,...menu,'tap=收起目录|left','until=tools:false,explorer_preferred:false'].join(' ');
const stories={
  ...Object.fromEntries(Object.entries(selections.cases).map(([k,c])=>[k,[c.prompt,'wait=970']])),
  context:['核对上下文', `wait=720 context-meter click=1297,818 until=context:true,ctx_used:5700,ctx_matches:20,ctx_shared:20,ctx_allowed:true
    wait=450 context-sample click=1079,595 wait=440 expect=ctx_skills:true context-skills
    click=1094,417 text=orders wait=280 expect=ctx_matches:2 context-filter click=1102,333 wait=350 expect=ctx_messages:true context-detail
    click=1092,422 key=cmd-a text=退款 wait=260 expect=ctx_matches:1,ctx_first:退款查询 context-chinese
    key=cmd-a text=none-here wait=220 expect=ctx_matches:0 context-no-match
    click=1268,765 wait=210 context-pending until=ctx_compact:succeeded wait=480 expect=ctx_used:null context-finished`],
  compactError:['fail compact', `wait=720 click=1297,818 until=ctx_allowed:true,ctx_used:5700,ctx_matches:20 wait=490
    click=1272,767 wait=150 until=ctx_compact:failed,ctx_allowed:true wait=380 context-failed
    click=1272,767 until=ctx_compact:running wait=690 until=ctx_compact:failed,ctx_allowed:true expect=ctx_used:5700 key=escape wait=260 expect=context:false`],
  largeText:['fixture-large-text', `click=1011,455 until=loaded:true,file_part:1,editable:false wait=460 text-start
    tap=下一页 until=file_part:2,editable:false wait=380 text-next tap=上一页 until=file_part:1,editable:false`],
  photos:['核对 8 张大图', `wait=1200 wait=1100 wait=850 photo-strip click=1132,572 wait=470
    expect=lightbox:true until=photo_width:3000 wait=280 photo-light key== key== key== key== wait=460 expect=zoom:200 photo-zoomed
    ${process.env.CALA_TEST_SCROLLBARS==='Always'?`drag=708,847,1180,847 wait=270 drag=1298,453,1298,790 wait=340 expect=photo_corner:true
      drag=1000,847,350,847 wait=270 drag=1298,652,1298,135 wait=340 expect=photo_origin:true`:''}
    key=escape wait=360 ${wideStage} wait=740 wait=630 wait=480 photo-expanded scroll=26,730,452 wait=510 wait=570 photo-middle
    scroll=-60,730,452 wait=530 photo-tail`],
  // The HTML button changes the chart height without closing WebKit. Check
  // AppKit focus before typing so key-down recovery cannot mask a missed click.
  chartInput:['展开退款分布', `native=surface:size:chat,149 expect=draft:0
    native=surface:34,16 native=surface:size:chat,443 native=web-responder
    native=click:1340,768 native=responder marked=zhong wait=150 expect-mark=5
    ime-anchor=0,990,743,1020,794,28 commit=中 expect-input=中 expect=draft:1
    native=surface:34,16 wait=590 wait=440 web=1/1/1 native=surface:size:chat,149 native=web-responder
    native=click:1340,768 native=responder ${process.env.CALA_TEST_BACKGROUND==='0'?'commit=k':'native=type-k'}
    expect-input=中k expect=draft:2`],
  chart:['展开退款分布', `wait=860 wait=910 wait=470 web=1/1/1 chart native=surface:size:chat,149
    native=surface:34,16 wait=450 wait=390 wait=620 web=1/1/1 native=surface:size:chat,443 chart-open
    click=32,28 wait=510 wait=430 web=1/1/1 native=surface:size:chat,443 chart-dark
    scroll=2,1100,570 wait=360 web=1/1/1 chart-scroll key=cmd-k wait=580 expect=goto:true web=1/1/1 chart-search
    key=escape wait=450 expect=goto:false web=1/1/1 native=surface:size:chat,443
    key=cmd-k wait=510 native=surface:34,16 wait=590 wait=440 expect=goto:true web=1/1/1 native=surface:size:chat,149
    resize=1050,868 wait=670 wait=470 expect=goto:true web=1/0/0
    key=escape wait=450 expect=goto:false web=1/1/1
    resize=1440,868 wait=620 wait=410 native=surface:size:chat,149 native=surface:close wait=370 web=0/0/0 chart-back`],
  wide:['生成宽图表', `wait=1180 wait=920 wait=460 web=1/1/1 viz-file
    ${wideStage} wait=650 wait=470 web=1/1/1 native=surface:size:1024,149 viz-wide
    native=surface:35,16 wait=460 wait=380 web=1/1/1 native=surface:size:1024,443 viz-wide-open`],
  pdfclose:['整理附件',`click=1055,436 ${documentStage} until=tab:file,loaded:true wait=620 click=369,477 wait=710 until=tabs:2,pdf_pages:2,pdf_visible:true
    native=surface:close wait=430 expect=tabs:1,pdf_visible:false native=responder`],
  docLinks:['fixture-doc-links',`click=1020,456 ${documentStage} until=tab:file,loaded:true,preview:true
    tap=折叠全部文件夹 until=tree_count:3 tap=文件选项 tap=定位当前文件 button=guide.md
    wait=420 link-guide click=767,390 until=tab:file,tabs:2,loaded:true,file_edit:true,cursor:3,selection:${Buffer.byteLength('  let count = 1;\n  println!("🦀");\n')}
    button=关闭~测~#+1.rs link-code key=cmd-w until=tabs:1,preview:true,files:true`],
  paths:['检查引用',`until=known_files:2 wait=320 path-preview
    click=1041,455 ${documentStage} wait=560 until=tab:file,cursor:3,file_bytes:56 path-line
    click=499,415 wait=530 until=tabs:2,preview:true,file_bytes:28 path-space
    click=399,478 wait=180 expect=tabs:2,known_files:2`],
  // The stable macOS gutter is 11px wider on each side with a mouse.
  // Hit the interior of each link with either scrollbar preference.
  html:['预览文档',`html-links click=1012,454 ${documentStage} wait=730 until=web_title:ReviewOne,tab:browser,page:sample.html html-view web=1/1/0
    chat-click=205,414 wait=570 until=tab:file,loaded:true,tabs:2 html-source web=1/0/0
    chat-click=163,414 wait=540 until=tab:file,loaded:true,tabs:3,image:false html-image
    chat-click=120,414 wait=610 until=tab:file,loaded:true,tabs:4,file_bytes:6 html-note
    click=620,762 key=cmd-a text=更新文档 key=enter wait=1240 until=file_bytes:15,status:completed,dirty:false html-updated
    scroll=4,870,129 wait=310 html-strip click=777,129 wait=740 until=web_title:ReviewTwo,tab:browser,page:sample.html html-refresh
    tap=新建工具标签 until=tool_menu:true wait=590 web=1/0/0 html-actions key=escape wait=390 web=1/1/0
    key=ctrl-shift-tab wait=360 expect=tabs:4,tab:file,file_bytes:15 key=ctrl-tab wait=290 expect=tab:browser key=cmd-w wait=260 expect=tabs:3 web=0/0/0`],
  review:['检索退款',`click=1011,455 ${documentStage} wait=680 wait=480 drag=746,269,838,269 wait=220 review-selection selected=退款记录 right=796,265 wait=270 review-menu expect=file_menu:true
    tap=添加批注 wait=410 text=这里增加核对日期 wait=310 review-edit expect=note_editor:true tap=保存批注 wait=410 expect=notes:1,note_editor:false review-saved
    tap=查看批注 wait=250 review-list click=899,461 wait=290 review-undo expect=notes:0,note_items:1
    click=604,433 wait=280 expect=notes:1 tap=加入消息 wait=310 review-composer expect=notes:0,note_items:0
    key=enter wait=1350 until=status:completed,draft:0`],
  shift:['检索退款',`click=1011,455 ${documentStage} wait=710 wait=460 tap=源码 until=file_edit:true wait=300 review-source
    drag=774,293,800,293 wait=190 right=789,292 wait=290 review-source-menu tap=添加批注 wait=340 text=请附票据 wait=170 tap=保存批注 wait=350 review-source-note expect=notes:1
    tap=源码 until=file_edit:true wait=230 click=836,252 key=cmd-left key=enter key=enter wait=1090 review-shifted tap=查看批注 wait=360 review-shifted-list tap=加入消息 wait=220 review-shifted-draft expect=notes:0,dirty:false key=enter wait=1520 until=status:completed,draft:0`],
  flowError:['检查图表语法',`click=1011,455 ${documentStage} wait=670 until=preview:true,tab:file,files:true
    until=doc_failed:1 wait=780 expect=doc_diagrams:0 doc-flow-error tap=源码 wait=375
    key=cmd-f wait=280 text=待核验 wait=410 expect=file_hits:1 key=escape wait=240
    tap=预览 wait=385 expect=doc_failed:1,preview:true key=cmd-w wait=310 expect=tabs:0,tools:true,files:true`],
  flow:['检查流程图',`click=1011,455 ${documentStage} wait=720 until=preview:true,tab:file,files:true
    until=doc_diagrams:1 wait=640 doc-flow tap=放大图片~·~Mermaid wait=520 expect=diagram:true,zoom:100 doc-flow-zoom
    key=escape wait=315 expect=lightbox:false key=cmd-f wait=270 expect=find_file:true key=escape wait=210 tap=收起目录 wait=650 expect=files:false,doc_diagrams:1 doc-flow-wide
    key=cmd-f wait=360 expect=find_file:true text=到账后 wait=460 expect=file_hits:1 key=escape wait=190
    tap=源码 wait=530 expect=preview:false key=cmd-f wait=290 expect=find_file:true text=visualize wait=320 expect=file_hits:1
    key=escape wait=220 tap=预览 wait=430 expect=doc_diagrams:1,preview:true key=cmd-w wait=330 expect=tabs:0,tools:true,files:true`],
  manual:['检查手册',`click=1011,455 until=doc_photos:1 wait=720 ${documentStage}
    until=preview:true,tab:file,files:true,doc_photos:1 wait=820 doc-picture
    click=868,502 wait=580 until=tab:file,image_zoom:100,tabs:2 wait=450 doc-picture-open
    key=cmd-w wait=470 expect=tabs:1,preview:true key=end wait=540 until=doc_failed:1 wait=370 doc-picture-last`],
  artwork:['核对封面',`click=1011,455 ${documentStage} wait=720 until=preview:true,tab:file,files:true wait=460 notes-metadata
    tap=收起目录 wait=640 expect=files:false notes-wide tap=源码 wait=370 expect=preview:false notes-wide-source
    tap=预览 wait=460 expect=preview:true tap=显示目录 wait=620 expect=files:true
    tap=mark.png|top wait=590 until=tab:file,image_zoom:100 wait=420 image-file
    tap=缩小图片 wait=440 expect=image_zoom:75 image-small
    tap=重置缩放 wait=310 expect=image_zoom:100 tap=放大图片 tap=放大图片 wait=470 expect=image_zoom:150,image_overflow:true image-150
    move=940,561 scroll-x=-1,940,561,460 wait=540 expect=image_right:true image-panned
    scroll-x=1,940,561,460 wait=540 expect=image_left:true,image_overflow:true
    ${process.env.CALA_TEST_SCROLLBARS==='Always'?'drag=865,853,1090,853 move=940,561 wait=360 expect=image_right:true drag=1080,853,810,853 move=940,561 wait=360 expect=image_left:true,image_overflow:true':''}
    tap=重置缩放 wait=430 expect=image_zoom:100,image_overflow:false,image_right:false right=849,315 wait=320 expect=copy_menu:image key=escape wait=250
    key=cmd-w wait=390 expect=tabs:1,preview:true`],
  lookup:['检索退款',`click=1011,455 ${documentStage} wait=680 wait=480 expect=tab:file,preview:true lookup-original
    key=pagedown wait=300 expect=preview_scrolled:true,preview_end:false
    key=end wait=300 expect=preview_end:true key=pageup wait=300 expect=preview_scrolled:true,preview_end:false
    key=home wait=290 expect=file_scroll:0
    key=cmd-f wait=220 text=退款 wait=440 wait=340 lookup-find expect=find_file:true,file_hits:3,file_hit:1,preview:true
    key=shift-enter wait=60 wait=90 wait=190 wait=180 wait=130 expect=file_hit:3,preview_end:true lookup-last
    key=enter wait=60 wait=90 wait=190 wait=180 wait=130 expect=file_hit:1,file_scroll:0 lookup-first
    key=cmd-a text=50 wait=60 wait=90 wait=190 wait=180 wait=130 expect=file_hit:1,file_hits:1,preview_scrolled:true,preview_end:false lookup-middle
    key=cmd-a text=退款 wait=350 wait=360 expect=file_hit:1,file_hits:3,file_scroll:0
    tap=源码 wait=390 lookup-source expect=find_file:true,file_hits:3,preview:false
    key=escape wait=210 expect=find_file:false key=cmd-f wait=240 expect=find_file:true,file_hits:3
    key=cmd-a text=回单 wait=300 expect=file_hits:101 key=enter wait=350 expect=file_hit:2
    key=escape wait=180 click=400,762 key=cmd-f wait=390 expect=find_file:false lookup-chat-find`],
  conflict:['整理附件',`click=1055,436 ${documentStage} wait=450 expect=tabs:1,inline_file:true,editable:true,file_bytes:65,preview:true
    tap=源码 until=file_edit:true wait=260 key=cmd-a text=保留修改 wait=220 expect=dirty:true click=323,477 wait=280
    until=dirty:true,conflict:true expect=tabs:1,inline_file:true conflict-snapshot`],
  artifacts:['整理附件',`file-cards click=1055,436 ${documentStage} wait=450
    expect=tabs:1,inline_file:true,editable:true,file_bytes:65,preview:true snapshot-file
    click=323,477 wait=500 wait=280 expect=tabs:1,editable:true,inline_file:false,file_bytes:15 current-file
    click=403,477 wait=620 wait=1250 wait=870 expect=tabs:2,pdf_pages:2,pdf_visible:true,pdf_page:1,editable:false pdf
    tap=操作|bottom wait=260 expect=pdf_controls:true tap=放大 wait=360 tap=缩小 wait=340 tap=适合窗口 wait=360 tap=下一页 wait=840 wait=780 expect=pdf_page:2,pdf_visible:true pdf-page2
    tap=关闭|bottom wait=420 expect=pdf_controls:false,pdf_page:2
    tap=新建工具标签 until=tool_menu:true wait=370 expect=pdf_visible:false pdf-menu
    key=escape wait=380 expect=pdf_visible:true,pdf_page:2 key=ctrl-shift-tab wait=250 expect=tabs:2,file_bytes:15
    key=ctrl-tab wait=520 expect=pdf_visible:true,pdf_page:2
    click=465,476 wait=520 wait=250 expect=tabs:2,pdf_visible:true,pdf_page:2 raw`],
  log:['检查长日志','expect=steps:1 log-closed click=1107,425 wait=290 click=1110,487 wait=380 expect=expanded:2 anchor=log log-first scroll=-8,1133,588 wait=260 same=log log-next click=1110,486 wait=240 expect=expanded:1 log-folded'],
  plan:['核对执行计划', 'expect=plans:1 story-plan click=1064,557 wait=220 expect=groups:1 anchor=plan story-plan-open click=1070,552 wait=260 expect=expanded:1 same=plan story-plan-read click=1070,552 wait=260 expect=expanded:0 anchor=end'],
  detail:['详细核对计划','expect=plans:1,steps:4 plan-timeline click=1108,551 wait=230 expect=expanded:1 plan-details'],
  browser:['浏览测试页面','browser-status expect=steps:1 click=1108,425 wait=200 expect=expanded:1 browser-result'],
  process:['检查退款并修复', `expect=patch_count:2 process
    click=1110,425 wait=340 expect=expanded:1 activity
    click=1102,517 wait=200 expect=expanded:2 activity-step
    click=1102,517 wait=180 click=1102,588 move=5,3 wait=620 activity-diff
    click=1102,657 move=5,3 wait=660 expect=patches:1 activity-patch
    scroll=-7,1008,488 wait=320 activity-scroll
    ${wideStage} move=5,3 wait=460 activity-full expect=expanded:2,patches:1
    tap=展开对比 wait=470 wait=410 expect=tab:diff,expanded:2,patches:1 activity-tab
    click=764,229 wait=210 activity-fold click=764,229 wait=220 activity-unfold`],
  code:['整理返回值', `move=5,3 wait=1800 wait=600 return-value ${wideStage} wait=450 return-wide`],
  selection:['整理返回值', `right=1030,269 until=copy_menu:text message-menu
    click=1080,292 until=copy_menu: click=1350,779 wait=150 key=cmd-v wait=320 expect-reply=full key=cmd-a key=backspace until=draft:0 wait=420
    drag=992,269,1055,269 wait=220 selected=支付结果 right=1030,269 wait=250 text-menu expect=copy_menu:text
    key=enter until=copy_menu: click=1350,779 wait=150 key=cmd-v until=draft:4 expect-input=支付结果 key=cmd-a key=backspace until=draft:0 wait=420
    right=1345,180 until=copy_menu:text question-menu key=enter until=copy_menu:
    click=1350,779 wait=150 key=cmd-v until=draft:5 expect-input=整理返回值 key=cmd-a key=backspace until=draft:0 wait=420
    right=1030,269 until=copy_menu:text key=escape until=copy_menu: text-dismiss`],
  image:['生成图标', `expect=failed_images:1,generated:0 gen-failed
    click=1338,581 until=generated:1,failed_images:1,working_cards:1 wait=390 wait=440 expect=working_cards:1 gen-retried
    right=1193,486 wait=220 gen-menu expect=copy_menu:image focus=save key=escape wait=140 expect=copy_menu: focus=back click=1193,486 wait=320 expect=lightbox:true gen-zoom right=721,451 wait=210 expect=copy_menu:image key=escape expect=lightbox:true key=escape expect=lightbox:false`],
  diagram:['画出流程', 'button=放大图片~·~Mermaid mermaid tap=放大图片~·~Mermaid until=diagram:true,zoom:100 mermaid-modal click=784,35 wait=320 expect=zoom:125 mermaid-in key=- wait=320 expect=zoom:100 key== key== wait=260 expect=zoom:150 key=0 wait=220 expect=zoom:100 key=escape wait=300 expect=lightbox:false'],
};
async function run(which){
  process.env.CALA_DESKTOP_BENCH='1';
  const [prompt,actions]=stories[which];
  await withCore(async c=>{
    const task=await prepareStory(c,prompt);
    const steps=('wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 '+actions).trim().split(/\s+/);
    if(selections.cases[which])steps.push(...selections.actions(which));
    if(which==='selection'){
      const {entries}=await c.api('tasks/'+task.id+'/session/history?turns=true');
      const reply=entries.at(-1).text;
      steps.splice(steps.indexOf('expect-reply=full'),1,'expect=draft:'+Array.from(reply).length,'expect-input='+reply);
    }
    await native(c,steps);
    if(which==='artifacts')await verifyAttachment(c);
    if(which==='context'||which==='compactError'){
      const {events}=await c.api('events?task_id='+task.id+'&tail=true');
      const starts=events.filter(e=>e.kind==='session.compact'&&e.payload.status==='running');
      const count=which==='context'?1:2;
      assert.equal(starts.length,count);
      assert.equal(new Set(starts.map(e=>e.payload.id)).size,count);
    }
    if(which==='conflict'){
      const response=await fetch(c.env.CALA_URL+'/v1/tasks/'+task.id+'/file?path=result.md',{headers:{Authorization:'Bearer '+c.env.CALA_TOKEN}});
      assert.equal(response.status,200);
      assert.equal(await response.text(),'# 当前文件\n');
    }
    if(which==='review'||which==='shift'){
      const events=(await c.api('events?task_id='+task.id+'&tail=true')).events;
      const prompt=events.filter(e=>e.kind==='started').at(-1).payload.prompt;
      const citation=which==='review'?'选中文本\n> 退款记录\n\n修改意见：这里增加核对日期':'选中文本 · L5\n> 首笔\n\n修改意见：请附票据';
      assert.equal(prompt,'请按以下批注修改文件：review.md\n\n1. '+citation);
    }
    if(which==='image'){
      const page=await c.api('events?task_id='+task.id+'&tail=true');
      const retries=page.events.filter(e=>e.kind==='started'&&e.payload.prompt==='请只重新生成上次请求中失败的图片。');
      assert.equal(retries.length,1);
    }
    console.log('Verified',which);
  });
}
module.exports={prepareStory,verifyAttachment};
if(require.main===module)run(process.argv[2]).catch(e=>{console.error(e);process.exitCode=1});
