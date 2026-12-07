const {test}=require('node:test');
const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/features/monitor/tokenActivity.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const mod={exports:{}};new Function('module','exports',code)(mod,mod.exports);
const {yearBoundaries,readTokenActivity}=mod.exports;
const boundaries=[0,1,2];
test('local year boundaries include leap day and daylight saving days',()=>{
 const previous=process.env.TZ;process.env.TZ='America/New_York';
 try{const days=yearBoundaries(2024);assert.equal(days.length,367);const lengths=days.slice(1).map((end,i)=>(end-days[i])/3600000);assert.ok(lengths.includes(23));assert.ok(lengths.includes(25));assert.equal(new Date(days.at(-1)).getFullYear(),2025);assert.equal(yearBoundaries(2025).length,366)}finally{if(previous===undefined)delete process.env.TZ;else process.env.TZ=previous}
});
test('statistics issues one Core business request with native scope and grouping',async()=>{
 const calls=[];const expected={days:[],groups:[],devices:[]};
 const result=await readTokenActivity(async(op,args)=>{calls.push({op,args});return expected},'personal',JSON.stringify(['remote','project']),boundaries,'model');
 assert.equal(result,expected);assert.equal(calls.length,1);assert.equal(calls[0].op,'tokenActivity');
 assert.equal(calls[0].args.executor,'remote');assert.equal(calls[0].args.project_id,'project');assert.equal(calls[0].args.group_by,'model');
});
