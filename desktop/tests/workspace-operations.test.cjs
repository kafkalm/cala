const {test}=require('node:test');const assert=require('node:assert/strict');const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
function bridge(){const handlers={},calls=[];const electron={Menu:{getApplicationMenu:()=>({append(){}}),setApplicationMenu(){}},MenuItem:class{},ipcMain:{handle:(name,fn)=>handlers[name]=fn}};
 const context={module:{exports:{}},__dirname:path.resolve(__dirname,'..'),Buffer,AbortSignal,URLSearchParams,fetch:async(url,options)=>{calls.push({url,...options});if(url.includes('/file?'))return new Response('%PDF-test',{headers:{'content-type':'application/pdf'}});return Response.json({id:'preview',url:'http://127.0.0.1:4000/.cala/open/ticket'})},require:id=>id==='electron'?electron:id==='./src/i18n/catalog.cjs'?require('../src/i18n/catalog.cjs'):id==='./workspace-routes.cjs'?require('../workspace-routes.cjs'):id==='./host-token.cjs'?{hostToken:async()=> 'test-only'}:id==='./remote-operation.cjs'?require('../remote-operation.cjs'):require(id),process:{env:{}}};
 vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../feishu-menu.cjs'),'utf8'),context);context.module.exports.installFeishuMenu();
 const frame={url:require('node:url').pathToFileURL(path.resolve(__dirname,'../dist/index.html')).href};return {calls,run:(op,args)=>handlers['cala:spaces']({senderFrame:frame,sender:{mainFrame:frame}},op,args)};
}
test('remote port preview opens through local Core and closes locally, not on executor',async()=>{const {run,calls}=bridge();await run('portPreview',{hostId:'remote',id:'task',port:3000});await run('closePortPreview',{hostId:'remote',id:'preview'});assert.equal(calls[0].url,'http://127.0.0.1:4318/v1/hosts/remote/tasks/task/port-preview');assert.deepEqual(JSON.parse(calls[0].body),{port:3000});assert.equal(calls[1].url,'http://127.0.0.1:4318/v1/port-previews/preview');assert.equal(calls[1].method,'DELETE')});
test('PDF bytes are returned as binary data URL, not decoded as text',async()=>{const {run}=bridge();const file=await run('sessionFile',{id:'task',path:'report.pdf'});assert.equal(file.mime,'application/pdf');assert.equal(file.text,undefined);assert.equal(Buffer.from(file.src.split(',')[1],'base64').toString(),'%PDF-test')});
test('archive, rename and account settings retain executor and payload',async()=>{const {run,calls}=bridge();await run('archiveTopic',{id:'t',hostId:'remote',archived:false});await run('renameTopic',{id:'t',hostId:'remote',project_id:'p',previous:'old',title:'new'});await run('setTaskAccount',{id:'task',hostId:'remote',account:null,auto_switch:true});assert.equal(calls[0].method,'DELETE');assert.ok(calls[0].url.endsWith('/hosts/remote/topics/t/archive'));assert.deepEqual(JSON.parse(calls[1].body),{project_id:'p',previous:'old',title:'new'});assert.deepEqual(JSON.parse(calls[2].body),{account:null,auto_switch:true})});
test('agent installation and default edits retain target host without copying credentials',async()=>{const {run,calls}=bridge();await run('agentInstallations',{hostId:'mini'});await run('installAgent',{hostId:'mini',agent:'pi'});await run('saveAgentDefault',{hostId:'mini',agent:'claude',provider_id:'chatgpt-pool',model:'gpt-test'});await run('saveSubscriptionPolicy',{hostId:'mini',auto_switch:true});assert.ok(calls.every(c=>c.url.includes('/v1/hosts/mini/')));assert.ok(calls[1].url.endsWith('/agents/pi/install'));assert.deepEqual(JSON.parse(calls[2].body),{provider_id:'chatgpt-pool',model:'gpt-test'});assert.deepEqual(JSON.parse(calls[3].body),{auto_switch:true})});
test('subscription account operations keep both source and execution device',async()=>{const {run,calls}=bridge();await run('subscriptionAccounts',{hostId:'mini',source:'claude'});await run('addSubscriptionAccount',{hostId:'mini',source:'claude',name:'Work'});await run('loginSubscriptionAccount',{hostId:'mini',source:'claude',id:'work'});await run('reorderSubscriptionAccounts',{hostId:'mini',source:'claude',ids:['work','claude-default']});await run('saveSubscriptionPolicy',{hostId:'mini',source:'claude',auto_switch:true});assert.ok(calls.every(c=>c.url.includes('/hosts/mini/subscriptions/claude/')));assert.deepEqual(JSON.parse(calls[1].body),{name:'Work'});assert.ok(calls[2].url.endsWith('/accounts/work/login'));assert.deepEqual(JSON.parse(calls[3].body),{ids:['work','claude-default']});assert.deepEqual(JSON.parse(calls[4].body),{auto_switch:true})});

