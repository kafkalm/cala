// Exercise scroll anchoring, a long-range jump, closing and opening, and
// forward paging on the actual Core event history (same protocol as the benchmark).
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {longSession}=require('./performance.cjs');
process.env.CALA_DESKTOP_BENCH='1';
// Fail the first forward page, after the search has populated the first
// window. Retry must ask for the same cursor once and leave the reader there.
async function retry(ctx,electron,jump=false){
  const {id}=await longSession(ctx,64);
  const first=await ctx.api('events?task_id='+id+'&after=0');
  const tail=await ctx.api('events?task_id='+id+'&tail=true');
  const http=require('node:http');
  const requests=[];
  let armed=false;
  const server=http.createServer((req,res)=>{
    const url=new URL(req.url,ctx.env.CALA_URL);
    const after=Number(url.searchParams.get('after'));
    if(url.pathname.endsWith('/events')&&url.searchParams.get('task_id')===id&&
      (jump ? armed&&url.searchParams.get("tail")==="true" : after>=first.next_cursor&&after<tail.next_cursor)){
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
    }else if(jump){
      const samples=await native(c,[
        'wait=2150 click=65,354 wait=480 click=1150,302 until=answered_turn:true wait=740',
        'anchor=end spot=end scroll=5 wait=450 until=away:true tap=回到最新 wait=650 until=away:false anchor=end spot=followed',
        'key=cmd-f wait=260 text=001 until=hit:true,later:true wait=380 key=escape wait=540',
        'until=away:true spot=target probe=offline tap=回到最新 until=jump_failed:true,jumping:false,later:true',
        'spot=retained jump-error tap=重试 until=later:false,jumping:false,jump_failed:false wait=600',
        'until=away:false spot=latest jump-end'
      ].join(' ').split(' '),name=>{if(name==='offline')armed=true});
      assert.equal(samples.followed.visible.at(-1)[0],samples.end.visible.at(-1)[0],'same last message');
      assert.deepEqual(samples.retained.anchor,samples.target.anchor,'failed jump must keep the reading anchor');
      assert.equal(samples.latest.anchor[2],true,'jump resumes tail following');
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
    console.log(jump?'PASS jump retry preserves position and follows new replies':'PASS retry the same page once');
  }finally{server.close();server.closeAllConnections()}
}
// A completed turn can occupy more than one API page but only one visible row.
async function collapsed(ctx){
  const {id}=await longSession(ctx,4);
  const board=await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const peer=board.topics.find(t=>t.title==='对比终端布局方案').races[0].roots[2];
  async function reply(task,prompt){
    await ctx.api('tasks/'+task+'/reply',{prompt,expected_idle:true});
    await ctx.until(async()=>(await ctx.api('tasks/'+task)).status==='completed');
  }
  for(let i=1;i<=4;i++)await reply(peer,'核对退款记录 #'+i);
  for(const task of [peer,id])await reply(task,'逐项复核退款日志');
  for(const [pane,open] of [
    ['session','click=65,354 wait=550 click=1150,302'],
    ['race','click=814,273 move=5,3 wait=720 click=789,502 until=comparison:true,entry:2']
  ]){
    const {start,moved}=await native(ctx,[
      'until=connected:true,done_cards:2 wait=950',open,
      'until=turns:6 wait=530 anchor=end spot=start collapsed-'+pane,
      'scroll=1,1180,436,12 wait=330 spot=moved'
    ].join(' ').split(' '));
    assert.ok(start.visible.length>1,pane+' only showed the final reply');
    const [event,,y]=start.visible.at(-1);
    assert.equal(moved.visible.at(-1)[0],event);
    assert.equal(moved.visible.at(-1)[2]-y,12,pane+' jumped on first scroll');
  }
}

// A background Markdown parse must not briefly show the preceding turn.
async function firstPaint(ctx){
  const {id}=await longSession(ctx,3);
  await ctx.api('tasks/'+id+'/reply',{prompt:'分析所有明细',expected_idle:true});
  await ctx.until(async()=> (await ctx.api('tasks/'+id)).status==='completed');
  const frames=Array.from({length:24},(_,i)=>['spot=open'+i,'wait=16']).flat();
  const samples=await native(ctx,['until=connected:true,done_cards:2','wait=550',
    'click=65,354','wait=400','click=1150,302',...frames,'until=task_id:'+id,'wait=350','spot=done']);
  const last=samples.done.visible;
  assert.equal(last.length,1);
  assert.ok(last[0][2]<0,'final reply must be taller than the viewport');
  const visible=Object.values(samples).filter(s=>s!==samples.done && s.visible?.length);
  assert.ok(visible.length,'no visible message sampled on opening');
  for(const frame of visible)assert.deepEqual(frame.visible,last,'first visible rows moved');
}

async function streaming(ctx){
  const {id}=await longSession(ctx,3);
  const text=Array.from({length:45},(_,i)=>'流水 '+String(i).padStart(2,'0')+' 已核对，金额一致。').join('\n\n');
  const {append,finish,done}=await native(ctx,[
    'until=connected:true,done_cards:2 wait=550 click=65,354 wait=620 click=1150,302 until=session:true wait=650',
    'probe=send until=answer_bytes:'+Buffer.byteLength(text)+' wait=500 scroll=3 wait=330 probe=append',
    'until=answer_bytes:'+Buffer.byteLength(text+'\n\n已完成。')+' wait=450 probe=finish',
    'until=status:completed wait=650 spot=done'
  ].join(' ').split(' '),name=>{
    if(name==='send')return ctx.api('tasks/'+id+'/reply',{prompt:'分批核对流水',expected_idle:true});
    require('node:fs').writeFileSync(ctx.env.CALA_DATA_DIR+'/'+name,'');
  });
  assert.ok(append.anchor[1]>500&&!append.anchor[2]);
  assert.deepEqual(finish.anchor,append.anchor,'text appended above the reader');
  assert.equal(done.anchor[1],append.anchor[1],'completion moved the reader');
}

withCore(async ctx=>{
  if(process.argv[2]==='first')return firstPaint(ctx);
  if(process.argv[2]==='collapsed')return collapsed(ctx);
  if(process.argv[2]==='streaming')return streaming(ctx);
  if(process.argv[2]==='latest')return retry(ctx,false,true);
  if(['retry','electron-retry'].includes(process.argv[2]))return retry(ctx,process.argv[2]==='electron-retry');
  const {id}=await longSession(ctx,Number(process.env.TURNS||120));
  // Only read sessions restore their saved position. An inactive capture
  // window cannot acknowledge the latest completion on its own.
  const task=(await ctx.api('snapshot')).tasks.find(t=>t.id===id);
  if(task.unread_event)await ctx.api('tasks/read',{[id]:task.unread_event});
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
