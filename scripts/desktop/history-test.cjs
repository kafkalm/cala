// Exercise scroll anchoring, a long-range jump, closing and opening, and
// forward paging on the actual Core event history (same protocol as the benchmark).
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {longSession}=require('./performance.cjs');
process.env.CALA_DESKTOP_BENCH='1';
// Fail the first forward page, after the search has populated the first
// window. Retry must ask for the same cursor once and leave the reader there.
async function retry(ctx,electron){
  const {id}=await longSession(ctx,64);
  const first=await ctx.api('events?task_id='+id+'&after=0');
  const tail=await ctx.api('events?task_id='+id+'&tail=true');
  const http=require('node:http');
  const requests=[];
  const server=http.createServer((req,res)=>{
    const url=new URL(req.url,ctx.env.CALA_URL);
    const after=Number(url.searchParams.get('after'));
    if(url.pathname.endsWith('/events')&&url.searchParams.get('task_id')===id&&
      after>=first.next_cursor&&after<tail.next_cursor){
      requests.push(after);
      if(requests.length===1){
        res.writeHead(503,{'content-type':'application/json'});
        return res.end(JSON.stringify({error:'暂时无法读取会话'}));
      }
    }
    const upstream=http.request(url,{method:req.method,headers:req.headers},r=>{
      res.writeHead(r.statusCode,r.headers);
      r.pipe(res);
    });
    upstream.on('error',()=>res.destroy());
    req.pipe(upstream);
  });
  server.listen(0,'127.0.0.1');
  await require('node:events').once(server,'listening');
  const c={...ctx,env:{...ctx.env,CALA_URL:'http://127.0.0.1:'+server.address().port}};
  try{
    if(electron){
      await require('./electron.cjs').electron(c,async({page,open,shot,one})=>{
        await open();
        await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
        await one('[data-stage=SHIPPED] .board-task-link').click();
        await page.locator('.chat-user').last().waitFor();
        await page.keyboard.press('Meta+f');
        await page.locator('.session-find input').fill('001');
        await page.locator('.session-find-current').first().waitFor();
        await page.keyboard.press('Escape');
        await page.waitForTimeout(560);
        const nav=page.locator('.turn-navigator button');
        const count=await nav.count();
        await page.mouse.move(1180,436);
        await page.mouse.wheel(0,5200);
        const button=page.locator('.session-scroll button').filter({hasText:'重试'}).last();
        await button.waitFor();
        await page.mouse.wheel(0,620);
        await shot('page-retry');
        await button.click();
        await button.waitFor({state:'detached'});
        await page.waitForFunction(n=>document.querySelectorAll('.turn-navigator button').length>n,count);
        await shot('page-recovered');
      });
    }else{
      const samples=await native(c,[
        'wait=2150 click=65,354 wait=480 click=1150,302 until=answered_turn:true wait=740',
        'key=cmd-f wait=260 text=001 until=hit:true,later:true wait=380 key=escape wait=540',
        'scroll=-62 until=later_error:true wait=340 expect=later:true,error:false spot=before page-retry',
        'tap=重试 wait=900 expect=later:true,later_error:false,error:false spot=after page-recovered'
      ].join(' ').split(' '));
      assert.ok(samples.after.prompts>samples.before.prompts);
      assert.equal(samples.before.anchor[0],samples.after.anchor[0]);
      assert.ok(Math.abs(samples.before.anchor[1]-samples.after.anchor[1])<=2,'retry displaced content');
    }
    assert.equal(requests.length,2);
    assert.equal(requests[0],requests[1]);
    console.log('PASS retry the same page once');
  }finally{server.close();server.closeAllConnections()}
}
withCore(async ctx=>{
  if(['retry','electron-retry'].includes(process.argv[2]))return retry(ctx,process.argv[2]==='electron-retry');
  await longSession(ctx,Number(process.env.TURNS||120));
  const reduced=process.argv[2]==='reduced';
  const shot=name=>reduced?[]:[name];
  const steps=[0,4,8,12,16,20,24,28,32,36,40,43];
  const travel=steps.flatMap((count,i)=>[
    ...(i?['scroll=-'+(count-steps[i-1])]:[]),
    ...(count===8?['wait=480',...shot('long-code')]:[]),
    ...(count===43?['wait=510','anchor=later',reduced?'long-reduced':'long-later']:[]),
    'spot=travel'+count
  ]);
  const commands=[
    ...(reduced?['reduce-motion=true']:[]),
    'wait=600','wait=1550','click=65,354','wait=320','click=1150,302','wait=530','wait=520',
    'anchor=end','scroll=58','wait=330','anchor=top','scroll=-58','wait=530','same=end','anchor=bottom',
    'key=cmd-f','wait=250','text=001','wait=350','wait=160','anchor=first',...shot('long-target'),'expect=hit:true,later:true',
    'key=escape','wait=200','anchor=mark','click=999,87','wait=330','anchor=closed',
    'click=1150,302','wait=630','wait=240','anchor=restored','same=mark','expect=later:true',...shot('long-restored'),
    ...travel,
  ];
  if(!reduced)commands.push(
    'key=cmd-f','wait=260','key=cmd-a','text=018','wait=790','expect=hit:true','long-checkpoint',
    'key=cmd-a','text='+String(process.env.TURNS||120),
    'wait=430','wait=210','expect=hit:true,later:false','anchor=latest'
  );
  const samples=await native(ctx,commands);
  // Compare the same message before and after a short run of wheel events.
  // Offsets in the virtual list alone include any newly loaded rows.
  const first=samples.travel0;
  const later=samples.travel43;
  console.log('Prompts on restore and after scroll',first.prompts,later.prompts);
  assert.ok(later.prompts>first.prompts,'no forward page loaded');
  if(Number(process.env.TURNS||120)>=120){
    assert.ok(later.later && later.prompts<=2*first.prompts,'advanced past the next page');
  }
  let distance=0;
  for(const [i,count] of steps.entries()){
    if(!i)continue;
    const after=samples['travel'+count].visible;
    const shifts=samples['travel'+steps[i-1]].visible.flatMap(([id,source,top])=>{
      const row=after.find(([e,s])=>e===id&&s===source);
      return row?[top-row[2]]:[];
    }).sort((a,b)=>a-b);
    if(!shifts.length)throw Error('No overlapping rows at '+count);
    distance+=shifts[Math.floor(shifts.length/2)];
    console.log('Scroll travel',count,Number(distance.toFixed(2)),'requested',count*86);
    assert.ok(Math.abs(distance-count*86)<=2,'wheel travel drifted at '+count);
  }
}).catch(e=>{console.error(e);process.exitCode=1});