test('deleting one session targets only its own executor and task', async () => {
  const {run,calls}=bridge();
  await run('deleteSession',{id:'child'});
  await run('deleteSession',{hostId:'mini',id:'other'});
  assert.deepEqual(calls.map(c=>[new URL(c.url).pathname,c.method]),[
    ['/v1/tasks/child','DELETE'],['/v1/hosts/mini/tasks/other','DELETE']
  ]);
});

test('cascade confirms the preview revision on the same executor', async () => {
  const {run,calls}=bridge();
  const ref={id:'parent',hostId:'mini'};
  await run('previewSessionDelete',ref);
  await run('deleteSession',{...ref,expected:'revision'});
  assert.deepEqual(calls.map(c=>[new URL(c.url).pathname+new URL(c.url).search,c.method]),[
    ['/v1/hosts/mini/tasks/parent?delete_preview=true','GET'],
    ['/v1/hosts/mini/tasks/parent?cascade=true&expected=revision','DELETE']
  ]);
});

test('Pi component actions keep the selected host and package', async () => {
  const {run,calls}=bridge();
  await run('installAgent',{hostId:'mini',agent:'pi',component:'openma-pi-acp'});
  await run('updateAgent',{hostId:'mini',agent:'pi',component:'pi'});
  assert.ok(calls[0].url.endsWith('/v1/hosts/mini/agents/pi/install'));
  assert.ok(calls[1].url.endsWith('/v1/hosts/mini/agents/pi/update'));
  assert.deepEqual(calls.map(call=>JSON.parse(call.body)),[{component:'openma-pi-acp'},{component:'pi'}]);
});

test('side questions and stop use an independent request on the session executor',async()=>{
  const {run,calls}=bridge();
  const key={hostId:'mini',id:'task',request:'question'};
  const input={prompt:'why?',history:[['one','two']]};
  await run('sideAsk',{...key,...input});
  await run('sideStatus',key);
  await run('sideStop',key);
  assert.ok(calls.every(c=>c.url.endsWith('/v1/hosts/mini/tasks/task/session/side/question')));
  assert.deepEqual(calls.map(c=>c.method),['POST','GET','DELETE']);
  assert.deepEqual(JSON.parse(calls[0].body),input);
});
test('Topic and independent workspace reviews use their own executor routes',async()=>{
  const {run,calls}=bridge();
  await run('topicChanges',{hostId:'mini',id:'parent'});
  await run('topicChanges',{hostId:'mini',id:'parent',path:'a #1.md'});
  await run('sessionChanges',{hostId:'mini',id:'child',path:'a #1.md'});
  await run('sessionChanges',{hostId:'mini',id:'child',scope:'both'});
  await run('sessionChanges',{hostId:'mini',id:'child',scope:'uncommitted',path:'a #1.md'});
  assert.ok(calls[0].url.endsWith('/v1/hosts/mini/topics/parent/changes'));
  assert.ok(calls[1].url.endsWith('/v1/hosts/mini/topics/parent/changes?path=a%20%231.md'));
  assert.ok(calls[2].url.endsWith('/v1/hosts/mini/tasks/child/changes?path=a%20%231.md'));
  assert.ok(calls[3].url.endsWith('/v1/hosts/mini/tasks/child/changes?scope=both'));
  assert.ok(calls[4].url.endsWith('/v1/hosts/mini/tasks/child/changes?path=a%20%231.md&scope=uncommitted'));
});

test('file edits and HEAD use the same executor and literal path',async()=>{
  const {run,calls}=bridge();
  const file={hostId:'mini',id:'test',path:'docs/a #1.md'};
  await run('sessionHead',file);
  await run('saveSessionFile',{...file,text:'new',expected:'old'});
  assert.ok(calls[0].url.endsWith('/v1/hosts/mini/tasks/test/changes?head=true&path=docs%2Fa%20%231.md'));
  assert.ok(calls[1].url.endsWith('/v1/hosts/mini/tasks/test/file'));
  assert.equal(calls[1].method,'PUT');
  assert.deepEqual(JSON.parse(calls[1].body),{path:file.path,text:'new',expected:'old'});
});

