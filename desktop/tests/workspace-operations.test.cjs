const {test} = require('node:test');
const assert = require('node:assert/strict');
const {buildSync} = require('esbuild');
const {join} = require('node:path');

const source = buildSync({
  entryPoints: [join(__dirname, '../src/api/host.ts')],
  bundle: true, platform: 'node', packages: 'external', write: false,
}).outputFiles[0].text;
const loadHost = new Function('module', 'require', 'window', 'sessionStorage', 'localStorage', 'fetch', 'FileReader', source);

function pairedClient() {
  const calls = [];
  async function fetch(url, options) {
    calls.push({url, ...options});
    if (url.includes('/file?')) return new Response('%PDF-test', {headers: {'Content-Type': 'application/pdf'}});
    return Response.json({});
  }
  class FileReader {
    async readAsDataURL(blob) {
      this.result = 'data:' + blob.type + ';base64,' + Buffer.from(await blob.arrayBuffer()).toString('base64');
      this.onload();
    }
  }
  const client = {exports: {}};
  loadHost(client, require, {}, {getItem: () => 'paired'}, {getItem: () => 'en'}, fetch, FileReader);
  return {calls, run: client.exports.pairedHost};
}

test('remote port preview opens on the selected executor and closes on the local Core', async () => {
  const {run, calls} = pairedClient();
  await run('portPreview', {hostId: 'remote', id: 'task', port: 3000});
  await run('closePortPreview', {hostId: 'remote', id: 'preview'});
  assert.equal(calls[0].url, '/v1/workspace/v2/hosts/remote/tasks/task/port-preview');
  assert.deepEqual(JSON.parse(calls[0].body), {port: 3000});
  assert.equal(calls[1].url, '/v1/port-previews/preview');
  assert.equal(calls[1].method, 'DELETE');
});

test('PDF bytes are returned as a binary data URL', async () => {
  const {run} = pairedClient();
  const file = await run('sessionFile', {id: 'task', path: 'report.pdf'});
  assert.equal(file.mime, 'application/pdf');
  assert.equal(file.text, undefined);
  assert.equal(Buffer.from(file.src.split(',')[1], 'base64').toString(), '%PDF-test');
});

test('archive, rename and account settings retain executor and payload', async () => {
  const {run, calls} = pairedClient();
  await run('archiveTopic', {id: 't', hostId: 'remote', archived: false});
  await run('renameTopic', {id: 't', hostId: 'remote', project_id: 'p', previous: 'old', title: 'new'});
  await run('setTaskAccount', {id: 'task', hostId: 'remote', account: null, auto_switch: true});
  assert.equal(calls[0].method, 'DELETE');
  assert.equal(calls[0].url, '/v1/workspace/v2/hosts/remote/topics/t/archive');
  assert.deepEqual(JSON.parse(calls[1].body), {project_id: 'p', previous: 'old', title: 'new'});
  assert.deepEqual(JSON.parse(calls[2].body), {account: null, auto_switch: true});
});

test('agent installation and default edits retain target host without copying credentials', async () => {
  const {run, calls} = pairedClient();
  await run('agentInstallations', {hostId: 'mini'});
  await run('installAgent', {hostId: 'mini', agent: 'pi'});
  await run('saveAgentDefault', {hostId: 'mini', agent: 'claude', provider_id: 'chatgpt-pool', model: 'gpt-test'});
  await run('saveSubscriptionPolicy', {hostId: 'mini', auto_switch: true});
  assert.ok(calls.every(c => c.url.startsWith('/v1/workspace/v2/hosts/mini/')));
  assert.ok(calls[1].url.endsWith('/agents/pi/install'));
  assert.deepEqual(JSON.parse(calls[2].body), {provider_id: 'chatgpt-pool', model: 'gpt-test'});
  assert.deepEqual(JSON.parse(calls[3].body), {auto_switch: true});
});

