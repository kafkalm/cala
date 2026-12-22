const {test}=require('node:test');
const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/shared/monitor/tokenActivity.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const mod={exports:{}};new Function('module','exports',code)(mod,mod.exports);
const {dayBoundaries,presetPeriod,readTokenActivity}=mod.exports;
const yearBoundaries=year=>dayBoundaries(+new Date(year,0,1),+new Date(year,11,31));
const boundaries=[0,1,2];
test('local year boundaries include leap day and daylight saving days',()=>{
 const previous=process.env.TZ;process.env.TZ='America/New_York';
 try{const days=yearBoundaries(2024);assert.equal(days.length,367);const lengths=days.slice(1).map((end,i)=>(end-days[i])/3600000);assert.ok(lengths.includes(23));assert.ok(lengths.includes(25));assert.equal(new Date(days.at(-1)).getFullYear(),2025);assert.equal(yearBoundaries(2025).length,366)}finally{if(previous===undefined)delete process.env.TZ;else process.env.TZ=previous}
});
test('statistics issues one Core business request with native scope and grouping',async()=>{
 const calls=[];const expected={days:[],groups:[],devices:[]};
 const result=await readTokenActivity(async(op,args)=>{calls.push({op,args});return expected},'personal',JSON.stringify(['remote','project']),boundaries,'model');
 assert.equal(result,expected);assert.equal(calls.length,1);assert.equal(calls[0].op,'tokenActivity');
 assert.equal(calls[0].args.calendar_zone,Intl.DateTimeFormat().resolvedOptions().timeZone);
 assert.equal(calls[0].args.executor,'remote');assert.equal(calls[0].args.project_id,'project');assert.equal(calls[0].args.group_by,'model');
});
test('presets include both endpoints and cross a year or leap day',()=>{
 const today=+new Date(2025,0,2);
 for(const [key,length] of Object.entries({today:1,lastSevenDays:7,lastThirtyDays:30,thisMonth:2,thisYear:2,lastYear:366})){
   const {from,to}=presetPeriod(key,today);
   const days=dayBoundaries(from,to);
   assert.equal(days.length,length+1);
   assert.equal(days.at(-1),key==='lastYear'?+new Date(2025,0,1):+new Date(2025,0,3));
 }
 assert.equal(presetPeriod('lastSevenDays',today).from,+new Date(2024,11,27));
});

test('cache hit weights paired inputs; missing prices never become zero from idle days',()=>{
 const {activityMetrics}=mod.exports;
 const idle={turns:0,cost_usd:0};
 const paid={turns:1,cache_input_tokens:100,cached_input_tokens:20,cost_usd:0.012};
 const unpriced={turns:1,cache_input_tokens:900,cached_input_tokens:880,cost_usd:null};
 assert.deepEqual(activityMetrics([idle,paid,unpriced]),{turns:2,cache:.9,cost:.012});
 assert.equal(activityMetrics([idle,unpriced]).cost,null);
 assert.equal(activityMetrics([idle]).cost,0);
 assert.equal(activityMetrics([idle]).cache,null);
 assert.equal(activityMetrics([{turns:0,cost_usd:null}]).cost,null);
});
test('daily and monthly totals sum readings without treating missing samples as zero',()=>{
 const {tokenTotal,activityTrend}=mod.exports;
 const idle={turns:0,total_tokens:0};
 const missing={turns:1,total_tokens:null};
 const measured={turns:1,total_tokens:400};
 assert.equal(tokenTotal([idle,missing,measured]),400);
 assert.equal(tokenTotal([idle,missing]),null);
 assert.equal(tokenTotal([idle]),0);
 assert.equal(tokenTotal([]),null);
 const days=Array.from({length:43},(_,i)=>({from_ms:+new Date(2026,0,i+1),...(i===0?missing:i===32?measured:idle)}));
 assert.deepEqual(activityTrend(days).map(b=>b.total),[null,400]);
});
test('trend keeps daily values through 42 days and groups longer periods by local month',()=>{
 const {activityTrend}=mod.exports;
 const days=Array.from({length:43},(_,i)=>({from_ms:+new Date(2025,11,i+1),total_tokens:i===0?null:1,turns:1}));
 assert.equal(activityTrend(days.slice(1)).length,42);
 const trend=activityTrend(days);
 assert.deepEqual(trend.map(b=>b.total),[30,12]);
});

test('one snapshot gives both distributions across devices, including unlabelled old hosts',()=>{
 const {activityDistributions}=mod.exports;
 const readers=[
   {report:{days:[{turns:3,total_tokens:42,breakdown:[
     {agent:'codex',model:'m',total_tokens:7},
     {agent:'codex',model:'s',total_tokens:35},
     {agent:'claude',model:'x',total_tokens:null},
   ]}]}},
   {report:{days:[{turns:1,total_tokens:8,breakdown:[{agent:'claude',model:'m',total_tokens:8}]}]}},
   {report:{days:[{turns:1,total_tokens:2},{turns:0,total_tokens:0}]}},
   {report:null},
 ];
 const names=rows=>rows.map(({label,total})=>[label,total]);
 const groups=activityDistributions(readers);
 assert.deepEqual(names(groups.agent),[['codex',42],['claude',8],[null,2]]);
 assert.deepEqual(names(groups.model),[['s',35],['m',15],[null,2],['x',null]]);
});
