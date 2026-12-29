// Real task + two multipart uploads. Capture the same checked-in files as Electron.
const path = require('node:path');
const fs = require('node:fs');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const open = 'wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350'.split(' ');

if(process.argv[2]==='only'){
  withCore(async c=>{
    const file=path.join(c.dir,'不带正文的附件.txt');
    fs.writeFileSync(file,'核对退款');
    await native(c,[...open,'drop=1172,784,'+file,'until=staged:1,draft:0',
      'key=enter','until=turns:2,staged:0,draft:0,attachments:1,error:false','wait=500','attachment-only']);
  }).catch(e=>{console.error(e);process.exitCode=1});
}else withCore(async c=>{
  const draft = path.join(c.dir,'note.txt');
  fs.writeFileSync(draft,'try again');
  await native(c,[...open,'drop=1172,784,'+draft,'wait=320','expect=staged:1,missing_files:0','probe=move',
    'wait=350','text=重新发送','key=enter','until=send_failed:true','wait=540',
    'expect=staged:1,missing_files:0,draft:4,turns:1','upload-error'], (step)=>{
      if(step==='move')fs.renameSync(draft,draft+'.gone');
  });
  await native(c,[...open,'expect=draft:4,staged:1,missing_files:1,turns:1'],null,null);
  fs.renameSync(draft+'.gone',draft);
  await native(c,[...open,'expect=draft:4,staged:1,missing_files:0','key=enter','wait=910','wait=700','expect=send_failed:false,turns:2,attachments:1,staged:0,draft:0'],null,null);
}).then(()=>withCore(async c=>{
  const board = await c.api('workspace/spaces/personal/snapshot?cards=true');
  const {id} = board.tasks.find(t=>t.title === '核对退款金额');
  await native(c,[...open,'expect=staged:2',...'photos-ready text=看看附件 key=enter wait=940 wait=530 wait=420 photos-sent expect=turns:2,draft:0,error:false click=1285,420 wait=390 photo-zoom expect=lightbox:true,zoom:100 click=777,38 wait=320 photo-large expect=zoom:125 click=738,37 wait=180 expect=zoom:100 click=827,37 wait=350 expect=lightbox:false click=1330,594 wait=530 wait=450 doc-attached'.split(' '),
    'expect=turns:2,attachments:2,staged:0,draft:0,error:false,tools:false'
  ],null,{draft_files:{[id]:[path.join(c.root,'assets/desktop/cala.png'),path.join(c.root,'README.md')]}});
})).catch(e=>{console.error(e);process.exitCode=1});