test('subscription account operations keep both source and execution device', async () => {
  const {run, calls} = pairedClient();
  const target = {hostId: 'mini', source: 'claude'};
  await run('subscriptionAccounts', target);
  await run('addSubscriptionAccount', {...target, name: 'Work'});
  await run('loginSubscriptionAccount', {...target, id: 'work'});
  await run('reorderSubscriptionAccounts', {...target, ids: ['work', 'claude-default']});
  await run('saveSubscriptionPolicy', {...target, auto_switch: true});
  assert.ok(calls.every(c => c.url.startsWith('/v1/workspace/v2/hosts/mini/subscriptions/claude/')));
  assert.deepEqual(JSON.parse(calls[1].body), {name: 'Work'});
  assert.ok(calls[2].url.endsWith('/accounts/work/login'));
  assert.deepEqual(JSON.parse(calls[3].body), {ids: ['work', 'claude-default']});
  assert.deepEqual(JSON.parse(calls[4].body), {auto_switch: true});
});

test('deleting one session targets only its own executor and task', async () => {
  const {run,calls}=pairedClient();
  await run('deleteSession',{id:'child'});
  await run('deleteSession',{hostId:'mini',id:'other'});
  assert.deepEqual(calls.map(c=>[c.url,c.method]),[
    ['/v1/tasks/child','DELETE'],['/v1/workspace/v2/hosts/mini/tasks/other','DELETE']
  ]);
});

test('cascade confirms the preview revision on the same executor', async () => {
  const {run,calls}=pairedClient();
  const ref={id:'parent',hostId:'mini'};
  await run('previewSessionDelete',ref);
  await run('deleteSession',{...ref,expected:'revision'});
  assert.deepEqual(calls.map(c=>[c.url,c.method]),[
    ['/v1/workspace/v2/hosts/mini/tasks/parent?delete_preview=true','GET'],
    ['/v1/workspace/v2/hosts/mini/tasks/parent?cascade=true&expected=revision','DELETE']
  ]);
});

test('Pi component actions keep the selected host and package', async () => {
  const {run,calls}=pairedClient();
  await run('installAgent',{hostId:'mini',agent:'pi',component:'openma-pi-acp'});
  await run('updateAgent',{hostId:'mini',agent:'pi',component:'pi'});
  assert.ok(calls[0].url.endsWith('/v1/workspace/v2/hosts/mini/agents/pi/install'));
  assert.ok(calls[1].url.endsWith('/v1/workspace/v2/hosts/mini/agents/pi/update'));
  assert.deepEqual(calls.map(call=>JSON.parse(call.body)),[{component:'openma-pi-acp'},{component:'pi'}]);
});

