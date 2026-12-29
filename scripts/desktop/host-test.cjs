// A pair of ephemeral Cores on loopback, never connected to the user's mesh.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
process.env.CALA_PAIR_URL='http://127.0.0.1:0';
process.env.EMPTY='1';
async function pair(a,b,mesh=false){
  for(const c of [a,b])await c.api('pairing/endpoints',{local_url:c.env.CALA_URL},'PUT');
  const {link}=await b.api('pairing/code'+(mesh?'?mesh=true':''),{});
  assert.ok(link&&link.startsWith('cala://pair#'));
  const preview=await a.api('peers/code/preview',{code:link});
  await a.api('peers/code',{code:link,expected_host:preview.host_id,mesh});
  await a.until(async () => {
    const {peers}=await a.api('peers');
    return peers.some(p => p.host_id === preview.host_id && p.state === 'online');
  });
  return preview.host_id;
}
const open='wait=700 wait=1670 click=209,835 wait=380 click=339,402 wait=870 wait=1160 expect=settings:4,remote:false';
const local=async c=>(await c.api('agents/installations')).agents.find(a=>a.id==='codex').launch;
async function remoteLaunch({page,one,open,shot}, compare=false) {
  await open();
  await page.mouse.click(209,835);
  await page.locator('.settings-navigation button').nth(5).click();
  const picker=one('.agent-models-page .settings-page-heading .agent-picker-trigger');
  const choices=page.locator('.choice-menu [role=menuitemradio]');
  const advanced=one('.am-more[aria-label^=Codex]');
  const args=one('.am-agent input[name=arguments]');
  await advanced.waitFor();
  await picker.click();
  await choices.nth(1).waitFor();
  if(compare)await shot('host-picker');
  await choices.nth(1).click();
  await page.waitForTimeout(1220);
  if(compare)await shot('host-remote');
  await advanced.click();
  return {picker,choices,advanced,args};
}
async function hostScreens(a,b,initial) {
  const {electron}=require('./electron.cjs');
  await electron(a, async screen=>{
    const {page,one,shot}=screen;
    const {picker,choices,advanced,args}=await remoteLaunch(screen,true);
    await args.fill('--only-peer');
    await shot('host-edit');
    await picker.click();
    await choices.first().click();
    await one('.am-confirm').waitFor();
    await shot('host-change');
    await page.keyboard.press('Escape');
    assert.equal(await args.inputValue(),'--only-peer');
    await one('.am-agent .settings-primary').click();
    await b.until(async()=>(await local(b)).arguments==='--only-peer');
    await args.waitFor({state:'hidden'});
    assert.deepEqual(await local(a),initial);
    await shot('host-saved');
    await picker.click();
    await choices.first().click();
    await page.waitForTimeout(1070);
    await advanced.click();
    assert.equal(await args.inputValue(),initial.arguments||'');
    await shot('host-local');
  });
}

async function switchTopic(a,id){
  const names=['回切测试甲','回切测试乙'];
  for(const name of names)await a.api('projects',{name,space_id:'personal'});
  const projects=await a.until(async()=>{
    const {projects}=await a.api('workspace/spaces/personal/snapshot?cards=true');
    return projects.some(p=>p.hostId===id)&&projects;
  });
  const peer=projects.find(p=>p.hostId===id);
  const project=projects.filter(p=>!p.hostId).slice(1).find(p=>names.includes(p.name));
  assert.ok(project&&peer.deviceName);
  const steps=[
    'wait=700 wait=1720 expect=scoped:true click=1364,87 wait=640 expect=form:true text=切回项目',
    'tap=本机 wait=270 key=up key=enter wait=570 expect=config:false,prompt:4',
    'tap='+peer.deviceName.replaceAll(' ','~')+' wait=270 key=down key=enter wait=560',
    'button=本机 expect=config:false,prompt:4 native=close'
  ];
  await native(a,steps.join(' ').split(' '),null,{project:project.id});
  const saved=JSON.parse(fs.readFileSync(path.join(a.env.CALA_DATA_DIR,'desktop.json')));
  const [draft]=Object.values(saved.creations);
  assert.equal(draft.text,'切回项目');
  assert.equal(draft.project,project.id,'Returning to the original device changed the topic project');
  console.log('Topic draft kept its original non-first project after a device round trip.');
}
async function switchAgent(a,b){
  const id=await pair(a,b);
  if(process.argv.includes('topic'))return switchTopic(a,id);
  const initial=await local(a);
  const sequence=[open,'click=1317,116 wait=420 expect=hosts:true host-picker click=1232,199 wait=1340 host-remote expect=remote:true,online:true',
    'click=1333,233 wait=440 click=736,300 text=--only-peer wait=370 host-edit',
    'click=1291,115 wait=460 click=1243,164 wait=500 host-change expect=switch:true key=escape wait=380 expect=switch:false,remote:true,advanced:1',
    'click=1320,410 wait=1690 host-saved expect=advanced:0,error:false probe=peer',
    'click=1291,115 wait=410 click=1231,166 wait=1560 expect=remote:false,error:false click=1335,235 wait=450 host-local'
  ];
  if(process.argv.includes('electron')){
    await hostScreens(a,b,initial);
  }else{
    let checked=false;
    await native(a,sequence.join(' ').split(' '),async step=>{
      if(step==='peer'){
        assert.equal((await local(b)).arguments,'--only-peer');
        assert.deepEqual(await local(a),initial);
        checked=true;
      }
    });
    assert.equal(checked,true);
  }
  assert.equal((await a.api('hosts/'+id+'/agents/installations')).agents.find(a=>a.id==='codex').launch.arguments,'--only-peer');
  console.log('Remote launch edited and re-read over paired route. Local launch unchanged.');
  if(!process.argv.includes('electron'))await switchTopic(a,id);
}
module.exports={pair,remoteLaunch};
if(require.main===module)withCore(a=>withCore(b=>switchAgent(a,b))).catch(e=>{console.error(e);process.exitCode=1});
