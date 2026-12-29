const assert=require('node:assert/strict');
const board=ctx=>ctx.api('workspace/spaces/personal/snapshot?cards=true');
const session=async (ctx,title)=>(await board(ctx)).tasks.find(t=>t.title===title);

async function behind({page,checkout,shot,ctx}) {
  const topic=(await board(ctx)).topics.find(t=>t.title.startsWith('排查重复'));
  await checkout();
  await shot('board-behind');
  const changed='同步到账单核对';
  for(const [previous,title,name] of [[topic.title,changed,'updated'],[changed,topic.title,'restored']]){
    await ctx.api('topics/'+topic.id,{previous,title,project_id:topic.project_id},'PATCH');
    await page.locator('.execution-card').filter({hasText:title}).first().waitFor({timeout:12000});
    await page.locator('.session-back').first().waitFor();
    await shot('board-'+name);
  }
}

async function sourcePages({page,ctx,pick,shot,tap,open}) {
  const t=(await board(ctx)).topics.find(t=>t.title.includes('局域网'));
  for(let i=0;i<25;i++)await ctx.api('topics/'+t.id+'/sources',{url:'https://example.invalid/report/'+i});
  await open();
  await page.waitForTimeout(490);
  await tap(612,204);
  await pick('关联来源');
  const rows=page.locator('.topic-source-entry');
  await rows.nth(19).waitFor();
  assert.equal(await rows.count(),20);
  await shot('source-page');
  await page.mouse.move(738,552);
  for(let i=0;i<28;i++) {
    await page.mouse.wheel(0,86);
    await page.waitForTimeout(18);
  }
  await rows.nth(24).waitFor();
  assert.equal(await rows.count(),25);
  await shot('source-more');
}

async function dragTask({page,ctx,shot}) {
  const title='核对退款金额';
  const item=await session(ctx,title);
  assert.ok(item.completed_event);
  await shot('git-drag-start');
  const task='button[draggable=true][data-board-task="'+item.id+'"]';
  for(const [stage,status,name] of [['HITL','needs_you','drag'],['SHIPPED','done','back']]) {
    const link=page.locator(task).first();
    const lane=page.locator('[data-stage='+stage+']');
    const reduced = stage==='SHIPPED';
    await page.emulateMedia({reducedMotion:reduced?'reduce':'no-preference'});
    await link.dragTo(lane,{targetPosition:{x:120,y:544}});
    await lane.locator(task).first().waitFor();
    const badge=page.locator('[data-stage=HITL] .stage-count');
    await shot(reduced?'count-reduced':'count-rise',false,95,'allow');
    assert.equal(await badge.textContent(),reduced?'2':'3');
    assert.equal(await badge.evaluate(el=>getComputedStyle(el.firstElementChild).animationName),
      reduced?'none':'digit-roll-in');
    await ctx.until(async()=>{
      const snapshot=await board(ctx);
      const task=snapshot.tasks.find(t=>t.id===item.id);
      const topic=snapshot.topics.find(t=>t.id===task.topic_id);
      return task.attention.kind==='reply' && !!task.attention.dismissed===(stage==='SHIPPED') && topic.status===status;
    });
    await shot('git-'+name,false,1100);
  }
}

async function titleTip({page,shot}){
  const {sessionTitle}=require('./topic-test.cjs');
  const card=page.locator('.execution-card').filter({hasText:sessionTitle}).first();
  await card.locator('.board-task-link').first().click();
  const label=page.locator('.session-title-text');
  const tip=page.locator('.session-title-tip');
  await label.waitFor();
  await shot('title-clipped');
  assert.equal(await label.textContent(),sessionTitle);
  await label.hover();
  await tip.waitFor();
  assert.equal(await tip.textContent(),sessionTitle);
  await shot('title-tip',true,480);
  await page.locator('.session-expand').click();
  await page.waitForTimeout(710);
  await label.hover();
  await shot('title-full',true,890);
  assert.equal(await label.getAttribute('data-clipped'),null);
  assert.equal(await tip.count(),0);
}
module.exports={titleTip:{run:titleTip,seed:require('./topic-test.cjs').titleSeed},behind:{run:behind},sourcePages:{run:sourcePages},dragTask:{run:dragTask}};
