const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {strict:assert} = require('node:assert');
async function review(c) {
  await native(c,'wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 click=1365,85 wait=600 wait=600 review expect=review:reply,dismissed:false click=1378,374 wait=600 wait=520 review-done expect=dismissed:true click=1391,374 wait=880 expect=dismissed:false'.split(' '));
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const item=board.tasks.find(t=>t.title==='核对退款金额');
  assert.equal(item.attention.kind,'reply');
  assert(!item.attention.dismissed);
}
async function links(c) {
  const bytes=Buffer.byteLength('  let count = 1;\n  println!("🦀");\n');
  await native(c,('wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 text=fixture-doc-links key=enter wait=1100 wait=760 link-answer click=1020,456 wait=550 wait=320 link-guide expect=tab:file,loaded:true,preview:true click=767,398 wait=630 wait=280 link-code expect=tab:file,tabs:2,loaded:true,preview:false,cursor:3,selection:'+bytes).split(' '));
}
async function hover(c){
  const {prepareStory}=require('./story-test.cjs');
  const {once}=require('node:events');
  const hits=[];
  const server=require('node:http').createServer((req,res)=>{
    hits.push(req.url);
    res.setHeader('Content-Type','text/html; charset=utf-8');
    res.end('<title>Checkout</title><h1>查看订单记录</h1>');
  }).listen(0,'127.0.0.1');
  await once(server,'listening');
  try {
    const order='/order/5?sort=updated';
    const url='http://127.0.0.1:'+server.address().port+order+'#top';
    await prepareStory(c,'核对网页 '+url);
    if(process.env.REFERENCE){
      await require('./electron.cjs').electron(c,async({open,page,one,shot})=>{
        await open();
        await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
        await one('[data-stage=SHIPPED] .board-task-link').click();
        await page.getByText('查看订单记录',{exact:true}).waitFor();
        await shot('hover-base');
        await page.getByText('查看订单记录',{exact:true}).hover();
        await one('.link-actions').waitFor();
        await shot('hover-actions',true);
        await page.getByText('审核文档',{exact:true}).hover();
        await one('.link-address').waitFor();
        await shot('hover-path',true);
        await page.mouse.move(1122,708);
        await one('.link-actions').waitFor({state:'hidden'});
        await page.getByText('查看订单记录',{exact:true}).hover();
        await one('.link-actions > button').click();
        await c.until(async()=>hits.includes(order));
        await page.waitForTimeout(610);
        await shot('hover-open');
      });
      return;
    }
    await native(c,('wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=720 move=5,3 wait=2040 wait=590 hover-base '+
        'move=1071,480 expect=link_preview:false until=link_preview:true wait=245 hover-actions '+
        'move=1162,563 wait=435 expect=link_preview:true key=escape wait=340 expect=link_preview:false,session:true '+
        'move=1131,480 wait=480 hover-path expect=link_preview:true move=1122,708 until=link_preview:false '+
        // Reflow the link completely outside its old bounds, then remove its
        // entire text view without sending a mouse move.
        'move=1131,480 until=link_preview:true resize=870,750 wait=480 hover-resize expect=link_preview:false '+
        'move=5,3 resize=1440,868 wait=680 reduce-motion=true move=1131,480 until=link_preview:true '+
        'key=cmd-w until=session:false wait=420 hover-board expect=link_preview:false '+
        'reduce-motion=false move=5,3 click=1150,302 until=session:true wait=710 '+
        'move=1015,480 until=link_preview:true wait=220 move=1129,566 wait=332 expect=link_preview:true click=1129,566 until=web_title:Checkout,web_error:false,tab:browser '+
        'move=5,3 wait=390 expect=link_preview:false hover-open key=cmd-w until=tabs:0,tab:null,session:true').split(' '));
    assert(hits.includes(order),'local webview should preserve the query and strip the fragment');
  }finally{
    server.close();server.closeAllConnections();
  }
}
(async()=>{
  for(const [key,test] of Object.entries({review,links,hover})){
    if(process.argv.length>2&&!process.argv.includes(key))continue;
    if(key==='links'||key==='hover')process.env.CALA_DESKTOP_BENCH='1';
    await withCore(test);
    console.log('PASS',key);
  }
})().catch(e=>{console.error(e);process.exitCode=1})
