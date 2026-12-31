// End-to-end events against a disposable Core. The browser target only listens on loopback.
const assert=require('node:assert/strict');
const http=require('node:http');
const {once}=require('node:events');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const fs=require('node:fs');
const path=require('node:path');
const {fullscreen,collapse,menu,options,context,workspace}=require('./tools-fixture.cjs');
const enter=[...fullscreen,...collapse];
const open=['tap=totals.txt|top','until=tab:file,tabs:1,loaded:true,dirty:false,file_edit:true','wait=450'];
const empty=['until=tabs:0,tools:true,files:true','button=文件选项'];
const diff='tap=对比上次提交，查看未提交的更改';
function route(ctx){
  return ctx.api('workspace/spaces/personal/snapshot?cards=true').then(b=>'tasks/'+b.tasks.find(t=>t.title==='核对退款金额').id+'/file');
}
async function files(ctx){
  const endpoint=await route(ctx);
  const read=async()=>{
    const resp=await fetch(ctx.env.CALA_URL+'/v1/'+endpoint+'?path=totals.txt',{headers:{Authorization:'Bearer '+ctx.env.CALA_TOKEN}});
    assert.equal(resp.status,200);return resp.text();
  };
  const original=await read();
  const next=original+'修改';
  const samples=await native(ctx,[...enter,...open,'document','tap=源码','until=file_edit:true','editing',
    'key=cmd-right','text=修改','wait=1100','expect=dirty:false,conflict:false','probe=autosave',
    diff,'until=document_diff:true,file_edit:false','wait=350','file-diff','click=1240,642','wait=420','expect=tabs:2','diff',
    'key=cmd-w','wait=300','expect=tabs:1,tab:file','tap=源码','wait=220','probe=external',
    'key=cmd-right','text=草稿','wait=1050','expect=dirty:true,conflict:true','conflict','key=cmd-w','wait=250','expect=discard:true','discard',
    'key=escape','wait=250','expect=dirty:true,discard:false','key=escape','wait=300','anchor=closed',
    'click=1150,302','wait=680','tap=展开会话','until=session_full:true,rail_width:0,tools:true,files:true','wait=530',
    'expect=tabs:1,tab:file,dirty:true,conflict:true','restored-conflict',
    // Quit from the adjacent diff. The conflict must keep the app open and
    // select the draft. Cancel, then discard just that tab, leaving the diff.
    'click=1240,642','until=tabs:2,diff_scope:all','key=cmd-q','until=discard:true,dirty:true,conflict:true,tabs:2',
    'key=escape','until=discard:false,dirty:true,conflict:true,tabs:2',
    'native=terminate','until=discard:true,dirty:true,conflict:true,tabs:2',
    'key=escape','until=discard:false,dirty:true,conflict:true,tabs:2',
    'key=cmd-w','until=discard:true','tap=放弃更改','until=discard:false,tabs:1,diff_scope:all',
    'probe=afterDiscard'],async name=>{
    if(name==='autosave')assert.equal(await read(),next);
    if(name==='external')await ctx.api(endpoint,{path:'totals.txt',text:'外部修改',expected:next},'PUT');
  });
  assert.ok(samples.afterDiscard,'Quit bypassed the unsaved file conflict');
  assert.equal(await read(),'外部修改');

  // No wait between typing and closing. The end of a capture script calls
  // cx.quit() directly (NSApplication.terminate), bypassing the Quit action.
  for(const [text,steps] of [['关窗前最后一次修改🦀',['native=close']], ['直接退出前修改🦀',[]]]) {
    await native(ctx,[...enter,...open,'tap=源码','wait=220','expect=file_edit:true',
      'key=cmd-a','text='+text,'expect=dirty:true,conflict:false',...steps]);
    assert.equal(await read(),text,'File did not contain the last edit after '+(steps.length?'window close':'app quit'));
  }
  console.log('PASS Core readback after immediate window close and direct app termination');
}
async function servePreview(visit){
  const requests=[];
  const server=http.createServer((req,res)=>{
    requests.push(req.url);
    res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});
    const title=req.url.startsWith('/order/')?'Checkout':'Root';
    res.end('<!doctype html><title>'+title+'</title><style>body{font:15px system-ui;padding:16px}input{position:absolute;top:90px;left:24px;width:200px;height:32px}</style><h1>'+title+'</h1><input aria-label="Search">');
  }).listen(0,'127.0.0.1');
  await once(server,'listening');
  try{
    await visit(server,requests);
    assert(requests.filter(v=>v==='/order/5?view=all').length>=2,'preview or reload did not reach test server '+requests);
  }finally{server.closeAllConnections();server.close()}
}
const reopenSide=['key=escape','wait=650','anchor=closed','click=1150,302','wait=740',
  'tap=展开会话','until=session_full:true,rail_width:0,tab:side,tabs:1,tools:true,questions:2,files:false'];
