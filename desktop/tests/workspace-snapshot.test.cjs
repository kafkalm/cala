const {test}=require('node:test');const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/api/workspaceSnapshot.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};new Function('module','exports',code)(loaded,loaded.exports);
const {workspaceKey,workspaceRef}=loaded.exports;
test('executor keys round trip without conflating native identifiers',()=>{
 assert.equal(workspaceKey('', 'task'),'task');assert.deepEqual(workspaceRef('task'),{hostId:'',id:'task'});
 assert.deepEqual(workspaceRef(workspaceKey('remote','task')),{hostId:'remote',id:'task'});
});