test('side questions and stop use an independent request on the session executor',async()=>{
  const {run,calls}=pairedClient();
  const key={hostId:'mini',id:'task',request:'question'};
  const input={prompt:'why?',history:[['one','two']]};
  await run('sideAsk',{...key,...input});
  await run('sideStatus',key);
  await run('sideStop',key);
  assert.ok(calls.every(c=>c.url.endsWith('/v1/workspace/v2/hosts/mini/tasks/task/session/side/question')));
  assert.deepEqual(calls.map(c=>c.method),['POST','GET','DELETE']);
  assert.deepEqual(JSON.parse(calls[0].body),input);
});
for(const sample of require('../../scripts/desktop/side-cases.json')){
  test('desktop side request · '+sample.name,async()=>{
    const {run,calls}=pairedClient();
    const prompt=sample.prompt.repeat(sample.copies??1);
    const history=[];
    for(const {count,text,repeat} of sample.answers){
      for(let i=0;i<count;i++)history.push(['第'+(history.length+1)+'问',text.repeat(repeat)]);
    }
    const recent=history.slice(history.length-sample.keep);
    const original=JSON.stringify(history);
    for(const hostId of ['', 'mini']){
      const send=()=>run('sideAsk',{id:'task',request:'question',hostId,prompt,history});
      if(sample.bytes===null){
        await assert.rejects(send,/too long/);
        assert.equal(calls.length,0);
      }else{
        await send();
        const {body}=calls.at(-1);
        assert.equal(Buffer.byteLength(body),sample.bytes);
        assert.deepEqual(JSON.parse(body),{prompt,history:recent});
      }
      assert.equal(JSON.stringify(history),original);
    }
  });
}
test('Topic and independent workspace reviews use their own executor routes',async()=>{
  const {run,calls}=pairedClient();
  await run('topicChanges',{hostId:'mini',id:'parent'});
  await run('topicChanges',{hostId:'mini',id:'parent',path:'a #1.md'});
  await run('sessionChanges',{hostId:'mini',id:'child',path:'a #1.md'});
  await run('sessionChanges',{hostId:'mini',id:'child',scope:'both'});
  await run('sessionChanges',{hostId:'mini',id:'child',scope:'uncommitted',path:'a #1.md'});
  assert.ok(calls[0].url.endsWith('/v1/workspace/v2/hosts/mini/topics/parent/changes'));
  assert.ok(calls[1].url.endsWith('/v1/workspace/v2/hosts/mini/topics/parent/changes?path=a%20%231.md'));
  assert.ok(calls[2].url.endsWith('/v1/workspace/v2/hosts/mini/tasks/child/changes?path=a%20%231.md'));
  assert.ok(calls[3].url.endsWith('/v1/workspace/v2/hosts/mini/tasks/child/changes?scope=both'));
  assert.ok(calls[4].url.endsWith('/v1/workspace/v2/hosts/mini/tasks/child/changes?path=a%20%231.md&scope=uncommitted'));
});

test('file edits and HEAD use the same executor and literal path',async()=>{
  const {run,calls}=pairedClient();
  const file={hostId:'mini',id:'test',path:'docs/a #1.md'};
  await run('sessionHead',file);
  await run('saveSessionFile',{...file,text:'new',expected:'old'});
  assert.ok(calls[0].url.endsWith('/v1/workspace/v2/hosts/mini/tasks/test/changes?head=true&path=docs%2Fa%20%231.md'));
  assert.ok(calls[1].url.endsWith('/v1/workspace/v2/hosts/mini/tasks/test/file'));
  assert.equal(calls[1].method,'PUT');
  assert.deepEqual(JSON.parse(calls[1].body),{path:file.path,text:'new',expected:'old'});
});

test('Git version checks and updates target the selected execution device', async () => {
  const {run,calls}=pairedClient();
  await run('gitVersions',{hostId:'mini'});
  await run('updateGit',{hostId:'mini'});
  assert.ok(calls[0].url.endsWith('/v1/workspace/v2/hosts/mini/git/versions'));
  assert.ok(calls[1].url.endsWith('/v1/workspace/v2/hosts/mini/git/update'));
  assert.equal(calls[1].method,'POST');
});

test('worktree usage and cleanup settings use the selected device', async () => {
  const {run,calls}=pairedClient();
  await run('worktreeUsage',{hostId:'mini'});
  await run('saveWorktreeSettings',{hostId:'mini',cleanup_minutes:0});
  assert.ok(calls[0].url.endsWith('/v1/workspace/v2/hosts/mini/git/worktrees/usage'));
  assert.equal(calls[0].method,'GET');
  assert.ok(calls[1].url.endsWith('/v1/workspace/v2/hosts/mini/git/worktrees'));
  assert.equal(calls[1].method,'PATCH');
  assert.deepEqual(JSON.parse(calls[1].body),{cleanup_minutes:0});
  await run('worktreeUsage',{hostId:'mini',cached:true});
  await run('worktreeUsage',{hostId:'mini',cached:true,poll:true});
  assert.ok(calls[2].url.endsWith('/v1/workspace/v2/hosts/mini/git/worktrees/usage?cached=true'));
  assert.ok(calls[3].url.endsWith('/v1/workspace/v2/hosts/mini/git/worktrees/usage?poll=true'));
});