async function web(ctx) {
  await servePreview(async server=>{
    await native(ctx,[...enter,'tap=已用~—','wait=500','expect=context:true','context','key=escape','wait=160',
      'workspace',...menu,'new-tool','tap=新建浏览器标签','wait=350','expect=tab:browser','browser',
       'text=file:///tmp','key=enter','until=web_error:true','browser-invalid','key=cmd-l','text=http://127.0.0.1:'+server.address().port+'/order/5?view=all#top','key=enter',
      'until=web_title:Checkout,web_error:false,web_loading:false','wait=240','preview','expect=web_back:true',
      'tap=后退','until=web_title:Root,web_forward:true','preview-back','tap=前进','until=web_title:Checkout,web_loading:false','preview-forward',
      'tap=刷新|right','wait=1250','until=web_title:Checkout,web_error:false,web_loading:false','preview-reload',
      // GPUI can edit a draft even when AppKit still routes the keyboard to WebKit.
      ...(process.platform==='darwin'?['native=click:800,312','wait=400','native=web-responder',
        'native=click:550,763','native=responder','wait=150','marked=zhong','expect-mark=5',
        'commit=中','expect=draft:1','key=cmd-a','key=backspace','expect=draft:0',
        'native=release-focused-web','native=responder']:[]),
      'expect=tab:browser,page:Checkout','tap=新建工具标签','until=tool_menu:true','wait=220','tap=侧边聊天','wait=500','expect=tab:side,tabs:2,files:false',
      'side','text=请解释这次修改','key=enter','until=questions:1,side_pending:false,side_draft:0,draft:0,error:false','wait=320','side-result',
      'text=请检查 `totals.txt` **第二行**','key=enter','until=questions:2,side_pending:false,side_draft:0','wait=320','side-follow',
      'text=hold','key=enter','until=side_pending:true','text=草稿','wait=410','side-hold',
      'tap=停止|right','until=side_pending:false,side_draft:8','side-stopped',
      'key=cmd-a','text=fail','key=enter','until=side_error:true,side_pending:false,side_draft:4','side-failed',
      'key=cmd-a','text=追问草稿','wait=310','expect=side_draft:4,questions:2',
      'key=cmd-w','wait=430','expect=tab:browser','key=cmd-w','wait=710',...empty,
      'text=/side','wait=380','key=enter','wait=670','expect=tab:side,side_draft:4,questions:2',
      ...reopenSide,'expect=side_pending:false,side_draft:4,side_error:false','side-restored',
      'key=cmd-a','text=hold','key=enter','until=side_pending:true','text=新草稿','wait=280',
      ...reopenSide,'expect=side_pending:true,side_draft:3','side-rejoined',
      'tap=停止|right','until=side_pending:false,side_draft:9']);
  });
}
function checkPreedit(dir,positions){
  // The shell prompt contains the Core-generated checkout name. Match the
  // AppKit candidate rect to the actual marked underline, not a fixed column.
  assert.equal(positions.length,2);
  assert.equal(positions[0][0],positions[1][0]);
  require('node:child_process').execFileSync('python3',['-B','-c',`
from PIL import Image
import json, re, sys
from pathlib import Path
for key,(x,y,w,h) in zip(('term-ime','term-ime-wide'),json.loads(sys.argv[2])):
    im=Image.open(Path(sys.argv[1])/('native-'+key+'.png')).convert('L')
    scale=im.width/1440
    bottom=round(scale*(y+h))
    matches=[]
    for row in range(bottom-round(scale*4),bottom+1):
        pixels=im.crop((0,row,im.width,row+1)).tobytes()
        for run in re.finditer(b'x{50,}',bytes(120 if v<155 else 32 for v in pixels)):
            if abs(run.start()/scale-x)<=1 and abs(run.end()/scale-x-w)<=1:
                matches.append(row)
    assert len(matches)>=round(scale), (key,x,y,w,h,matches)
    print(key, 'AppKit rect matches rendered underline within 1 pt')
`,dir,JSON.stringify(positions)],{stdio:'inherit'});
}
// Follow the same input path and cadence as the Electron terminal. ZLE
// redraws a command that crosses the right margin as it is typed.
const typeLine = value => Array.from(value).flatMap(c => ['text='+c, 'wait=18']);
async function terminal(ctx){
  const samples=await native(ctx,[...enter,...menu,'tap=终端','until=term_ready:true,tab:terminal,panes:1,tool_menu:false','wait=900','term-workspace',
    'marked=zhong','expect-mark=5','wait=200','term-ime','ime-anchor=0,735,187,1380,204,34','marked=中文🦀','wait=210','expect-mark=4','ime-anchor=0,735,187,1380,204,35','term-ime-wide','commit=中文','expect-mark=0','wait=220','term-text',
    'key=ctrl-u',...typeLine('printf "\\033[32m✓中文\\033[0m\\n"'),'key=enter','wait=560','term-color',
    'key=cmd-d','wait=870','expect=panes:2','term-split','key=cmd-shift-d','wait=910','expect=panes:3','term-three',
    'key=cmd-shift-enter','wait=410','expect=panes:1','term-zoom','key=cmd-w','wait=350','expect=panes:2','term-two',
    'key=cmd-w','wait=330','expect=panes:1','term-one','key=cmd-w','wait=390',...empty,'closed-term',
    ...menu,'tap=收起目录|left','until=tabs:0,tools:false,tool_menu:false,explorer_preferred:false']);
  checkPreedit(ctx.out,samples.composition);
}
async function completion(ctx){
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=970','term-fresh',
    'text=gi','until=term_choice:git','term-completion','key=tab','until=term_choice:status','term-options',
    'key=down','wait=170','expect=term_choice:switch,term_index:1','term-next','key=escape','wait=140','expect=term_options:0',
    'key=ctrl-u','text=cat to','until=term_choice:totals.txt','term-file-menu','key=tab','wait=390','term-filename',
    'key=ctrl-u','text=git ch','until=term_choice:checkout','key=down','expect=term_choice:cherry-pick','key=up','expect=term_choice:checkout','key=tab','until=term_branches:true','term-branches',
    'key=cmd-backspace','text=git commit --am','until=term_choice:--amend','key=cmd-backspace','text=npm ins','until=term_choice:install',
    'key=cmd-backspace','text=cargo bu','until=term_choice:build','key=escape','expect=term_options:0','key=cmd-w','wait=380',...empty]);
}
async function references(ctx){
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=900',
    'text=mkdir -p "中文 docs" && printf "first\\nsecond\\nthird\\n" > "中文 docs/notes.md"','key=enter','wait=560',
    'text=cd 中','until=term_choice:中文 docs/','term-directory','click=878,272','wait=350','key=enter','until=term_cwd:中文 docs','wait=400',
    'text=cat no','until=term_choice:notes.md','term-completion-dir','key=cmd-backspace',
    "text=printf '\\033[2J\\033[H\\033]1337;CurrentDir=%s\\007notes.md:3:2\\n' \"$PWD\"; cd ..",'key=enter','wait=900','move=764,204','wait=200',
    'term-reference','expect=term_hover:true','click=764,204','until=tab:file,cursor:3','wait=420','term-reference-open']);
}
async function failedLinks(ctx){
  const print=file=>["move=5,3","text=printf '\\033[2J\\033[H"+file+"\\n'",'key=enter','wait=730','move=764,204','wait=230','expect=term_hover:true','click=764,204'];
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=880',
    ...print('absent.txt'),'wait=790','expect=tab:terminal,tabs:1,term_link_error:false','term-reference-missing',
    ...print('/tmp/cala-unavailable.png'),'until=term_link_error:true','expect=tab:terminal,tabs:1','wait=420','term-reference-error',
    'text=a','wait=650','expect=tab:terminal,tabs:1,term_link_error:false','term-reference-resume','key=cmd-backspace',
    ...print('totals.txt:1'),'until=tab:file,cursor:1,tabs:2','wait=260','term-reference-retry']);
}
async function resize(ctx){
  await native(ctx,[...enter,...open,
    'move=5,3','wait=440','expect=chat_percent:50,files_percent:67,explorer_width:null','layout-default',
    'click=716,374','wait=220','focus=save','key=right','wait=320','expect=chat_percent:52',
    'key=end','wait=320','expect=chat_percent:65','layout-chat-end',
    'key=home','wait=310','expect=chat_percent:30','key=left','wait=210','expect=chat_percent:30',
    'double=534,370','wait=410','expect=chat_percent:50',
    'click=1174,296','wait=230','key=left','wait=340','expect=explorer_width:274',
    'key=home','wait=380','expect=explorer_width:208','layout-tree-home',
    'double=1223,366','wait=380','expect=explorer_width:null',
    'click=1320,589','wait=270','key=up','wait=280','expect=files_percent:62',
    'key=end','wait=340','expect=files_percent:88','layout-changes-end',
    'key=home','wait=290','expect=files_percent:20','layout-changes-home',
    'double=1352,253','wait=360','expect=files_percent:67',
    'drag=717,351,809,355','wait=350','expect=chat_percent:60','focus=back',
    'key=home','wait=300','expect=chat_percent:30',
    'double=534,388','wait=420','expect=chat_percent:50,tab:file,dirty:false','layout-reset'
  ]);
}
const receipt='核对 checkout/137 号的退款记录 · 中文 Rust 完成';
const receiptCommand="printf '\\e[3J\\e[2J\\e[H%s\\n' '"+receipt+"'";
module.exports={receipt,receiptCommand,servePreview};
async function reflow(ctx){
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=720',
    'text='+receiptCommand,'key=enter','wait=940','move=5,3','wait=690','term-long',
    'key=cmd-d','until=term_ready:true,panes:2','wait=800','term-wrapped',
    'drag=734,203,930,222','wait=460','term-selected','expect=term_selected:'+Buffer.byteLength(receipt),
    'right=790,203','until=copy_menu:text','key=escape','until=copy_menu:',
    'click=1005,310','wait=240','key=cmd-w','until=panes:1,term_cols:56','wait=670','move=5,3','wait=500',
    'term-restored-width','expect=term_selected:'+Buffer.byteLength(receipt),'drag=734,203,1146,203','wait=230','expect=term_selected:'+Buffer.byteLength(receipt)]);
  console.log('PASS PTY reflow selection bytes',Buffer.byteLength(receipt));
}
async function scrollback(ctx){
  const probe=path.join(ctx.dir,'wheel.py');
  // Read what a full-screen application actually receives from the Core PTY.
  fs.writeFileSync(probe,String.raw`import os,select,termios,tty
saved=termios.tcgetattr(0)
try:
 tty.setraw(0)
 # Keep the last row deterministic. There is no shell prompt until Enter.
 os.write(1,b'\x1b[3J\x1b[2J\x1b[H'+b''.join(b'%03d\r\n'%n for n in range(1,241))+'尾声'.encode())
 os.read(0,1)
 os.write(1,b'\x1b[?1049h')
 with open(__file__+'.reply','wb') as out:
  for mode in (b'\x1b[?1h',b'\x1b[?1l',b'\x1b[?1000h\x1b[?1006h',b'\x1b[?1003h'):
   os.write(1,mode)
   data=b''
   while not data.endswith(b'\r') and select.select([0],[],[],3)[0]:
    data+=os.read(0,512)
   out.write(data)
finally:
 os.write(1,b'\x1b[?1003l\x1b[?1006l\x1b[?1000l\x1b[?1l\x1b[?1049l')
 termios.tcsetattr(0,termios.TCSANOW,saved)
`);
  const output="printf '\\e[3J\\e[2J\\e[H'; for i in {001..240}; do echo $i; done";
  const allBytes=240*4+Buffer.byteLength('尾声');
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=780',
    'text=stty size > ~/grid-single','key=enter','wait=450','key=cmd-d','until=term_ready:true,panes:2',
    'wait=650','text=stty size > ~/grid-half','key=enter','wait=470','key=cmd-d','until=term_ready:true,panes:3',
    'wait=590','text=stty size > ~/grid-third','key=enter','wait=460','key=cmd-w','wait=360','key=cmd-w','wait=460',
    'expect=term_cols:56,panes:1','text='+output,'key=enter','wait=890','move=5,3','wait=930','term-tail',
    'move=1160,804','wait=320','drag=1160,804,1160,221','wait=300','move=5,3','wait=1200',
    'expect=term_scrolled:true','term-top','move=1160,225','wait=300','drag=1160,225,1160,821','wait=380',
    'move=5,3','wait=1040','expect=term_scroll:0','term-return',
    // xterm's default is 50 pixels per wheel tick. Compare the same distance
    // separately from the 86-pixel input in the image protocol test.
    'scroll=1,835,332,50','wait=970','expect=term_scroll:3','term-wheel-one',
    'scroll=17,835,332,50','wait=970','expect=term_scroll:50','term-wheel-many',
    'scroll=-18,835,332,50','wait=970','expect=term_scroll:0','term-wheel-back',
    'key=shift-pageup','wait=180','expect=term_scroll:35','key=shift-pageup','wait=180','expect=term_scroll:70',
    'key=shift-pagedown','wait=180','expect=term_scroll:35','key=shift-pagedown','wait=180','expect=term_scroll:0',
    'key=cmd-k','wait=300','expect=term_scroll:0','text=python3 "'+probe+'"','key=enter','wait=800',
    'key=cmd-a','expect=term_selected:'+allBytes,'key=shift-pageup','expect=term_scroll:35,term_selected:'+allBytes,
    'drag=734,203,757,203','expect=term_selected:3','key=shift-pagedown','expect=term_scroll:0,term_selected:3',
    // Extend from the previous page: 35 numbered lines with LF, then three digits.
    'click=757,203:shift','expect=term_selected:143','click=757,203','expect=term_selected:0',
    'key=enter','wait=400',
    'scroll=1,835,332,72','scroll=-4,835,332,16','key=enter','wait=380',
    'scroll=-1,835,332,72','key=ctrl-backspace','key=ctrl-7','key=ctrl-delete','key=enter','wait=380',
    // The right half of column one is still column one for mouse reporting.
    'scroll=1,739,200,72','move=5,3','key=enter','wait=380',
    // DECSET 1003 reports unpressed motion, once per cell, unlike 1000.
    'move=735,200','move=739,200','move=744,200','key=enter','wait=520']);
  assert.equal(fs.readFileSync(probe+'.reply','ascii'),
    '\x1bOA\x1bOB\r\x1b[B\x08\x1f\x1b[3;5~\r\x1b[<64;1;1M\r\x1b[<35;1;1M\x1b[<35;2;1M\r');
  console.log('PASS cross-page selections, keyboard pages, full-screen arrows, control keys and SGR mouse reports');
  await gridReceipts(ctx);
}
async function gridReceipts(ctx){
  for(const [name,cols,rows] of [['single',56,36],['half',25,36],['third',24,process.env.CALA_TEST_SCROLLBARS==='Always'?35:36]]){
    const file=path.join(ctx.env.HOME,'grid-'+name);
    await ctx.until(()=>fs.existsSync(file)&&fs.readFileSync(file,'utf8').trim());
    const [height,width]=fs.readFileSync(file,'utf8').trim().split(/\s+/).map(Number);
    if(name!=='third'||process.env.CALA_TEST_SCROLLBARS)assert.equal(height,rows,name);
    assert.equal(width,cols,name);
    console.log('PASS PTY',name,height,width);
  }
}
async function split(ctx){
  const preference=process.env.CALA_TEST_SCROLLBARS;
  const track=preference==='Always'?[
    'expect=term_height:641','drag=961,851,768,851','wait=450','expect=term_left:~1175.3125',
    'drag=824,851,1119,851','wait=480','expect=term_left:~969.3125'
  ]:preference==='WhenScrolling'?['expect=term_height:656']:[];
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=700','expect=term_cols:56,term_rows:36','key=cmd-d','until=term_ready:true,panes:2,term_pane:1,term_width:205,term_cols:25','wait=950',
    'held=cmd-d','expect=panes:2,term_pane:1',
    // Wait for the shell's SIGWINCH redraw, matching termSplit's 360 + 650 ms.
    'drag=945,375,1035,375','until=term_width:198,term_cols:24','wait=1010','term-ratio-drag',
    'double=952,373','until=term_width:205,term_cols:25','wait=1010','term-half','key=left','until=term_width:213,term_cols:26','wait=1010','term-keyboard',
    'click=1010,310','key=cmd-d','until=panes:3,term_pane:2,term_ready:true','wait=1010','expect=term_width:198,term_cols:24,term_left:~969.3125','term-deep',...track,
    'key=cmd-alt-right','wait=350','expect=term_pane:0,term_left:~733.3125','term-deep-first','key=cmd-alt-right','wait=350','expect=term_pane:1,term_left:~954.3125','term-deep-mid',
    'key=cmd-w','wait=400','expect=term_pane:2,panes:2,term_height:656','term-neighbor','key=cmd-w','wait=330','expect=panes:1','key=cmd-w',...empty]);
}
async function close(ctx){
  // The title-bar button always opens the same global desk, even above a
  // session. The keyboard shortcut still toggles the foreground desk.
  await native(ctx,[
    'wait=600','wait=1950','click=65,354','wait=360','click=1150,302','wait=720',
    'expect=session_full:false,tools:false','tap=工具|top','until=global_tools:true,term_ready:true,term_cwd:home,files:false',
    'key=cmd-t','until=tabs:2,term_ready:true,term_cwd:home','wait=380','global-session',
    'tap=收起工具区','until=global_tools:false,session_full:false,tools:false,tabs:0',
    'tap=展开会话','until=session_full:true,rail_width:240,tools:true,files:true','wait=650',
    'click=1286,205','until=tabs:1,tab:file','wait=420',
    'tap=工具|top','until=global_tools:true,tabs:2,tab:terminal,files:false','wait=380','global-full',
    'key=cmd-shift-b','until=global_tools:false,session_full:true,rail_width:240,tab:file,tabs:1,files:true',
    'tap=工具|top','until=global_tools:true,tabs:2','tap=工具|top','until=global_tools:false,tab:file',
    'key=cmd-shift-b','until=global_tools:false,tools:false,tabs:1'
  ]);
  await native(ctx,[
    'wait=740','wait=2150','tap=工具|top','until=term_ready:true,tools:true,tabs:1','global-tools',
    'tap=新建工具标签','wait=330','global-add','tap=浏览器','wait=380','global-two','expect=tabs:2,tab:browser',
    'key=cmd-w','wait=300','held=cmd-w','expect=tabs:1,tools:true,panes:1',
    'key=cmd-d','until=term_ready:true,panes:2','click=664,78','key=cmd-w','wait=250','expect=panes:1,tabs:1',
    'click=666,78','key=ctrl-w','wait=360','expect=tabs:0,tools:false','global-back',
    'key=cmd-w','wait=210','expect=tools:false,tabs:0'
  ]);
}
async function narrow(ctx){
  const record=path.join(ctx.dir,'history-result');
  await native(ctx,[...enter,'key=cmd-t','until=term_ready:true','wait=850',
    ...typeLine('git branch feature/real-branch && touch example-{000..079}.md'),'key=enter','wait=690',
    'text=git ch','until=term_choice:checkout','key=tab','wait=530','term-branch-options','text=fe','until=term_choice:feature/real-branch',
    'key=escape','key=cmd-backspace','key=cmd-d','until=panes:2,term_width:205,term_ready:true','wait=780',
    'text=cat example-','until=term_options:32','key=up','wait=320','wait=220','term-narrow',
    'expect=term_index:31,term_choice:example-031.md','text=079','until=term_choice:example-079.md','key=cmd-backspace',
    'text=echo history-ok > "'+record+'"','key=enter','wait=770','probe=created',
    'text=echo hist','wait=480','term-prediction','key=right','key=enter','wait=750','term-accepted',
    'key=cmd-w','wait=280','expect=panes:1','key=cmd-w',...empty
  ],name=>{if(name==='created')fs.renameSync(record,record+'.first')});
  assert.equal(fs.readFileSync(record,'utf8').trim(),'history-ok');
}
async function reader(ctx) {
  const {first,second,text}=await require('./patch-fixture.cjs').reader(ctx);
  await native(ctx,[...enter,...open,'until=source_top:1','wait=500','move=5,3','reader-crlf',
    'drag=773,248,799,248','wait=180','expect=selection:6','reader-word',
    'key=shift-right','wait=100','expect=selection:7','key=shift-left','wait=100','expect=selection:6',
    'key=shift-right','key=shift-right','key=shift-right','key=shift-right','wait=140','expect=selection:'+Buffer.byteLength(first),
    'key=shift-right','wait=110','expect=selection:'+(Buffer.byteLength(first)+2),'reader-keys',
    'key=shift-left','wait=100','expect=selection:'+Buffer.byteLength(first),
    'drag=773,248,1125,291','wait=250','expect=selection:'+Buffer.byteLength(first+'\r\n'+second),'reader-wrap',
    'key=cmd-a','wait=230','expect=selection:'+Buffer.byteLength(text),'reader-all',
    'key=cmd-down','wait=370','scroll=-2,840,531','wait=210','expect=source_bottom:400','reader-end',
    diff,'until=document_diff:true,file_edit:false','tap=源码','wait=450','expect=file_edit:true,selection:0','reader-edit',
    'wait=600','expect=source_bottom:400,file_edit:true,selection:0','reader-back',
    'click=821,426','key=cmd-up','wait=320','scroll=2,830,457','wait=180','expect=source_top:1','reader-home',
    'key=cmd-f','wait=280','text=金额记录','wait=380','expect=file_hits:398,file_hit:1',
    'key=shift-enter','wait=520','expect=file_hit:398,source_bottom:400','reader-last',
    'key=enter','wait=480','expect=file_hit:1,source_top:1','reader-first',
    diff,'until=document_diff:true','tap=源码','wait=600','expect=file_hit:1,file_edit:true','reader-edit-top',
    'click=937,245','key=shift-enter','wait=320','wait=230','wait=170','expect=file_hit:398','reader-edit-last',
    diff,'until=document_diff:true','tap=源码','wait=490','expect=file_hit:398,source_bottom:400','reader-find-back',
    'click=937,245','key=cmd-a','text=金额记','wait=410','expect=file_hit:1,source_top:1','reader-new-query','key=escape','wait=210','click=824,383','wait=240',
    'tap=源码','wait=260','key=cmd-f','wait=230','key=cmd-a','text=金额记','wait=300','wait=210','reader-edit-query']);
  // Check the actual highlight and viewport, independently of the find counter.
  require('node:child_process').execFileSync('python3',['-B','-c',`
from pathlib import Path
from PIL import Image
import sys
for name,top in [('first',True),('last',False),('edit-top',True),('edit-last',False),
                 ('find-back',False),('new-query',True),('edit-query',True)]:
    im=Image.open(Path(sys.argv[1])/('native-reader-'+name+'.png')).convert('RGB')
    d=im.width/1440
    def active(y,Y):
        box=im.crop(tuple(round(x*d) for x in (770,y,859,Y)))
        # Selection tints the read view. The editor uses the original orange.
        return sum(n for n,(r,g,b) in box.getcolors(1<<24)
                   if r>185 and r-g>30 and g-b>52)>200*d*d
    assert active(268,530)==top and active(530,864)!=top, name
    print(name,'highlight at','start' if top else 'end')
`,ctx.out],{stdio:'inherit'});
}
async function limit(ctx){
  const records=Array.from({length:256},(_,i)=>'退款单据 #'+String(i+1).padStart(4,'0')+(i<200?' 完成':' 复核')).join('\n');
  await require('./patch-fixture.cjs').recordsFile(ctx,records);
  await native(ctx,[...enter,'click=1256,168','wait=210','marked=tuikuan','expect-mark=7','wait=180','commit=退款单据','expect-mark=0',
    'until=tree_count:200,tree_limit:true,tree_busy:false','move=5,3','wait=420','search-limited','scroll=-104,1310,362','wait=390','search-tail','key=escape','wait=210','expect=tree_searching:false,files:true',
    'key=cmd-a','text=完成','until=tree_count:200,tree_limit:false,tree_busy:false','wait=350','search-exact','tap=清空搜索','wait=240','expect=tree_searching:false,files:true',
    'tap=按文件名搜索','text=totals','until=tree_count:1,tree_busy:false','wait=280','search-name','tap=按文件名搜索','wait=380',
    'key=cmd-a','text=退款单据','wait=170','key=cmd-a','text=复核','until=tree_count:56,tree_limit:false,tree_busy:false',
    'key=cmd-a','text=0256','until=tree_count:1,tree_limit:false,tree_busy:false','wait=250','key=enter',
    'until=tab:file,tabs:1','move=5,3','wait=530','wait=2080','wait=620','expect=cursor:256','search-only',
    'click=1248,168','key=cmd-a','text=0128','until=tree_count:1,tree_busy:false','wait=240','key=enter',
    'until=cursor:128,centered_line:true','wait=250','search-middle']);
  console.log('256, 200, 56 and 1 hits verified against Core, including replacement and line 256 then centered line 128.');
}
async function hunks(ctx, selection=false){
  const {file,rows}=await require('./patch-fixture.cjs')(ctx);
  const initial=[...enter,...open,diff,'until=diff_hunks:11,diff_added:11,diff_removed:11','move=5,3','wait=510'];
  if(selection){
    await native(ctx,[...initial,
      'drag=835,266,861,266','wait=250','expect=diff_selection:6','patch-first',
      'right=847,266','wait=290','tap=添加批注','wait=340','expect=note_editor:true','text=核对金额','wait=330','tap=保存批注','wait=390','expect=notes:1,note_editor:false','patch-note',
      'click=847,266','wait=250','expect=note_editor:true','key=escape','wait=320','expect=note_editor:false',
      'drag=835,288,861,311','wait=290','expect=diff_selection:'+Buffer.byteLength(rows[1]+'\n订单'),'patch-lines',
      'drag=835,494,910,866,2400,963,842','wait=260','expect=diff_scrolled:true,diff_bottom:true','patch-edge','key=home','wait=310',
      'key=cmd-a','wait=240','expect=diff_all:true','patch-all','key=end','wait=420','expect=diff_bottom:true','patch-end','key=home','wait=370','expect=diff_y:0',
      'key=cmd-f','wait=340','text=已复核','until=file_hits:11','key=shift-enter','wait=350','expect=file_hit:11','patch-last',
      'key=escape','wait=250','expect=find_file:false,notes:1']);
    return;
  }
  await native(ctx,[...initial,'hunks',
    'tap=下一处更改','wait=370','expect=diff_current:2','move=5,3','hunks-next',
    'tap=上一处更改','wait=230','expect=diff_current:1',
    'tap=上一处更改','wait=290','expect=diff_current:11','move=5,3','hunks-last',
    'tap=下一处更改','wait=230','expect=diff_current:1',
    'tap=在文件中查找','wait=280','text=已复核','wait=470','expect=file_hits:11','key=enter','wait=250','hunks-find',
    'key=escape','wait=200','expect=find_file:false','tap=源码','wait=210',
    'key=cmd-right','text= 重算',diff,'wait=780','expect=diff_added:12,diff_removed:12,dirty:false','hunks-edit',
    'click=1241,642','wait=430','expect=tabs:2','hunks-scoped',
    'click=870,226','wait=230','expect=diff_folded:true','hunks-folded',
    'click=870,226','wait=250','expect=diff_folded:false','until=diff_scope:all,diff_added:220,diff_removed:0',
    'tap=未提交文件~1','until=diff_scope:uncommitted,diff_added:12,diff_removed:12,tabs:2','move=5,3','wait=380','hunks-uncommitted',
    'tap=全部改动~1','tap=未提交文件~1','tap=全部改动~1','until=diff_scope:all,diff_added:220,diff_removed:0,tabs:2','wait=410',
    'click=1241,642','wait=290','expect=tabs:2,diff_scope:all,diff_added:220']);
  assert.match(fs.readFileSync(file,'utf8').split('\n')[0],/重算$/);
}
async function syntax(ctx){
  const {seed,original,updated}=require('./syntax-fixture.cjs');
  await seed(ctx);
  const stored=async stage=>{
    if(stage==='updated'||stage==='original'){
      const expected=stage==='updated'?updated:original;
      await ctx.until(()=>fs.readFileSync(ctx.sourceFile,'utf8')===expected);
      console.log('Verified saved code',stage,Buffer.byteLength(expected));
    }
  };
  await native(ctx,[...enter,'tap=accounting.rs','until=tab:file,loaded:true,file_edit:true,source_colored:true','move=5,3','wait=350',
    'syntax-read',diff,'until=document_diff:true','tap=源码','wait=560','move=5,3','expect=file_edit:true,source_colored:true',
    'syntax-edit','key=cmd-a','text='+updated,'wait=1150','until=dirty:false,source_colored:true','probe=updated',
    'syntax-change','key=cmd-z','wait=1120','until=dirty:false,source_colored:true','probe=original',
    diff,'until=document_diff:true','tap=源码','wait=530','move=5,3','expect=file_edit:true,source_colored:true','syntax-return'],stored);
}
async function fileDrop(ctx){
  const {root,task}=await workspace(ctx);
  const dir=path.join(root,'对账 单');
  fs.mkdirSync(dir);
  const file=path.join(dir,'退款 记录.md');
  fs.writeFileSync(file,'核对金额');
  // Drop into the middle of a draft, then type at the insertion point.
  const first='核对 @"对账 单/退款 记录.md" 金额';
  const prompt='核对 @"对账 单/退款 记录.md" @"对账 单/" 本月金额';
  await native(ctx,[...fullscreen,'tap=对账~单','button=退款~记录.md','click=772,766',
    'text=核对金额','key=left','key=left','drag_button=退款~记录.md:772,766',
    'until=draft:'+first.length+',tabs:0','file-drop',
    'drag_button=对账~单:772,766','text=本月','until=draft:'+prompt.length+',tabs:0','folder-drop',
    'key=enter','until=draft:0,status:completed','wait=480']);
  const {events}=await ctx.api('events?task_id='+task.id+'&tail=true');
  assert.equal(events.filter(e=>e.kind==='started').at(-1).payload.prompt,prompt);
  assert.equal(fs.readFileSync(file,'utf8'),'核对金额');
}
async function filePreferences(ctx){
  const {root}=await workspace(ctx);
  fs.writeFileSync(path.join(root,'.gitignore'),'cache.log\n');
  fs.writeFileSync(path.join(root,'.private'),'hidden');
  fs.writeFileSync(path.join(root,'cache.log'),'ignored');
  const hidden=[...options,'tap=显示隐藏文件'];
  const ignored=[...options,'tap=显示~Git~忽略的文件'];
  const all=['until=tree_count:4,tree_busy:false','button=.private','button=.gitignore','button=cache.log','button=totals.txt|top'];
  const only=['until=tree_count:1,tree_busy:false','button=totals.txt|top'];
  const saved=(value)=>{
    const prefs=JSON.parse(fs.readFileSync(path.join(ctx.env.CALA_DATA_DIR,'desktop.json'),'utf8'));
    assert.equal(prefs.hide_hidden,value);
    assert.equal(prefs.hide_ignored,value);
  };
  await native(ctx,[...fullscreen,...all,...hidden,'until=tree_count:2,tree_busy:false','button=cache.log',
    ...ignored,...only,'files-filtered']);
  saved(true);
  // Pass null so native() does not overwrite the preferences on relaunch.
  await native(ctx,[...fullscreen,...only,'files-filtered-restored',...hidden,
    'until=tree_count:3,tree_busy:false','button=.private','button=.gitignore',
    ...ignored,...all,'files-visible'],null,null);
  saved(false);
  await native(ctx,[...fullscreen,...all,'files-visible-restored'],null,null);
}
async function fileActions(ctx){
  const {root}=await workspace(ctx);
  const folder=path.join(root,'凭证');
  const original=path.join(folder,'收款.txt');
  const renamed=path.join(folder,'退款.txt');
  const copy=path.join(folder,'退款 copy.txt');
  const receipts=[];
  await native(ctx,[...fullscreen,'button=totals.txt|top',...options,'tap=新建文件夹','wait=240','button=新建文件夹',
    'text=凭证','key=enter','button=凭证',...context('凭证'),'tap=新建文件','wait=240','button=新建文件',
    'text=收款.txt','key=enter','until=tab:file,loaded:true,file_edit:true,tabs:1','text=原件',
    'until=dirty:false,file_bytes:6','probe=created',...context('收款.txt'),'tap=重命名','wait=240','button=重命名',
    'text=退款','key=enter','button=退款.txt','button=关闭~退款.txt','probe=renamed',
    'tap=源码','key=cmd-a','text=更正','until=dirty:true','until=dirty:false','probe=edited',
    ...context('退款.txt'),'tap=创建副本','button=退款~copy.txt','probe=copied',
    ...context('退款 copy.txt'),'tap=移到废纸篓','until=tree_count:3,tree_busy:false','probe=trashed',
    ...context('凭证'),'tap=撤销|bottom','button=退款~copy.txt','probe=restored','files-restored',
    'tap=折叠全部文件夹','until=tree_count:2','expect=tabs:1','wait=200',
    ...options,'tap=定位当前文件','until=tree_count:4,tree_busy:false','button=退款.txt','files-located'],
    stage=>{
      receipts.push(stage);
      if(stage==='created')return assert.equal(fs.readFileSync(original,'utf8'),'原件');
      assert(!fs.existsSync(original));
      assert.equal(fs.readFileSync(renamed,'utf8'),stage==='renamed'?'原件':'更正');
      if(stage==='trashed')assert(!fs.existsSync(copy));
      if(stage==='copied'||stage==='restored')assert.equal(fs.readFileSync(copy,'utf8'),'更正');
    });
  assert.deepEqual(receipts,['created','renamed','edited','copied','trashed','restored']);
}
async function fileTransfer(ctx){
  const {root}=await workspace(ctx);
  const name='核对 说明.md';
  const original=path.join(root,name);
  const copy=path.join(root,'复核',name);
  const moved=path.join(root,'完成',name);
  for(const dir of ['复核','完成'])fs.mkdirSync(path.join(root,dir));
  fs.writeFileSync(original,'# 核对发票');
  const receipts=[];
  await native(ctx,[...fullscreen,...context(name),'tap=复制','until=tree_clip:copy',...context('复核'),'tap=粘贴',
    'until=tree_count:5,tree_busy:false,tree_error:false','probe=paste',
    // The nested copy precedes the root file in the expanded tree.
    ...context(name+'|top'),'tap=剪切','until=tree_clip:cut','tap=折叠全部文件夹','until=tree_count:4',
    ...context('完成'),'tap=粘贴','until=tree_count:5,tree_busy:false,tree_error:false','probe=move','files-moved',
    'tap=折叠全部文件夹','until=tree_count:4',...context('完成'),'tap=撤销',
    'until=tree_count:5,tree_busy:false,tree_error:false','probe=undo','files-move-undone'],
    stage=>{
      receipts.push(stage);
      assert.equal(fs.readFileSync(original,'utf8'),'# 核对发票');
      assert.equal(fs.readFileSync(stage==='move'?moved:copy,'utf8'),'# 核对发票');
      assert(!fs.existsSync(stage==='move'?copy:moved));
    });
  assert.deepEqual(receipts,['paste','move','undo']);
}
async function folderSearch(ctx){
  const {root}=await workspace(ctx);
  fs.mkdirSync(path.join(root,'账单'));
  fs.writeFileSync(path.join(root,'账单','本月.txt'),'收入\n核查余额\n');
  fs.writeFileSync(path.join(root,'上月.txt'),'核查余额\n');
  await native(ctx,[...fullscreen,...context('账单'),'tap=在文件夹中查找','wait=250',
    'text=核查余额','until=tree_searching:true,tree_busy:false,tree_count:1',
    'tap=账单/本月.txt:2','until=tab:file,cursor:2,file_edit:true','files-in-folder',
    'tap=折叠全部文件夹','until=tree_searching:false,tree_count:3',
    'text=核查余额','until=tree_searching:true,tree_busy:false,tree_count:2',
    'button=上月.txt:1','button=账单/本月.txt:2','files-all-folders']);
}
const scenarios={fileDrop,filePreferences,fileActions,fileTransfer,folderSearch,resize,syntax,hunks,diffSelection:c=>hunks(c,true),limit,reader,files,web,terminal,completion,references,failedLinks,split,scrollback,reflow,close,narrow};
if(require.main===module)(async()=>{
  for(const [name,test] of Object.entries(scenarios)){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
