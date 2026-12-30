const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
process.env.EMPTY='1';
withCore(async c=>{
  const software=(await c.api('agents/installations')).agents;
  const rows=software.flatMap((a,i)=>!a.installed&&a.installable?[i]:[]).slice(0,2);
  const choices=rows.map(i=>'click=547,'+(106+58*i)+' wait=110').join(' ');
  // Never invoke install, sign-in or a microphone prompt. Check list selection only.
  const before=(await c.api('subscriptions/chatgpt/accounts')).accounts;
  const flow=[
    'wait=650 wait=1800 wait=720 expect=setup:0,section:0,theme:false setup-light',
    'tap=Pi~·~版本与安装 wait=450 move=4,5 expect=error:false setup-components key=enter wait=420',
    choices,'expect=selected:'+rows.length,choices,'expect=selected:0',
    'click=61,832 wait=960 wait=1000 expect=theme:true setup-dark click=61,832 wait=960 wait=1100',
    'click=1367,833 wait=390 expect=section:1 setup-tools click=1367,833 wait=390 expect=section:2 setup-connectors',
    'click=1367,833 wait=810 wait=690 expect=setup:1 setup-accounts',
    'click=1339,119 wait=430 expect=account:true text=本地验证 wait=150 setup-add key=escape wait=360 expect=account:false',
    'click=1367,833 wait=570 expect=setup:2 setup-permissions click=574,828 wait=560 expect=setup:1 setup-back',
    'click=574,828 wait=250 expect=setup:0,section:2 click=574,828 wait=250 expect=setup:0,section:1',
    'click=118,757 wait=480 expect=setup:2 click=1367,833 wait=840 expect=setup:-1,error:false setup-finish',
  ];
  await native(c,flow.join(' ').trim().split(/\s+/),null,{installed:false});
  assert.equal(JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json'))).installed,true);
  assert.deepEqual((await c.api('subscriptions/chatgpt/accounts')).accounts.map(a=>a.id),before.map(a=>a.id));
  await native(c,['wait=1450','expect=setup:-1,error:false'],null,null);
  console.log('Setup persisted across process restart. Accounts unchanged.');
}).catch(e=>{console.error(e);process.exitCode=1});
