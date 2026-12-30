// Launch both renderers against the same Core preparation routines.
const {seedUnread}=require('./monitor-test.cjs');
const {seedTitles}=require('./search-test.cjs');
const {add}=require('./archive-test.cjs');
const {longSession}=require('./performance.cjs');
const snapshot=c=>c.api('workspace/spaces/personal/snapshot?cards=true');

async function search(page,query) {
  await page.keyboard.press('Meta+k');
  const input=page.locator('.goto-command input');
  await input.waitFor();
  await input.fill(query);
  await page.waitForTimeout(530);
  return input;
}
async function request({page,click},project) {
  await page.locator('.project-name').filter({hasText:new RegExp('^'+project+'$')}).first().click();
  await page.waitForTimeout(490);
  await click('[data-stage=HITL] .execution-attention');
  await page.waitForTimeout(750);
}
const field=page=>page.locator('.session-request input[type=text]');

function longHistory(reduced=false){
  return {
    env:{CALA_DESKTOP_BENCH:'1'},
    seed:c=>longSession(c,Number(process.env.TURNS||120)),
    async run({page,checkout,click,shot}) {
      if(reduced)await page.emulateMedia({reducedMotion:'reduce'});
      await checkout();
      const wheel=async n=>{
        await page.mouse.move(1180,436);
        for(let i=0;i<Math.abs(n);i++)await page.mouse.wheel(0,Math.sign(n)*86);
        await page.waitForTimeout(670);
      };
      await wheel(-58);
      await wheel(58);
      await page.keyboard.press('Meta+f');
      await page.locator('.session-find input').fill('001');
      await page.locator('.session-find-current').first().waitFor();
      if(!reduced)await shot('long-target');
      else await page.waitForTimeout(650);
      await page.keyboard.press('Escape');
      await page.waitForTimeout(480);
      const anchor=()=>page.locator('.session-scroll').first().evaluate(el=>el.scrollTop);
      const before=await anchor();
      await click('.session-toolbar .session-back');
      await page.waitForTimeout(470);
      await click('[data-stage=SHIPPED] .board-task-link');
      await page.waitForTimeout(940);
      const prompts=()=>page.locator('.turn-navigator button').count();
      const initialPrompts=await prompts();
      const start=await anchor();
      if(process.env.CALA_TRACE_WHEEL){
        await page.evaluate(()=>{
          const pane=document.querySelector('.session-scroll'), trace=window.testWheelTrace=[];
          let wheel=0,actual=pane.scrollTop;
          pane.addEventListener('wheel',e=>{wheel+=e.deltaY},{passive:true});
          pane.addEventListener('scroll',()=>{
            const top=pane.scrollTop;
            trace.push([wheel,top,top-actual,pane.scrollHeight,document.querySelectorAll('.turn-navigator button').length]);
            actual=top;
          },{passive:true});
        });
      }
      console.log('Restored scroll at',start,'from',before);
      if(!reduced)await shot('long-restored');
      await wheel(8);
      console.log('Scroll travel',8,await anchor()-start,'requested',8*86);
      if(!reduced)await shot('long-code');
      await wheel(35);
      console.log('Scroll travel',43,await anchor()-start,'requested',43*86);
      console.log('Prompts on restore and after scroll',initialPrompts,await prompts());
      if(process.env.CALA_TRACE_WHEEL)console.log('Wheel trace',JSON.stringify(await page.evaluate(()=>window.testWheelTrace)));
      if(reduced)return shot('long-reduced');
      await shot('long-later');
      await page.keyboard.press('Meta+f');
      await page.locator('.session-find input').fill('018');
      await page.waitForFunction(()=>document.querySelector('.session-find-current')?.closest('p')?.textContent.includes('订单 018'),null,{timeout:4200});
      await shot('long-checkpoint');
    }
  };
}

