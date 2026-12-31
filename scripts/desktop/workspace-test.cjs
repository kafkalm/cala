const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {ready,settings,tap}=require('./settings-steps.cjs');
const assert=require('node:assert/strict');

async function space(a){
  const state=async()=>(await a.api('spaces')).find(s=>s.id==='personal');
  const steps='wait=670 wait=1920 click=210,839 wait=410 click=353,491 wait=890 expect=settings:5 space-settings click=542,172 wait=780 space-emoji text=鲸 wait=500 expect=emojis:3 space-whale key=enter wait=260 expect=emoji:true click=541,314 wait=780 expect=emoji:false,error:false space-picked click=540,330 wait=550 expect=inherit:true click=649,327 wait=640 expect=inherit:false click=641,177 key=cmd-a text=鲸鱼工作区 key=enter wait=620 space-edited probe=edited click=540,171 wait=470 click=581,272 wait=340 scroll=-121,661,432,32 wait=460 move=5,3 wait=210 expect=emoji_end:false spot=deep emoji-deep scroll=-18,661,432,800 wait=370 move=5,3 wait=210 spot=end expect=emoji_end:true,emojis:2430 emoji-bottom click=727,454 move=5,3 until=emoji:false,busy:false wait=500 probe=last emoji-last-picked click=540,171 wait=490 text=鲸 wait=400 expect=emojis:3 click=541,314 wait=690 expect=emoji:false,error:false probe=restore';
  await native(a,steps.split(' '),async stage=>{
    assert.ok(['edited','last','restore'].includes(stage));
    const record=await state();
    assert.equal(record.icon,stage==='last'?'👩🏿‍❤️‍👩🏿':'🐳');
    if(stage==='restore')console.log('PASS picked final emoji and restored whale');
    assert.equal(record.name,'鲸鱼工作区');
    assert.deepEqual(record.feishu_connections,[]);
    assert.deepEqual(record.slack_connections,[]);
  });
  await native(a,'wait=670 wait=1920 click=210,839 wait=410 click=353,491 wait=890 expect=settings:5 expect=space_icon:🐳,inherit:false space-reopen'.split(' '),null,null);
  console.log('Space emoji, name and explicit account selection verified after restart.');
}
// The editable destination is Slack. Feishu uses the separate bot bindings.
const entry=[ready,settings.general,tap('项目','347,529'),'until=settings:6 wait=350',
  'click=655,372 until=project_details:true,extension_count:7,channels:1 wait=350'].join(' ');
