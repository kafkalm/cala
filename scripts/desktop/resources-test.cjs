const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const start='wait=630 wait=2100 ';
const menu='click=325,782 move=5,3 wait=470 expect=resource_menu:true ';
const types=menu+'click=286,745 move=5,3 wait=800 expect=resource_types:true,resource_sections:4,resource_menu:false ';
async function monitor(c){
  await native(c,(start+'click=130,838 move=4,3 wait=830 expect=resources:true,resource_ready:true,resource_error:false resources '+
    'click=365,430 move=5,3 wait=780 expect=resource_ram:true,resource_asc:false resource-memory '+
    menu+'resource-menu click=286,745 move=5,3 wait=835 expect=resource_types:true,resource_sections:4 resource-types '+
    'tap=Cala~·~进程 move=5,3 wait=650 expect=resource_groups:1,resource_cala:true resource-process '+
    'click=325,786 wait=340 click=281,706 move=5,3 wait=600 expect=resource_groups:0,resource_types:false '+
    'tap=按会话分组 wait=310 expect=resource_menu:true key=end key=enter wait=520 expect=resource_menu:false,resource_types:true '+
    'tap=按类型分组 wait=320 key=down key=up key=enter wait=420 expect=resource_types:false,resource_menu:false '+
    'move=104,507 wait=330 expect=resource_pinned:true click=104,507 wait=960 expect=resources:false,session:true,error:false').trim().split(/\s+/));
}
async function quota(c){
  await native(c,('wait=740 wait=1200 until=quota_count:1,quota_loading:false click=79,789 move=4,3 wait=740 expect=quota_open:true quota '+
    'click=330,571 move=4,3 wait=510 until=quota_request:2,quota_loading:false quota-refresh click=55,721 wait=980 wait=450 wait=290 '+
    'until=settings:4,subscriptions:5,settings_top:-522,quota_open:false wait=580 quota-subscriptions').split(/\s+/));
  await native(c,['wait=680','wait=1640','until=quota_count:1,quota_request:1'],null,null);
}
async function stop(c){
  const first=start+'click=65,354 wait=320 click=1150,302 wait=860 key=cmd-t wait=80';
  const pick='right=100,699 wait=400 expect=resource_menu:true click=155,719 wait=510 expect=resource_confirm:true,resource_target:sleep,resource_force:false ';
  const steps='key=enter until=term_ready:true wait=940 click=128,836 wait=590 click=370,430 wait=410 '+types+
    'until=resource_stoppable:true click=34,699 wait=720 move=100,699 wait=290 resource-run '+pick+'resource-prompt click=281,782 wait=340 expect=resource_confirm:false '+
    'tap=按类型分组 wait=290 key=escape wait=220 expect=resource_menu:false key=shift-tab wait=230 key=shift-f10 wait=290 expect=resource_menu:true '+
    'key=escape wait=230 expect=resource_menu:false key=shift-f10 wait=310 expect=resource_menu:true key=enter wait=320 expect=resource_confirm:true,resource_target:sleep,resource_force:false '+
    'click=363,782 move=4,3 wait=1750 expect=resource_confirm:false,resource_error:false resource-stopped';
  await native(c,[...first.split(' '),'text=sleep 40',...steps.split(/\s+/)]);
  const {processes}=await c.api('device/processes');
  assert.equal(processes.filter(p=>p.name==='sleep').length,0);
}
(async()=>{
  for(const [name,test]of Object.entries({monitor,stop,quota})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

