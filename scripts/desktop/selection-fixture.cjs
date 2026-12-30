// Mouse positions and Chromium plain text in a 1440 x 868 session.
// Keep exact tabs, indentation, blank lines and the direction of the drag.
const assert=require('node:assert/strict');
const heading='支付结果\n根据 订单回调，还需要确认两种状态。';
const table='状态\t金额\t回调\n成功\t120\t已收到\n撤销\t0\t无需';
const summary=heading+'\n\n'+table;
const body='    order.amount == 120 && order.received';
const code=summary+'\nfn approve(order: &Order) -> bool {\n'+body+'\n}';
const blocks=code+'\n验收项\n\n回调已去重\n金额已核对';
const items='两笔已入账\n一笔待复核';
const middle='第二段第一行\n下一行，含链接。\n\n'+items;
const list=items+'\n收到回调\n\n    const key = 1;\n\n    const other = 2;\n结果已保存。';
const start='核对 订单，保留 ID。\n\n';
const paragraphs=start+middle+list.slice(items.length);
const cases={
  blocks:{prompt:'整理返回值',steps:[
    ['992,269,1261,305',heading],
    ['992,269,1375,431',summary],
    ['992,269,1019,565',code],
    ['992,269,1113,676',blocks,'selection-span'],
    ['1375,431,992,269',summary],
    ['992,349,1375,431',table],
    ['1004,518,1291,545','fn approve(order: &Order) -> bool {\n    order.amount == 120 && order.re'],
    ['1006,540,1348,543',body],
    ['1004,540,1019,565',body+'\n}'],
  ]},
  paragraphs:{prompt:'复核跨段复制',steps:[
    ['992,296,1163,679','结论\n'+paragraphs,'selection-paragraphs'],
    ['992,332,1160,677',paragraphs],
    ['992,367,1107,462',middle],
    ['992,431,1160,677',list],
    ['1004,574,1181,617','    const key = 1;\n'],
    ['992,296,1107,462','结论\n'+start+middle],
    ['1107,462,992,296','结论\n'+start+middle],
    ['1003,580,1160,581','    const key = 1;'],
    ['1003,580,1160,604','    const key = 1;\n'],
    ['1003,580,1222,623','    const key = 1;\n\n    const other = 2;'],
  ]},
};
function actions(name){
  return cases[name].steps.flatMap(([points,text,shot])=>[
    'drag='+points,'wait=220','selection-json='+JSON.stringify(text),...(shot?[shot]:[]),'click=1298,308','wait=140'
  ]);
}
async function electron({page,shot},name){
  for(const [points,text,scene] of cases[name].steps){
    const [x,y,X,Y]=points.split(',').map(Number);
    await page.mouse.move(x,y);
    await page.mouse.down();
    await page.mouse.move(X,Y,{steps:13});
    await page.mouse.up();
    await page.waitForTimeout(230);
    assert.equal(await page.evaluate(()=>getSelection().toString()),text,points);
    if(scene)await shot(scene);
    await page.mouse.click(1298,308);
    await page.waitForTimeout(145);
  }
}
module.exports={cases,actions,electron,blocks,table,body};