async function checkout(a){return (await a.api('workspace/spaces/personal/snapshot?cards=true')).projects.find(p=>p.name==='Checkout')}
async function project(a){
  const id=(await checkout(a)).id;
  const steps=entry.replace('click=655','project-settings click=655')+' project-detail click=631,222 wait=650 expect=project_tab:2,commander:false project-agent click=1348,377 wait=790 expect=commander:true move=5,3 wait=930 project-commander click=790,316 wait=1150 project-picker click=620,561 wait=510 project-pick-lead click=437,709 wait=900 expect=form:false,error:false project-confirm-lead probe=lead click=1351,377 wait=850 expect=commander:false,error:false project-off click=702,222 wait=930 expect=project_tab:3 project-messages click=882,381 wait=390 expect=channel_picker:true project-channels key=escape wait=240 expect=channel_picker:false key=escape wait=610 expect=project_details:false';
  await native(a,steps.split(' '),async stage=>{
    assert.equal(stage,'lead');
    const p=await checkout(a);
    assert.equal(p.default_model,'fixture-lead');
    assert.equal(p.default_reasoning_effort,'high');
    assert.ok((await a.api('projects/'+id+'/orchestrator')).agent);
  });
  assert.equal(await a.api('projects/'+id+'/orchestrator'),null);
  await native(a,(entry+' project-saved click=636,223 wait=690 expect=project_tab:2,commander:false,error:false project-saved-agent').split(' '),null,null);
  assert.equal((await checkout(a)).default_model,'fixture-lead');
  console.log('Project model, reasoning effort, commander on and off, channels, reload verified.');
}
async function extensions(a){
  const id=(await checkout(a)).id;
  const state=()=>a.api('projects/'+id+'/card-extensions?include_defaults=true');
  const steps=entry+' expect=inherited:true click=1109,434 wait=820 expect=inherited:false extension-edit scroll=-14,952,501 wait=570 extension-bottom scroll=14,951,501 wait=510 click=1178,659 wait=580 extension-filters click=1132,609 wait=380 expect=found:0 extension-filtered click=1132,531 wait=490 expect=found:7 key=escape wait=360 click=1309,658 wait=590 expect=reorder:true extension-sort move=1282,792 wait=300 click=1286,792 wait=770 extension-shift probe=shift click=1322,656 wait=460 expect=reorder:false click=1335,739 wait=810 expect=enabled:6 extension-disabled click=1341,388 wait=960 expect=extension_global:true,enabled:7 extension-global click=1336,545 wait=780 expect=enabled:6 probe=defaults key=escape wait=800 expect=extension_global:false,enabled:6,inherited:false key=escape wait=520 key=escape wait=620 board-extensions';
  await native(a,steps.split(' '),async stage=>{
    const data=await state();
    assert.equal(data.custom.find(r=>r.id==='git').zone,'footer');
    assert.equal((await checkout(a)).card_extension_zones.git,'footer');
    if(stage==='defaults'){
      assert.equal(data.defaults.find(r=>r.id==='usage').enabled,false);
      assert.equal(data.custom.find(r=>r.id==='usage').enabled,true);
      assert.equal(data.custom.find(r=>r.id==='agent').enabled,false);
    }
  });
  const p=await checkout(a);
  assert.equal(p.card_extensions.includes('agent'),false);
  assert.equal(p.card_extensions.includes('usage'),true);
  await native(a,(entry+' custom-saved expect=inherited:false,enabled:6 click=699,435 wait=920 expect=inherited:true,error:false,enabled:6 extension-reset').split(' '),null,null);
  assert.equal((await state()).custom,null);
  assert.equal((await checkout(a)).card_extensions.includes('agent'),true);
  assert.equal((await checkout(a)).card_extensions.includes('usage'),false);
  console.log('Custom card order, filters, hidden items, scoped defaults and reset verified after client restart.');
}
async function dialogs(a){
  const steps=entry+' click=1120,438 wait=820 click=1234,386 wait=580 expect=install:true '+
    'click=710,393 wait=410 click=692,450 wait=1020 native=picker:zip wait=370 expect=install:true '+
    'click=834,393 wait=440 click=708,448 wait=1020 native=picker:folder wait=370 expect=install:true key=escape wait=490';
  await native(a,steps.split(' '));
  console.log('PASS NSOpenPanel extension chooser and ZIP filter');
}
function extensionBundle(a){
  const fs=require('node:fs'),path=require('node:path');
  const bundle=path.join(a.dir,'budget');
  fs.mkdirSync(bundle);
  const manifest={api_version:1,id:'test.budget',name:'Budget',input:'topic',command:['node','app.js'],preview:[{label:'Tokens',text:'50%'}]};
  fs.writeFileSync(path.join(bundle,'extension.json'),JSON.stringify(manifest));
  fs.writeFileSync(path.join(bundle,'app.js'),'process.exit(0);');
  return {bundle,manifest};
}
async function install(a){
  const {bundle,manifest}=extensionBundle(a);
  const steps=entry+' click=1120,438 wait=820 click=1234,386 wait=580 expect=install:true extension-add text=badrepo key=enter wait=870 expect=extension_error:true extension-invalid move=727,376 wait=165 drop=727,376,'+bundle+' wait=1120 extension-inspect expect=extension_preview:true,install:true probe=inspect click=865,636 wait=1200 extension-installed expect=install:false,extension_count:8,enabled:7';
  await native(a,steps.split(' '), async stage=>{
    assert.equal(stage,'inspect');assert(!(await a.api('card-extensions/defaults')).some(r=>r.id===manifest.id));
  });
  const installed=(await a.api('card-extensions/defaults')).find(r=>r.id===manifest.id);
  assert.equal(installed.name,manifest.name);
  assert.equal(installed.enabled,false);
  console.log('Invalid repository, local bundle preview, explicit install and disabled state verified.');
}
const cases={space,project,extensions,install,dialogs};
module.exports={extensionBundle};
if (require.main===module) (async()=>{
 for (const key of process.argv.length>2?process.argv.slice(2):Object.keys(cases))await withCore(cases[key]);
})().catch(e=>{console.error(e);process.exitCode=1});
