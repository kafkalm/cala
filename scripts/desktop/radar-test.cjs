// Real database, loopback Core and isolated Codex protocol fixture.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const assert=require('node:assert/strict');
const entry="wait=670 wait=1920 click=210,839 wait=410 click=347,529 wait=840 expect=settings:6 click=655,372 wait=1100 click=588,221 wait=690 expect=project_tab:1,radar_running:true";
async function seed(ctx){
  const p=(await ctx.api('workspace/spaces/personal/snapshot?cards=true')).projects.find(x=>x.name==='Checkout').id,base="projects/"+p;
  await ctx.api(base,{default_model:"radar-codex"},"PATCH");for(const [i,text] of ["保存草稿后闪退","切换项目后再点保存草稿，应用就闪退了。"].entries()){const {id}=await ctx.api(base+"/radar/sources",{kind:"push",target:['应用内反馈','用户群'][i]});
  await ctx.api(base+"/radar/sources/"+id+"/messages",{external_id:"message"+i,text});
  await ctx.until(async()=>(await ctx.api(base+"/radar")).findings.some(f=>f.evidence_count===i+1))};
  // The radar classifier isn't an interactive worker. Use an installed model
  // for the actual Topic created by the issue's Start action.
  await ctx.api(base,{default_model:"fixture-worker"},"PATCH");
  return base+'/radar';
}
async function screens(ctx){
  await seed(ctx);
  await native(ctx,"wait=670 wait=1920 click=210,839 wait=410 click=347,529 wait=840 expect=settings:6 click=655,372 wait=1100 click=588,221 wait=690 expect=project_tab:1,radar_running:true click=543,340 wait=950 expect=radar:true,issue_count:1 radar-list click=435,342 wait=810 expect=issue:true,evidence:2 radar-detail click=373,168 wait=600 expect=sources_view:true radar-sources click=445,309 wait=640 radar-config expect=sources_open:true".split(" "));
}
async function sources(ctx){
  const p=(await ctx.api("workspace/spaces/personal/snapshot?cards=true")).projects.find(v=>v.name==="Checkout").id;
  const path="projects/"+p+"/radar";
  const steps="wait=670 wait=1920 click=210,839 wait=410 click=347,529 wait=840 expect=settings:6 click=655,372 wait=1100 click=588,221 wait=690 expect=project_tab:1,radar_running:true project-radar click=1329,284 wait=570 radar-add click=786,289 wait=710 radar-feishu click=803,373 wait=810 radar-imap click=799,381 wait=520 radar-push click=581,575 text=客户反馈 wait=420 radar-typed click=713,662 wait=970 radar-one click=537,338 wait=870 radar-board"+" expect=radar:true,sources:1 probe=source click=1372,165 wait=650 expect=radar_auto:true click=1372,165 wait=680 expect=radar_auto:false click=1256,114 wait=770 expect=radar_running:false probe=paused click=1256,114 wait=720 expect=radar_running:true click=373,162 wait=710 expect=sources_view:true radar-sources-one click=1334,317 wait=680 probe=disabled click=425,315 wait=680 radar-source-off";
  await native(ctx,steps.split(' '),async stage=>{
    const state=await ctx.api(path);
    if(stage==='source')assert.equal(state.sources[0].target,'客户反馈');
    if(stage==='paused'){assert.equal(state.running,false);assert.equal(state.auto_start,false)}
    if(stage==='disabled')assert.equal(state.sources[0].enabled,false);
  });
}
async function launched(ctx,base){
  const snapshot=()=>ctx.api('workspace/spaces/personal/snapshot?cards=true');
  if(!base){
    const project=(await snapshot()).projects.find(p=>p.name==='Checkout');
    base='projects/'+project.id+'/radar';
  }
  await ctx.until(async()=>{
    const finding=(await ctx.api(base+'/findings')).findings[0];
    if(!finding?.topic_id)return false;
    const state=await snapshot();
    const tasks=state.tasks.filter(t=>t.topic_id===finding.topic_id);
    if(!tasks.length||tasks[0].status!=='completed')return false;
    assert.equal(tasks.length,1);
    assert.equal(state.topics.filter(t=>t.id===finding.topic_id).length,1);
    return true;
  });
  console.log('PASS radar linked one completed task');
}
async function decision(ctx){
  const base=await seed(ctx);
  const finding=async()=> (await ctx.api(base+'/findings')).findings[0];
  const initial=await finding();
  assert.equal(initial.source_count,2);
  assert.equal(initial.evidence_count,2);
  const flow=entry+' click=543,340 wait=890 expect=issue_count:1 click=432,350 wait=750 expect=evidence:2 click=1358,401 wait=440 text=切换 wait=760 radar-evidence-search expect=evidence:1 click=1358,401 wait=790 expect=evidence:2 click=1209,787 wait=870 radar-archived expect=issue_count:0,undo_issue:true,error:false probe=archived tap=撤销归档 wait=790 radar-restored expect=issue_count:1,undo_issue:false probe=restored click=418,358 wait=740 click=1328,788 until=done_cards:2,error:false move=5,3 wait=1100 radar-launched expect=error:false';
  await native(ctx,flow.split(' '),async stage=>{
    const record=await finding();
    assert.equal(record.status,stage==='archived'?'archived':'pending');
    assert.equal(record.id,initial.id);
  });
  await launched(ctx,base);
  console.log('Two Core source reports, search, archive, undo and one linked Topic verified.');
}
async function seedPages(ctx){
  const project=(await ctx.api("workspace/spaces/personal/snapshot?cards=true")).projects.find(p=>p.name==="Checkout");
  const base="projects/"+project.id+"/radar";
  await ctx.api("projects/"+project.id,{default_model:"radar-codex"},"PATCH");
  const source=await ctx.api(base+"/sources",{kind:"push",target:"测试通道"});
  for(let i=0;i<88;i++){
    const text=i<43?'问题'+i+'闪退':'Login failed on path '+i;
    await ctx.api(base+"/sources/"+source.id+"/messages",{external_id:'item'+i,text});
  }
  await ctx.until(async()=>{
    const data=await ctx.api(base+'/findings?limit=95');
    if(data.findings.length===44&&data.findings[0].evidence_count===45)return true;
    await new Promise(resolve=>setTimeout(resolve,1100));
    return false;
  });
}
async function paging(ctx){
  await seedPages(ctx);
  const steps=entry+' click=542,340 wait=800 expect=issue_count:40 move=5,3 wait=380 radar-many click=417,351 wait=720 expect=evidence:40 scroll=-58,1181,638 move=5,3 wait=1050 radar-more-reports expect=evidence:45 scroll=-48,613,608 move=5,3 wait=1010 radar-more-issues expect=issue_count:44 click=1012,222 text=问题4 wait=540 expect=issue_count:4 text=1 wait=800 radar-one-result expect=issue_count:1,issue:false';
  await native(ctx,steps.split(' '));
  console.log('Cursor paging verified across 44 findings and 45 reports, including subsequent search.');
}
module.exports={seed,seedPages,launched};
const cases={screens,sources,decision,paging};
if(require.main===module)(async()=>{for(const key of process.argv.length>2?process.argv.slice(2):Object.keys(cases))await withCore(cases[key])})().catch(e=>{console.error(e);process.exitCode=1});

