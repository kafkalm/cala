const {test}=require('node:test');const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/api/workspaceSnapshot.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};new Function('module','exports',code)(loaded,loaded.exports);
const {workspaceKey,workspaceRef}=loaded.exports;
test('executor keys round trip without conflating native identifiers',()=>{
 assert.equal(workspaceKey('', 'task'),'task');assert.deepEqual(workspaceRef('task'),{hostId:'',id:'task'});
 assert.deepEqual(workspaceRef(workspaceKey('remote','task')),{hostId:'remote',id:'task'});
});

test('manual pairing ignores Mesh copies from older Cores and keeps native IDs scoped to the executor',()=>{
  const {pairedSnapshot}=loaded.exports;
  const board={
    snapshot_at:123,revision:'local-cursor',
    devices:[{host_id:'mini'},{host_id:'studio'}],
    projects:[{id:'inspiration'},{id:workspaceKey('studio','inspiration'),hostId:'studio'}],
    topics:[{id:'topic',project_id:'inspiration'},{id:workspaceKey('studio','topic'),hostId:'studio'}],
    tasks:[{id:'task',topic_id:'topic'},{id:workspaceKey('studio','task')}],
    requests:[{id:'request',task_id:'task'},{id:'request',task_id:workspaceKey('studio','task')}],
  };
  const source={host_id:'mini',name:'Mac mini'};
  for (const hostId of ['', 'mini']) {
    const result=pairedSnapshot(board,source,hostId);
    for(const key of ['projects','topics','tasks','requests','devices'])assert.equal(result[key].length,1);
    assert.equal(result.revision,undefined);
    assert.equal(result.projects[0].id,workspaceKey(hostId,'inspiration'));
    assert.equal(result.topics[0].project_id,result.projects[0].id);
    assert.equal(result.tasks[0].topic_id,result.topics[0].id);
    assert.equal(result.requests[0].task_id,result.tasks[0].id);
    assert.equal(result.requests[0].id,'request');
    assert.equal(result.topics[0].device.name,source.name);
  }
});

test('a forwarded board keeps exactly the same keys as the direct board', () => {
  const source = {host_id: 'book', name: 'MacBook'};
  const board = {
    snapshot_at: 12,
    devices: [{host_id: 'book'}],
    projects: [{id:'inspiration'}],
    topics: [{id:'topic', project_id:'inspiration'}],
    tasks: [{id:'task', topic_id:'topic'}],
    requests: [{id:'approval', task_id:'task'}],
  };
  const {pairedSnapshot} = loaded.exports;
  const direct = pairedSnapshot(board, source, 'book');
  assert.deepEqual(pairedSnapshot(direct, source, 'book'), direct);
});
