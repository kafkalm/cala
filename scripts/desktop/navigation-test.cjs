// Drive the desktop sidebar and creation dialogs against a private real Core.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const {execFileSync} = require('node:child_process');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const read=c=>JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
const run=(c,steps,preferences)=>native(c,('wait=740 wait=1630 '+steps).trim().split(/\s+/),null,preferences);
const groupName='click=65,209 wait=440 text=工具组 wait=230 ';
const group=groupName+'key=enter wait=310 ';
const project='click=227,256 wait=540 expect=form_kind:Project,cloning:false ';
const fromGit=project+'click=833,292 wait=520 expect=cloning:true ';
const snapshot=async c=>(await c.api('workspace/spaces/personal/snapshot?cards=true')).projects;
async function dialogs(c){
  const initial=path.join(c.dir,'chooser');
  fs.mkdirSync(initial);
  await run(c,project+'click=887,470 wait=1050 native=picker:project wait=260 expect=form_kind:Project '+
    'key=escape wait=730 key=cmd-n wait=530 click=499,449 wait=1080 native=picker:attachments wait=380 '+
    'expect=staged:0,prompt:0 key=escape wait=550 expect=form:false',{last_workdir:initial});
  assert.equal(read(c).last_workdir,initial);
  console.log('PASS NSOpenPanel project folder, cancellation and multi-file attachment');
}
async function withSlowRepository(c,visit){
  // Local dumb HTTP Git. Delay the first response past the regular API timeout.
  const dir=path.join(c.dir,'seed'), bare=path.join(c.dir,'slow.git'), parent=path.join(c.dir,'checkouts');
  fs.mkdirSync(dir);
  fs.mkdirSync(parent);
  const git=(...args)=>execFileSync('git',args,{cwd:dir,env:c.env,stdio:'pipe'});
  git('init','-q');
  fs.writeFileSync(path.join(dir,'README.md'),'本地克隆\n');
  git('add','README.md');
  git('-c','user.name=QA','-c','user.email=qa@localhost','commit','-qm','initial');
  git('clone','--bare','.',bare);
  git('--git-dir='+bare,'update-server-info');
  let delay=true;
  const server=http.createServer((req,res)=>{
    const url=new URL(req.url,'http://127.0.0.1');
    const file=path.resolve(c.dir,'.'+url.pathname);
    if(!file.startsWith(bare+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){
      res.writeHead(404);res.end();return;
    }
    const send=()=>res.end(fs.readFileSync(file));
    if(delay){delay=false;setTimeout(send,37000)}
    else send();
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  try{
    const url='http://127.0.0.1:'+server.address().port+'/slow.git';
    await visit(url,parent);
    assert(!delay);
  }finally{server.closeAllConnections();server.close()}
}
async function clone(c){
  await withSlowRepository(c,async (url,parent)=>{
    const steps=fromGit+'text='+url+' wait=260 drop=614,514,'+parent+' wait=380 expect=folder:true,name_len:4 click=863,684 ';
    await run(c,steps+'wait=1100 key=escape wait=420 expect=form_kind:Project,busy:true,error:false cloning wait=34500 expect=form_kind:Project,error:false wait=3380 expect=modal:false,error:false,scoped:true cloned');
    assert.equal(fs.readFileSync(path.join(parent,'slow','README.md'),'utf8'),'本地克隆\n');
    const found=(await snapshot(c)).filter(p=>p.name==='slow');
    assert.equal(found.length,1);
    assert.equal(fs.realpathSync(found[0].workdir),fs.realpathSync(path.join(parent,'slow')));
    await run(c,steps+'wait=1000 expect=form_kind:Project,error:true,folder:true,name_len:4 clone-exists');
    assert.equal((await snapshot(c)).filter(p=>p.name==='slow').length,1);
    console.log('37s clone verified on disk and in Core. Duplicate refused, inputs retained.');
  });
}
async function rail(c){
  await run(c,'move=60,358 wait=160 expect=peek:false wait=580 expect=peek:true peek move=194,303 wait=590 peek-more '+
    'click=230,32 wait=540 move=899,492 wait=331 expect=rail:true rail move=33,258 wait=830 expect=peek:true rail-peek '+
    'click=34,113 wait=460 expect=switcher:true,peek:false rail-spaces key=escape wait=220 click=28,264 wait=560 expect=scoped:true '+
    'click=28,139 wait=420 expect=settings:5 key=escape wait=240 click=25,69 wait=300 expect=rail:false,error:false');
  assert.equal(read(c).compact,false);
  console.log('Compact mode, delayed peek, space switcher, project selection and settings verified.');
}
async function organization(c){
  // Match the pointer confirmation in references.cjs for the paired scene.
  // The space test below confirms with Enter, retaining the keyboard outline.
  await run(c,groupName+'click=872,506 move=5,3 wait=520 expect=groups:1,grouped:0 group-empty right=83,413 wait=350 expect=move:true move-project '+
    'key=right wait=310 expect=submenu:true move-group key=escape wait=200 expect=move:true,submenu:false key=right key=enter move=5,3 wait=480 expect=notice:true,move:false,grouped:1,peek:true group-moved key=escape wait=180 expect=peek:false key=shift-f10 wait=260 expect=move:true key=escape wait=320 expect=move:false '+
    'click=71,219 wait=290 expect=collapsed:1 group-collapsed click=225,713 wait=320 expect=notice:false,grouped:0 group-undo '+
    'drag=72,411,91,221 wait=530 expect=notice:true,collapsed:0,grouped:1 group-dragged');
  const prefs=read(c);
  assert.equal(Object.values(prefs.group_of)[0],prefs.groups.personal[0].id);
  await run(c,'expect=groups:1,grouped:1,notice:false click=73,220 wait=200 '+group.replace('65,209','66,291')+'expect=groups:2',null);
  const groups=read(c).groups.personal;
  assert.equal(groups[0].name,groups[1].name);
  assert.notEqual(groups[0].id,groups[1].id);
  console.log('Group keyboard navigation, drag/drop, collapse, undo, restart and same-name groups verified.');
}
async function space(c){
  await run(c,group+'expect=groups:1,grouped:0 group-keyboard click=81,84 wait=280 expect=switcher:true grouped-spaces click=96,174 wait=440 expect=form_kind:Space grouped-new-space '+
    'click=531,425 wait=390 text=鲸 wait=540 key=enter wait=230 expect=emoji:true click=541,565 wait=310 click=692,425 text=桌面研发 wait=230 key=enter wait=1330 '+
    'expect=spaces:2,groups:0,personal:false,error:false space-created '+group+'expect=groups:1 click=87,84 wait=310 key=home key=enter wait=1240 '+
    'expect=personal:true,groups:1,switcher:false,error:false space-return');
  const spaces=await c.api('spaces');
  const added=spaces.find(s=>s.name==='桌面研发');
  assert.ok(added);
  assert.match(added.icon,/🐋|🐳/);
  assert.notEqual(read(c).groups.personal[0].id,read(c).groups[added.id][0].id);
  console.log('New space with custom icon, keyboard selection and independent folders verified.');
}
async function projects(c){
  const local=path.join(c.dir,'工作区');
  fs.mkdirSync(local);
  await run(c,project+'drop=617,470,'+local+' wait=370 expect=folder:true,name_len:3 text=本地工具 wait=280 expect=name_len:4 new-project-local '+
    'click=831,292 wait=410 text=invalid.git wait=310 expect=folder:false,name_len:7 key=enter wait=740 expect=form_kind:Project,error:true clone-invalid '+
    'click=609,236 wait=380 expect=cloning:false,folder:true,name_len:4,error:false key=enter wait=1350 expect=scoped:true,modal:false,error:false local-created');
  const found=(await snapshot(c)).find(p=>p.name==='本地工具');
  assert.ok(found);
  assert.equal(fs.realpathSync(found.workdir),fs.realpathSync(local));
  console.log('Directory drop, inferred name, independent drafts and recovery from invalid URL verified.');
}
module.exports={withSlowRepository};
if(require.main===module)(async()=>{
  for(const [name,test] of Object.entries({organization,space,projects,clone,rail,dialogs})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