test('new subscription login stays on the selected device until explicit save',async()=>{
 const {run,calls}=pairedClient();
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
 const {run,calls}=pairedClient();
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
 const {run,calls}=pairedClient();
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
 const {run,calls}=pairedClient();
 const settings={arguments:'--verbose',permission_mode:'approve_for_me',environment:{LOG_LEVEL:null}};
 await run('saveAgentLaunch',{hostId:'mini',agent:'agy',...settings});
 assert.ok(calls[0].url.endsWith('/hosts/mini/agents/agy/launch'));
 assert.equal(calls[0].method,'PUT');
 assert.deepEqual(JSON.parse(calls[0].body),settings);
});
test('connection management keeps each operation on the selected Core',async()=>{
 const {run,calls}=pairedClient();
 for(const [op,args] of [
   ['extensions'],['installExtension',{service:'feishu'}],
   ['uninstallExtension',{service:'feishu'}],['connectionCatalog'],['connectionCatalog',{profiles:true}],['startFeishu',{id:'default',draft:true}],
   ['feishuGroups',{id:'lark',cursor:'a+b/c='}],
   ['feishuRoute',{id:'lark'}],['saveFeishuRoute',{id:'lark',role:'personal',visibility:'private'}],
   ['stopFeishu',{id:'default',draft:true}],['configureSlack',{id:'a',owner_id:'user'}],
 ])await run(op,{hostId:'linux',...args});
 assert.deepEqual(calls.map(c=>[c.method,c.url]),[
   ['GET','/v1/workspace/v2/hosts/linux/extensions'],['POST','/v1/workspace/v2/hosts/linux/extensions/feishu/install'],
   ['DELETE','/v1/workspace/v2/hosts/linux/extensions/feishu'],
   ['GET','/v1/workspace/v2/hosts/linux/connection-catalog'],['GET','/v1/workspace/v2/hosts/linux/connection-catalog?profiles=true'],
   ['POST','/v1/workspace/v2/hosts/linux/connectors/feishu/setup?draft=default'],
   ['GET','/v1/workspace/v2/hosts/linux/connectors/feishu/groups?account=lark&cursor=a%2Bb%2Fc%3D'],
   ['GET','/v1/workspace/v2/hosts/linux/connectors/feishu/route?account=lark'],['POST','/v1/workspace/v2/hosts/linux/connectors/feishu/route?account=lark'],
   ['DELETE','/v1/workspace/v2/hosts/linux/connectors/feishu/setup?draft=default'],['PUT','/v1/workspace/v2/hosts/linux/connectors/slack/setup?account=a'],
 ]);
 assert.deepEqual(JSON.parse(calls.at(-1).body),{owner_id:'user'});
});
test('session restore runs on the task executor', async () => {
  const {run,calls}=pairedClient();
  await run('restoreSession',{id:'task',hostId:'mini'});
  assert.deepEqual(calls.map(c=>[c.method,c.url]),[
    ['POST','/v1/workspace/v2/hosts/mini/tasks/task/session/restore'],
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
  const {run,calls}=pairedClient();
  await run('deviceProjects',{hostId:'mini',space:'personal'});
  assert.ok(calls[0].url.endsWith('/hosts/mini/spaces/personal/snapshot?projects_only=true'));
});

test('ACP installations and local commands use the selected executor and shared launch fields',async()=>{
 const {run,calls}=pairedClient();
 const hostId='mini',agent='acp-local-dev';
 const local={source:'local',name:'Dev',command:'dev',arguments:'acp',environment:{NO_COLOR:'1'}};
 await run('acpRegistry',{hostId});
 await run('registerAcpAgent',{hostId,...local});
 await run('removeAcpAgent',{hostId,agent});
 assert.deepEqual(calls.map(c=>[c.method,c.url]),[
   ['GET','/v1/workspace/v2/hosts/mini/agents/registry'],
   ['POST','/v1/workspace/v2/hosts/mini/agents/registrations'],
   ['DELETE','/v1/workspace/v2/hosts/mini/agents/registrations/acp-local-dev']
 ]);
 assert.deepEqual(JSON.parse(calls[1].body),local);
});