test('Git version checks and updates target the selected execution device', async () => {
  const {run,calls}=bridge();
  await run('gitVersions',{hostId:'mini'});
  await run('updateGit',{hostId:'mini'});
  assert.ok(calls[0].url.endsWith('/v1/hosts/mini/git/versions'));
  assert.ok(calls[1].url.endsWith('/v1/hosts/mini/git/update'));
  assert.equal(calls[1].method,'POST');
});

test('worktree usage and cleanup settings use the selected device', async () => {
  const {run,calls}=bridge();
  await run('worktreeUsage',{hostId:'mini'});
  await run('saveWorktreeSettings',{hostId:'mini',cleanup_minutes:0});
  assert.ok(calls[0].url.endsWith('/v1/hosts/mini/git/worktrees/usage'));
  assert.equal(calls[0].method,'GET');
  assert.ok(calls[1].url.endsWith('/v1/hosts/mini/git/worktrees'));
  assert.equal(calls[1].method,'PATCH');
  assert.deepEqual(JSON.parse(calls[1].body),{cleanup_minutes:0});
  await run('worktreeUsage',{hostId:'mini',cached:true});
  await run('worktreeUsage',{hostId:'mini',cached:true,poll:true});
  assert.ok(calls[2].url.endsWith('/v1/hosts/mini/git/worktrees/usage?cached=true'));
  assert.ok(calls[3].url.endsWith('/v1/hosts/mini/git/worktrees/usage?poll=true'));
});

test('new subscription login stays on the selected device until explicit save',async()=>{
 const {run,calls}=bridge();
 const target={hostId:'mini',source:'pi'};
 await run('loginSubscriptionAccount',{...target,id:'new'});
 await run('subscriptionLoginStatus',{...target,id:'draft'});
 await run('addSubscriptionAccount',{...target,name:'Work',login_id:'draft'});
 assert.ok(calls[0].url.endsWith('/hosts/mini/subscriptions/pi/accounts/new/login'));
 assert.ok(calls[1].url.endsWith('/hosts/mini/subscriptions/pi/accounts/draft/login'));
 assert.ok(calls[2].url.endsWith('/hosts/mini/subscriptions/pi/accounts'));
 assert.deepEqual(JSON.parse(calls[2].body),{name:'Work',login_id:'draft'});
});
test('renaming and cancelling subscription login target the selected device and source',async()=>{
 const {run,calls}=bridge();
 const account={hostId:'mini',source:'claude',id:'work'};
 await run('renameSubscriptionAccount',{...account,name:'Studio'});
 await run('cancelSubscriptionLogin',account);
 await run('removeSubscriptionAccount',account);
 assert.equal(calls[0].method,'PATCH');
 assert.ok(calls[0].url.endsWith('/hosts/mini/subscriptions/claude/accounts/work'));
 assert.deepEqual(JSON.parse(calls[0].body),{name:'Studio'});
 assert.equal(calls[2].method,'DELETE');
 assert.ok(calls[2].url.endsWith('/hosts/mini/subscriptions/claude/accounts/work'));
 assert.equal(calls[1].method,'DELETE');
 assert.ok(calls[1].url.endsWith('/hosts/mini/subscriptions/claude/accounts/work/login'));
});

test('topic suggestions use the selected project and executor before a task exists',async()=>{
 const {run,calls}=bridge();
 const project={id:'project',hostId:'mini'};
 await run('projectSkills',{...project,agent:'agy',provider_id:'native-agy'});
 await run('projectFiles',{...project,search:'notes a'});
 await run('projectBranches',{...project,refresh:true});
 assert.ok(calls[2].url.endsWith('/hosts/mini/projects/project/branches?refresh=true'));
 assert.ok(calls[0].url.endsWith('/hosts/mini/projects/project/skills?agent=agy&provider_id=native-agy'));
 assert.ok(calls[1].url.endsWith('/hosts/mini/projects/project/files?search=notes+a'));
 assert.ok(calls.every(call=>!call.body));
});

