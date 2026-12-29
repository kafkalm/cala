// Match the native creation checks using the same disposable Core and branches.
const assert = require('node:assert/strict');
const {first,second,delayedCreation} = require('./creation-test.cjs');
const snapshot = ctx => ctx.api('workspace/spaces/personal/snapshot?cards=true');

async function checkoutForm({page,click,tap}) {
  await click('.board-new-topic');
  await page.waitForTimeout(390);
  await tap(850,300);
  await page.waitForTimeout(280);
  await tap(810,436);
  await page.waitForTimeout(500);
}

async function formTwenty(c) {
  const {page,click,one,shot}=c;
  await checkoutForm(c);
  await one('.topic-intent').fill('保存草稿');
  await page.getByRole('dialog').getByRole('button',{name:'协作',exact:true}).click();
  await click('.race-toggle [role=switch]');
  await one('.race-teams').waitFor();
  for(let i=2;i<20;i++){
    await click('.race-add');
    await page.locator('.race-entry').nth(i).waitFor({state:'attached'});
  }
  assert.equal(await page.locator('.race-entry .combined-agent-trigger').count(),40);
  await shot('topic-twenty');
  await click('.race-remove');
  await page.waitForFunction(()=>document.querySelectorAll('.race-entry').length===19);
  assert.equal(await page.locator('.race-entry .combined-agent-trigger:focus').count(),1);
  await page.keyboard.press('Enter');
  await one('.agent-model-search input').waitFor();
  await shot('topic-focus-after-removal');
  await c.esc();
  await click('.race-add');
  await page.locator('.race-entry').nth(19).waitFor({state:'attached'});
  await c.esc();
  await click('.board-new-topic');
  assert.equal(await one('.topic-intent').inputValue(),'');
  assert.equal(await page.locator('.race-entry').count(),0);
  await shot('topic-restore');
}

async function selectTopicOptions(c) {
  const {page,one,click}=c;
  await checkoutForm(c);
  await click('.branch-trigger');
  await one('.branch-search input').fill('origin');
  await page.waitForTimeout(350);
  await page.keyboard.press('Enter');
  await one('.branch-picker').waitFor({state:'hidden'});
  await click('.combined-agent-trigger');
  await page.locator('.agent-model-option').filter({hasText:'fixture-lead'}).click();
  await page.getByText('高',{exact:true}).first().click();
  if(await one('.agent-model-search').isVisible())await page.keyboard.press('Escape');
}

async function topicRetry(c) {
  const {page,ctx,shot,one,click}=c;
  const {upload,create,file,verifyCreated}=ctx.gate;
  await selectTopicOptions(c);
  await one('.topic-intent').fill('🦀中文');
  await one('.topic-compose-field input[type=file]').setInputFiles(file);
  await one('.creation-attachment').waitFor();
  await shot('topic-ready');
  const submit=one('.form-submit');
  await submit.click();
  await page.waitForFunction(()=>document.querySelector('.form-submit')?.textContent.includes('上传附件'));
  await shot('topic-uploading');
  upload.resolve();
  await page.waitForFunction(()=>document.querySelector('.form-submit')?.textContent.includes('创建中'));
  await shot('topic-creating');
  create.resolve();
  assert.equal(await one('footer [role=alert]').textContent(),'连接失败');
  await verifyCreated();
  await shot('topic-failed');
  // Retry in place. GPUI additionally reuses its idempotency receipt
  // if the application is interrupted before the user can retry.
  await submit.click();
  await one('.session-compose').waitFor();
  await shot('topic-created');
}

module.exports={formTwenty:{run:formTwenty},topicRetry:{wrap:delayedCreation,run:topicRetry},
  formPairs:{
    async run({page,ctx,tap,shot}) {
      const from=(await snapshot(ctx)).tasks.find(t=>t.title==='恢复流程');
      for(const [x,y] of [[1357,205],[686,330],[710,398],[938,516]]){
        await tap(x,y);
        await page.waitForTimeout(465);
      }
      const prompts=page.locator('.branch-prompt');
      await prompts.nth(0).fill(first);
      assert.ok(await page.locator('.form-submit').isDisabled());
      await prompts.nth(1).fill(second);
      await shot('topic-pairs');
      await page.locator('.form-submit').click();
      await page.locator('.form-submit').waitFor({state:'hidden'});
      const round=(await snapshot(ctx)).topics.find(t=>t.id===from.topic_id).races.at(-1);
      const tasks=await Promise.all(round.roots.map(id=>ctx.api('tasks/'+id)));
      assert.deepEqual(tasks.map(t=>t.prompt),[first,second]);
      assert.ok(tasks.every(t=>t.fork_from===from.id));
      await page.waitForTimeout(1150);
      await shot('topic-fork-result');
    }
  }
};
