// Only local temporary Cores. Never print an invitation or put one on the command line.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const open='wait=680 wait=1810 click=207,836 wait=380 click=329,359 wait=880 wait=900 expect=settings:3';
const configure=async c=>c.api('pairing/endpoints',{local_url:c.env.CALA_URL},'PUT');
async function connect(a,b,mesh){
  for(const ctx of [a,b])await configure(ctx);
  const invite=await b.api('pairing/code'+(mesh?'?mesh=true':''),{});
  assert.ok(invite.link);
  const file=path.join(a.dir,'invite');
  fs.writeFileSync(file,invite.link,{mode:0o600});
  const before=await a.api('git/worktrees');
  const steps=[open,'expect=devices:0 click=1317,116 wait=440 expect=pair:true'];
  if(mesh)steps.push('textfile='+file);
  else steps.push('click=617,501 wait=400 textfile='+file+' wait=400 key=enter');
  steps.push('wait=1050 expect=offer:true,access_error:false probe=preview pair-offer-'+(mesh?'mesh':'direct'),
    'key=enter wait=1510 wait=1150 pair-ready-'+(mesh?'mesh':'direct'),
    'expect=pair:false,devices:1,remote:true,outgoing:1,receiving:'+(mesh?1:0)+',mesh:'+(mesh?1:0)+' probe=paired');
  if(mesh)steps.push(
    'tap=关于~Cala~Mesh wait=450 move=5,3 expect=mesh_help:true device-mesh-info key=escape wait=330 expect=mesh_help:false',
    'tap=Cala~Mesh wait=1250 expect=mesh:0 probe=restricted',
    'tap=撤销对方访问 wait=460 expect=revoke:true focus=save key=escape wait=390 expect=revoke:false,receiving:1 focus=back',
    'key=enter wait=490 expect=revoke:true move=5,3 revoke-incoming key=tab wait=190 key=enter wait=1690 expect=receiving:0,outgoing:1 probe=retained click=1154,286 wait=1360');
  steps.push('tap=解除对这台设备的配对 wait=440 expect=revoke:true focus=save key=escape wait=320 expect=revoke:false,outgoing:1 focus=back key=enter wait=430 expect=revoke:true move=5,3 revoke-outgoing-'+(mesh?'mesh':'direct')+' key=tab wait=190 key=enter wait=1350 expect=devices:0,outgoing:0,remote:false');
  await native(a,steps.join(' ').split(' '),async stage=>{
    let count=(await a.api('peers')).peers.length;
    if(stage==='preview')assert.equal(count,0);
    if(stage==='paired')assert.equal(count,1);
    if(stage==='restricted')assert.equal((await a.api('devices')).devices[0].mesh,false);
    if(stage==='retained'){
      assert.equal((await a.api('devices')).devices.length,0);
      assert.equal(count,1);
    }
  });
  assert.deepEqual(await a.api('git/worktrees'),before);
  assert.equal((await a.api('peers')).peers.length,0);
  console.log('Pairing confirmed only after preview. Mesh enabled',mesh);
}
async function invitation(a){
  await configure(a);
  const probes=[];
  await native(a,[open,
    'tap=配对码 wait=1060 expect=invite:true,invite_active:true,invite_mesh:true,invite_wave:false probe=mesh',
    'tap=单向操控 wait=830 expect=invite_active:true,invite_mesh:false,invite_wave:false probe=one',
    'tap=取消配对 wait=700 expect=invite:false,invite_wave:false probe=cancel'
  ].join(' ').split(' '),async step=>{
    const state=await a.api('pairing/code');
    if(step==='cancel')assert.notEqual(state.state,'active');
    else{assert.equal(state.state,'active');assert.equal(state.mesh,step==='mesh')}
    probes.push(step)
  });
  assert.deepEqual(probes,['mesh','one','cancel']);
  console.log('Invite, switch direction and invalidate verified.');
}
function configureAliases(a){
  const base=path.join(a.env.HOME,'.ssh');
  fs.mkdirSync(base);
  fs.writeFileSync(path.join(base,'config'),'Host pc-zero pc-one\nInclude nodes-*\n');
  fs.writeFileSync(path.join(base,'nodes-1'),'Host * !ignore pc-two\nInclude config\n');
}
async function editors(a){
  configureAliases(a);
  await native(a,[open,
    'click=1329,115 wait=410 device-pair text=246-680 wait=320 expect=digit_count:6',
    'click=677,423 wait=260 expect=digit_start:3,digit_end:4 move=5,3 pair-correction',
    'text=7 wait=260 expect=digit_count:6,digit_start:4,digit_end:4 key=left wait=220 expect=digit_start:3,digit_end:3',
    'key=cmd-a wait=210 expect=digit_start:0,digit_end:6 key=backspace wait=230 expect=digit_count:0',
    'click=621,558 wait=730 pair-ssh expect=aliases:3,alias_menu:false',
    'text=pc- wait=290 expect=alias_menu:true key=down key=down key=up key=tab wait=220 expect=alias_selected:true,alias_menu:false',
    'key=cmd-a text=pc-t wait=240 expect=alias_menu:true key=escape wait=240 expect=pair:true,alias_menu:false key=escape wait=310',
    'click=1329,115 wait=480 click=618,503 wait=430 pair-link text=invalid wait=290 key=enter wait=500 expect=access_error:true key=escape wait=350',
    'click=1312,504 wait=380 device-lines click=837,382 wait=430 route-relay expect=relay:true key=escape wait=400 expect=relay:false',
    'click=1313,504 wait=360 text=invalid wait=260 key=enter wait=960 device-invalid expect=access_error:true key=escape wait=350'
  ].join(' ').split(' '));
  assert.deepEqual(await a.api('pairing/routes'),{https:null,relay:null});
  console.log('SSH aliases, malformed invitation, route tabs and invalid address verified.')
}
async function disk(a){
  const request=async()=>a.api('git/worktrees');
  const usage=await a.api('git/worktrees/usage');
  const topic=usage.topics.find(t=>t.title.includes('退款'));
  assert.ok(topic);
  const title=topic.title.replaceAll(' ','~');
  const originalRoot=(await request()).root;
  const file=path.join(a.dir,'new-root');
  fs.mkdirSync(file);
  // Scroll the settings pane outside the nested usage list. Only text inputs
  // need coordinates, measured from the bottom of the 1440 × 868 window.
  const bottom='scroll=-20,580,328 wait=540';
  const steps=[open,`until=trees:${usage.count} ${bottom} device-bottom expect=fetch:false,disk:false`,
    'tap=创建前~Fetch until=fetch:true expect=fetch:true',
    'expect=expiry_days:7 tap=永久删除已合并的本地分支 until=preference:true wait=350 device-expiry key=home key=enter until=expiry_days:0 expect=expiry_days:0 probe=never',
    'tap=永久删除已合并的本地分支 until=preference:true key=end key=up key=enter until=expiry_days:14 expect=expiry_days:14',
    'tap=磁盘占用 until=disk:true wait=440 device-changed-disks',
    'click=1200,600 wait=330 text=退款 until=disk_rows:1 disk-search expect=disk_rows:1',
    `tap=归档~·~${title} until=archived_disk:1 disk-archived expect=archived_disk:1 probe=archived`,
    `tap=撤销归档~·~${title} until=archived_disk:0 expect=archived_disk:0 probe=undo`,
    `tap=磁盘占用 until=disk:false ${bottom} click=938,330 key=cmd-a text=ignore wait=450 key=escape wait=510 expect=settings:3,tree_saved:false probe=cancel-root`,
    'key=cmd-a text='+file+' wait=480 key=enter until=tree_saved:true expect=tree_saved:true probe=root',
    `tap=高级 until=concurrency:true wait=690 expect=concurrency:true ${bottom} device-changed-advanced`,
    'click=1300,400 key=cmd-a text=0 wait=700 probe=invalid key=cmd-a text=9 wait=880 probe=changed'
  ];
  await native(a,steps.join(' ').split(' '),async stage=>{
    if(stage==='archived'||stage==='undo'){
      const {items}=await a.api('spaces/personal/archive');
      assert.equal(items.some(t=>t.id===topic.id),stage==='archived');
      if(stage==='undo')assert.ok((await a.api('snapshot')).topics.some(t=>t.id===topic.id));
    }
    if(stage==='invalid'||stage==='changed')assert.equal((await a.api('radar/scanners')).scanners.find(s=>s.channel==='feishu').concurrency,stage==='invalid'?2:9);
    if(stage==='never')assert.equal((await request()).merged_branch_expiry_days,0);
    if(stage==='cancel-root')assert.equal((await request()).root,originalRoot);
    if(stage==='root')assert.equal((await request()).root,file);
  });
  assert.equal((await request()).merged_branch_expiry_days,14);
  assert.equal((await request()).fetch_before_create,true);
  console.log('Disk rows, archive and undo, merged branch expiry and root changes verified.');
}
async function offline(a,b){
  const {pair}=require('./host-test.cjs');
  const id=await pair(a,b);
  const before=await a.api('git/worktrees');
  await native(a,[open,'click=1154,286 wait=1280 expect=remote:true probe=disconnect',
    'wait=2000 wait=3000 wait=4500 wait=1800 click=1248,115 wait=1100 device-offline expect=selected_peer:true,remote:false',
    'click=684,294 wait=1310 expect=remote:false,selected_peer:false'].join(' ').split(' '),async step=>{
      if(step==='disconnect')process.kill(b.corePid,'SIGTERM');
  });
  assert.equal((await a.api('peers')).peers.find(p=>p.host_id===id).state,'offline');
  assert.deepEqual(await a.api('git/worktrees'),before);
  console.log('Offline selection clears the management route and hides local tools.');
}
const cases={disk,offline:a=>withCore(b=>offline(a,b)),direct:a=>withCore(b=>connect(a,b,false)),mesh:a=>withCore(b=>connect(a,b,true)),invitation,editors};
module.exports={configureAliases};
if(require.main===module)(async()=>{
 for(const key of process.argv.length>2?process.argv.slice(2):Object.keys(cases)){
   if(key==='disk')delete process.env.EMPTY;else process.env.EMPTY='1';
   await withCore(cases[key]);
 }
})().catch(e=>{console.error(String(e.message).split('cala://')[0].slice(0,1100));process.exitCode=1});
