const {test}=require('node:test');const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/api/workspaceSnapshot.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};new Function('module','exports',code)(loaded,loaded.exports);
const {mergeWorkspace,workspaceKey,workspaceRef}=loaded.exports;
test('same native IDs on two hosts remain distinct; other Spaces are excluded',()=>{
 const local={projects:[{id:'p'}],topics:[{id:'t',project_id:'p'}],tasks:[{id:'k',topic_id:'t'}]};
 const remote={projects:[{id:'p',space_id:'s'},{id:'other',space_id:'other'}],topics:[{id:'t',project_id:'p'},{id:'hidden',project_id:'other'}],tasks:[{id:'k',topic_id:'t'},{id:'hidden',topic_id:'hidden'}],snapshot_at:123};
 const result=mergeWorkspace(local,[{}, {peer:{host_id:'remote',name:'Mac',state:'offline'},snapshot:remote,stale:true},{peer:{host_id:'missing'},snapshot:null}], 's');
 assert.equal(result.projects.length,2);assert.equal(result.tasks.length,2);
 assert.deepEqual(workspaceRef(result.tasks[1].id),{hostId:'remote',id:'k'});
 assert.equal(result.tasks[1].topic_id,workspaceKey('remote','t'));
 assert.equal(result.topics[1].device.stale,true);assert.equal(result.topics[1].snapshot_at,123);
 assert.equal(result.unavailable.length,1);assert.equal(local.projects.length,1);
});