test('launch settings retain the target host and masked variables',async()=>{
 const {run,calls}=bridge();
 const settings={arguments:'--verbose',permission_mode:'approve_for_me',environment:{LOG_LEVEL:null}};
 await run('saveAgentLaunch',{hostId:'mini',agent:'agy',...settings});
 assert.ok(calls[0].url.endsWith('/hosts/mini/agents/agy/launch'));
 assert.equal(calls[0].method,'PUT');
 assert.deepEqual(JSON.parse(calls[0].body),settings);
});
test('connection management keeps each operation on the selected Core',async()=>{
 const {run,calls}=bridge();
 for(const [op,args] of [
   ['extensions'],['installExtension',{service:'feishu'}],
   ['uninstallExtension',{service:'feishu'}],['connectionCatalog'],['connectionCatalog',{profiles:true}],['startFeishu',{id:'default',draft:true}],
   ['feishuGroups',{id:'lark',cursor:'a+b/c='}],
   ['feishuRoute',{id:'lark'}],['saveFeishuRoute',{id:'lark',role:'personal',visibility:'private'}],
   ['stopFeishu',{id:'default',draft:true}],['configureSlack',{id:'a',owner_id:'user'}],
 ])await run(op,{hostId:'linux',...args});
 assert.deepEqual(calls.map(c=>[c.method,new URL(c.url).pathname+new URL(c.url).search]),[
   ['GET','/v1/hosts/linux/extensions'],['POST','/v1/hosts/linux/extensions/feishu/install'],
   ['DELETE','/v1/hosts/linux/extensions/feishu'],
   ['GET','/v1/hosts/linux/connection-catalog'],['GET','/v1/hosts/linux/connection-catalog?profiles=true'],
   ['POST','/v1/hosts/linux/connectors/feishu/setup?draft=default'],
   ['GET','/v1/hosts/linux/connectors/feishu/groups?account=lark&cursor=a%2Bb%2Fc%3D'],
   ['GET','/v1/hosts/linux/connectors/feishu/route?account=lark'],['POST','/v1/hosts/linux/connectors/feishu/route?account=lark'],
   ['DELETE','/v1/hosts/linux/connectors/feishu/setup?draft=default'],['PUT','/v1/hosts/linux/connectors/slack/setup?account=a'],
 ]);
 assert.deepEqual(JSON.parse(calls.at(-1).body),{owner_id:'user'});
});
test('session restore runs on the task executor', async () => {
  const {run,calls}=bridge();
  await run('restoreSession',{id:'task',hostId:'mini'});
  assert.deepEqual(calls.map(c=>[c.method,new URL(c.url).pathname]),[
    ['POST','/v1/hosts/mini/tasks/task/session/restore'],
  ]);
});
test('terminal tickets select home or task without creating a session', () => {
  const {terminalTicket} = require('../workspace-routes.cjs').operations;
  assert.deepEqual(terminalTicket({}), ['/v1/terminal','POST',{}]);
  assert.deepEqual(terminalTicket({id:'task'}), ['/v1/tasks/task/terminal','POST',{}]);
});

test('Git focus travels with conditional and direct board reads only when supplied', () => {
  const { snapshot, directSnapshot } = require('../workspace-routes.cjs').operations;
  const args = { id: 'personal', git_focus: 'a/b' };
  assert.deepEqual(snapshot({ id: 'personal' }), ['/v1/workspace/spaces/personal/snapshot?cards=true']);
  assert.deepEqual(snapshot({...args, revision:'git-1'}), ['/v1/workspace/spaces/personal/snapshot?cards=true&revision=git-1&git_focus=a%2Fb']);
  assert.deepEqual(snapshot({...args, progress_key:'live'}), ['/v1/workspace/spaces/personal/snapshot?cards=true&progress_key=live&git_focus=a%2Fb']);
  assert.deepEqual(directSnapshot(args), ['/v1/mesh/spaces/personal/snapshot?git_focus=a%2Fb']);
});

test('device project picker scopes the list to its space and executor', async () => {
  const {run,calls}=bridge();
  await run('deviceProjects',{hostId:'mini',space:'personal'});
  assert.ok(calls[0].url.endsWith('/hosts/mini/spaces/personal/snapshot?projects_only=true'));
});

test('ACP installations and local commands use the selected executor and shared launch fields',async()=>{
 const {run,calls}=bridge();
 const hostId='mini',agent='acp-local-dev';
 const local={source:'local',name:'Dev',command:'dev',arguments:'acp',environment:{NO_COLOR:'1'}};
 await run('acpRegistry',{hostId});
 await run('registerAcpAgent',{hostId,...local});
 await run('removeAcpAgent',{hostId,agent});
 assert.deepEqual(calls.map(c=>[c.method,new URL(c.url).pathname]),[
   ['GET','/v1/hosts/mini/agents/registry'],
   ['POST','/v1/hosts/mini/agents/registrations'],
   ['DELETE','/v1/hosts/mini/agents/registrations/acp-local-dev']
 ]);
 assert.deepEqual(JSON.parse(calls[1].body),local);
});
