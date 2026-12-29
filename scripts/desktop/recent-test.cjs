const assert=require('node:assert/strict');
const {botSeed}=require('./bot-test.cjs');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');

async function recentSeed(c){
  const s=await c.api('snapshot');
  const topic=s.topics.find(t=>t.title.startsWith('排查重复'));
  await c.api('bot/watches',{topic:topic.id});
  await botSeed(c,'question');
  const ask=(await c.api('workspace/activity?tab=chat')).items.find(e=>e.kind==='ask');
  const form=ask.data.createSurface;
  const node=form.components.find(v=>v.action?.event?.name==='answer');
  const question=form.dataModel.question.interaction.questions[0];
  await c.api('bot/actions',{version:'1.0',action:{
    sourceComponentId:node.id,surfaceId:form.surfaceId,name:'answer',
    timestamp:new Date().toISOString(),context:{
      questionId:node.action.event.context.questionId,
      reply:{kind:'question',answers:[{question_id:question.id,option_ids:['预发布环境']}]}
    }
  }});
  const decisions=(await c.api('workspace/activity?tab=decisions&limit=3')).items;
  const watches=(await c.api('workspace/activity?tab=following&limit=3')).items;
  assert.equal(watches.length,1);
  assert.equal(watches[0].topic,topic.id);
  assert.equal(decisions.length,1);
  assert.equal(decisions[0].id,ask.id);
  return topic.title;
}
module.exports={recentSeed};
if(require.main===module)withCore(async c=>{
  const name=await recentSeed(c);
  const steps=[
    'wait=640 wait=1860 click=1355,30 until=bot_pane:Pulse,bot_questions:0 wait=750 click=1102,161',
    'until=bot_pane:Jobs,bot_watches:1,bot_decisions:1 wait=390 move=5,3 bot-recent',
    'click=1176,206 text=zz-no-hit wait=300 bot-recent-search key=cmd-a key=backspace wait=350',
    'tap='+name.replaceAll(' ','~')+' until=bot_detail:1,bot_watching:true wait=300 bot-follow',
    'tap=停止跟进 until=bot_watching:false wait=420 key=escape until=bot_detail:0,bot_watches:0,bot_decisions:1 bot-unfollow'
  ];
  await native(c,steps.join(' ').split(' '));
  assert.equal((await c.api('workspace/activity?tab=following&limit=3')).items.length,0);
  console.log('Follow and decision shown, filter cleared and unfollow confirmed in Core.');
}).catch(e=>{console.error(e);process.exitCode=1});
