const titles=['Blank screen after sign-in','Session reconnect loses output','Slow repository indexing','Agent response stalls','Diff view clips long lines','Repeated login prompts','Missing task notifications','Search skips archived tasks','Workspace sidebar occasionally empty','Agent ignores repository context','File preview loses scroll position','Terminal reconnect times out'];
export function ensureRadar(radars:Record<string,any>,project:string){
 const radar=radars[project]??={running:true,auto_start:false,sources:[],findings:[],analysis_errors:[]};
 if(!radar.browseFixture){
  const now=Date.now();radar.browseFixture=true;
  if(!radar.sources.length)radar.sources=[{id:'demo-feishu',kind:'feishu',target:'Cala feedback',account:'Demo',enabled:true},{id:'demo-gmail',kind:'gmail',target:'Product feedback',account:'demo@example.com',enabled:true},{id:'demo-reddit',kind:'reddit',target:'cala',account:'',enabled:false}];
  radar.findings=radar.findings.map((f:any,i:number)=>({...f,cursor:i+1,source_kinds:['feishu'],source_count:1}));
  radar.findings.push(...Array.from({length:120},(_,i)=>({id:'radar-demo-'+i,cursor:1000-i,title:titles[i%titles.length]+(i>=titles.length?` · ${['macOS','Windows','Linux'][Math.floor(i/titles.length)%3]} #${Math.floor(i/titles.length)+1}`:''),status:i>110?'archived':'pending',evidence_count:i===0?128:28-i%23,source_count:i%3===0?3:2,source_kinds:i%3===0?['feishu','gmail','reddit']:['feishu','gmail'],latest_at:now-(2+i*5)*60000})));
 }
 return radar;
}
export function demoEvidence(finding:any){return Array.from({length:finding.evidence_count},(_,i)=>({cursor:finding.evidence_count-i,source_kind:['feishu','gmail','reddit'][i%3],target:['Cala feedback','Product feedback','r/cala'][i%3],external_id:'demo-report-'+i,received_at:(finding.latest_at||Date.now())-i*60000,text:i%3===0?'After sign-in the workspace stays blank. Refreshing brings it back.':i%3===1?'Happens after returning from the login window. Reproduced twice today.':'同样的问题，登录成功后页面空白，刷新才能恢复。',url:undefined}));}
export function previewRadarPage(rows:any[],args:any,field:string){
 const filtered=rows.filter(r=>args.before==null||r.cursor<Number(args.before)).sort((a,b)=>b.cursor-a.cursor),limit=Math.min(100,Number(args.limit)||40),page=filtered.slice(0,limit);
 return {[field]:page,next_cursor:filtered.length>limit?page.at(-1).cursor:null};
}
export function previewFindings(radar:any,args:any){
 const q=(args.q||'').trim().toLowerCase();const matches=radar.findings.filter((f:any)=>!q||f.title.toLowerCase().includes(q)||demoEvidence(f).some((e:any)=>e.text.toLowerCase().includes(q)));
 const counts:Record<string,number>={};for(const f of matches)counts[f.status]=(counts[f.status]||0)+1;
 return {...previewRadarPage(matches.filter((f:any)=>!args.status||f.status===args.status),args,'findings'),...(args.before==null?{counts}:{})};
}