module.exports={
  noticeSeen:{
    seed:seedUnread,
    async run({ctx,click,tap,shot}) {
      await click('.notification-trigger');
      await shot('notice-unread');
      await tap(1260,430);
      await ctx.until(async()=>!(await snapshot(ctx)).tasks.some(t=>t.unread_event));
      await shot('notice-read');
    }
  },
  archiveKeys:{
    seed:ctx=>add(ctx,Array.from({length:65},(_,i)=>'已归档条目'+String(i+1).padStart(3,'0'))),
    async run({page,shot,click,pick}) {
      const key=k=>page.keyboard.press(k);
      await click('.board-overflow-trigger');
      await pick('已归档');
      await click('.archive-search input');
      for(let i=0;i<3;i++)await key('Tab');
      const before=await page.locator('.archive-restore:focus').evaluate(el=>[
        el.closest('[data-index]').dataset.index,el.getAttribute('aria-label')
      ]);
      await key('Enter');
      await page.waitForFunction(([index,label])=>{
        const next=document.querySelector('.archive-restore:focus');
        return next?.closest('[data-index]')?.dataset.index===index && next.getAttribute('aria-label')!==label;
      },before,{timeout:4000});
      await shot('archive-keyboard');
      await page.mouse.move(690,473);
      await page.mouse.wheel(0,3784);
      await page.waitForTimeout(920);
      await key('End');
      await page.waitForTimeout(520);
      const last=page.locator('[data-index="63"] .archive-restore');
      await last.waitFor();
      // Chromium End scrolls the container but leaves keyboard focus on
      // the previous button. Reach the final visible restore control.
      await last.focus();
      await shot('archive-last');
      await key('Enter');
      await shot('archive-next');
    }
  },
  goList:{
    seed:seedTitles,
    async run({page,shot}) {
      const input=await search(page,'定位分组');
      await input.press('ArrowUp');
      await shot('go-last');
    }
  },
  goQuick:{
    async run({ctx,page,shot}) {
      const input=await search(page,'中文快捷创建');
      await input.press('Enter');
      await page.waitForTimeout(410);
      await page.keyboard.press('End');
      await page.keyboard.press('Enter');
      await page.waitForTimeout(560);
      await page.keyboard.press('Enter');
      await ctx.until(async()=> (await snapshot(ctx)).topics.some(t=>t.title.includes('中文快捷创建')));
      await page.locator('.session-scroll').last().getByText('Fixture completed',{exact:true}).first().waitFor();
      await page.waitForTimeout(440);
      await shot('go-quick');
    }
  },
  goRepeated:{
    env:{CALA_DESKTOP_BENCH:'1'},
    seed:ctx=>require('./story-test.cjs').prepareStory(ctx,'按序检查入账流水'),
    async run({page,checkout,shot}) {
      await checkout();
      await page.keyboard.press('Meta+f');
      await page.waitForTimeout(390);
      await page.locator('.session-find input').fill('等待复核',{timeout:3000});
      await page.waitForTimeout(940);
      for(const [name,line,key] of [['first',10],['mid',27,'Enter'],['last',46,'Enter'],['wrap',10,'Enter'],['back',46,'Shift+Enter']]){
        if(key)await page.keyboard.press(key);
        await page.waitForFunction(n=>document.querySelector('.session-find-current')?.closest('p')?.textContent.includes('流水 '+n),line,{timeout:4200});
        await shot('go-repeat-'+name);
      }
    }
  },
  retryPage:{command:['history-test.cjs','electron-retry']},
  longHistory:longHistory(),
  longReduced:longHistory(true),
  goMessage:{
    env:{CALA_DESKTOP_BENCH:'1'},
    seed:c=>longSession(c,Number(process.env.TURNS||120)),
    async run({page,shot}) {
      const input=await search(page,'退款');
      await input.fill('不存在');
      await page.waitForTimeout(170);
      await input.fill('001');
      await shot('go-message');
      await input.press('ArrowUp');
      await input.press('Enter');
      await page.waitForTimeout(1090);
      await shot('go-match');
      await page.keyboard.press('Meta+f');
      await shot('go-refind');
    }
  },
  requestBack:{
    async run(base) {
      await request(base,'Checkout');
      await field(base.page).fill('请暂停');
      await base.tap(998,86);
      await base.page.waitForTimeout(550);
      await base.click('[data-stage=HITL] .execution-attention');
      await field(base.page).waitFor();
      await base.shot('request-return');
    }
  },
  requestExpired:{
    async run(base) {
      const {ctx,page,tap,shot}=base;
      const item=(await snapshot(ctx)).requests.find(r=>r.interaction.kind==='question');
      await request(base,'Checkout');
      await field(page).fill('不应发送');
      // The isolated test Core interrupts its own pending question.
      await ctx.api('tasks/'+item.task_id+'/interrupt',{});
      await field(page).waitFor({state:'hidden'});
      await shot('request-expired');
      await tap(998,86);
      await shot('interrupted-board');
    }
  },
  approvalKey:{
    async run(base) {
      await request(base,'Cala');
      const decline=base.page.getByText('拒绝',{exact:true}).first();
      await base.page.keyboard.press('Tab');
      await decline.focus();
      await base.shot('approval-decline');
    }
  }
};
