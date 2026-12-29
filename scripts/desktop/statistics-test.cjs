const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
async function readings(c){
 const {api,until}=c;
 const b=await api("workspace/spaces/personal/snapshot?cards=true");
 const project_id=b.projects.find(v=>v.name==="Checkout").id;
 const t=await api("topics/start",{project_id,agent:"codex",prompt:"context sample",title:"用量统计"});
 await until(async()=> (await api("tasks/"+t.task.id)).status==="completed");
 const now=new Date();now.setHours(0,0,0,0);
 const read=()=>api("workspace/spaces/personal/token-activity?group_by=none&boundaries_ms="+[+now-86400000,+now,+now+86400000].join(","));
 return await until(async()=>{const data=await read();return data.days.at(-1).total_tokens?data:null});
}
const start='wait=740 wait=2050 move=50,835 wait=610 until=token_brief:true wait=360 ';
const year='click=50,835 move=4,3 wait=580 until=statistics:true,report_load:false,report_error:false ';
async function scenes(c){
  const flow=start+'stat-brief '+year+'expect=report_turns:8,report_token:null,report_model:false statistics '+
    'click=380,171 wait=390 expect=report_projects:true stat-projects text=check wait=410 stat-filter key=enter move=4,3 wait=650 '+
    'until=report_projects:false,report_project:Checkout,report_load:false expect=report_turns:1,report_token:null stat-selected '+
    'click=481,170 move=4,3 wait=420 expect=report_range:true stat-range click=520,270 move=4,3 wait=380 stat-seven '+
    'click=1082,524 move=4,3 wait=690 until=report_range:false,report_days:7,report_selection:6 stat-week '+
    'click=1335,345 move=4,3 wait=440 expect=report_model:true,report_refresh:3 stat-model scroll=-7,1122,612 wait=450 stat-detail '+
    'scroll=8,1122,611 wait=360 click=1364,106 wait=470 until=report_refresh:4,report_load:false click=50,835 wait=350 expect=statistics:false,scoped:false';
  await native(c,flow.split(/\s+/));
}
async function ledger(c){
  const data=await readings(c);
  assert.equal(data.days.at(-1).total_tokens,50000);
  assert.equal(data.days.at(-1).turns,9);
  const date=new Date(),n=Math.round((date.setHours(0,0,0,0)-new Date(date.getFullYear(),0,1))/86400000);
  const middle=new Date(date.getFullYear(),0,1+Math.floor(n/2));
  let flow=start+'stat-data-brief '+year+'expect=report_turns:9,report_token:50000,report_groups:1 stat-data '+
    'click=1329,349 move=5,3 wait=480 expect=report_model:true,report_groups:2,report_refresh:1 stat-data-model '+
    `hover_button=${middle.getFullYear()}年${middle.getMonth()+1}月${middle.getDate()}日 wait=100 stat-day-hover expect=report_selection:${n} `+
    'move=820,414 wait=420 stat-data-bar move=1350,788 wait=630 stat-data-day scroll=-7,1184,648 move=5,3 wait=450 stat-data-detail '+
    'scroll=8,1190,566 move=4,3 wait=360 ';
  if(n>=43){
    const today=date.getFullYear()+'年'+(date.getMonth()+1)+'月'+date.getDate()+'日';
    flow+='tap='+today+' wait=180 expect=report_selection:'+n+',report_cursor:'+n+' key=left wait=300 key=enter wait=330 expect=report_selection:'+(n-7)+' stat-day-earlier ';
  }
  flow+='click=489,168 move=4,3 wait=410 key=left key=left key=enter wait=320 key=left key=enter wait=270 stat-selection key=enter wait=620 '+
    'until=report_days:2,report_range:false,report_load:false expect=report_turns:0,report_token:0,report_custom:true stat-custom '+
    'click=313,110 wait=460 expect=statistics:false';
  await native(c,flow.split(/\s+/));
  // Before the tooltip opens, the only repaint should fit inside one day slot.
  require('node:child_process').execFileSync('python3',['-c',`
from PIL import Image, ImageChops
def calendar(name):
    image = Image.open('native-stat-'+name+'.png').convert('RGB')
    return image.crop((image.width//5, image.height*2//3, image.width, image.height))
before = calendar('data-model')
bounds = ImageChops.difference(before, calendar('day-hover')).getbbox()
assert bounds and bounds[2]-bounds[0] <= before.width / ${Math.max(7,Math.ceil((n+1)/7))}, bounds
`],{cwd:c.out,stdio:'inherit'});
}
async function scope(c){
  await native(c,('wait=720 wait=1950 click=70,346 wait=400 '+year+
    'expect=report_project:Checkout,report_turns:1 click=350,171 wait=480 text=Cala wait=240 key=down key=enter wait=480 until=report_project:Cala,report_load:false '+
    'click=450,174 wait=470 expect=report_range:true key=pageup wait=380 key=escape wait=390 expect=report_custom:false,report_refresh:2 '+
    'click=51,836 wait=370 expect=statistics:false,scoped:true click=208,836 wait=470 click=208,836 wait=450 expect=statistics:false,scoped:true,error:false').split(/\s+/));
}
if(require.main===module)(async()=>{
  for(const [name,test]of Object.entries({scenes,ledger,scope})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
module.exports={readings};

