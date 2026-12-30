// Drop real Core replies on a local, temporary transport. No product routes
// or workspace data are changed to simulate a disconnected device.
const fs=require("node:fs");
const path=require("node:path");
const http=require('node:http');
const assert=require('node:assert/strict');
const {once}=require('node:events');
const {withCore,through}=require('./core.cjs');
const {native}=require('./native.cjs');
const {electron}=require('./electron.cjs');
// Hold the actual responses until the preceding stage has painted.
async function startup(c){
  const directory=Promise.withResolvers(), board=Promise.withResolvers(), spaces=Promise.withResolvers();
  const details=Promise.withResolvers();
  let reopen=false;
  try{
    await through(c,async req=>{
      const url=new URL(req.url,c.env.CALA_URL);
      if(url.pathname==='/v1/workspace/v2')await directory.promise;
      if(url.pathname==='/v1/spaces' && reopen)await spaces.promise;
      if(url.pathname==='/v1/workspace/spaces/personal/snapshot')
        await (url.searchParams.has('initial')?board:details).promise;
      return false;
    },async ctx=>{
      await native(ctx,[
        'button=Checkout','expect=connected:false,done_cards:0','startup-projects','probe=board',
        'until=connected:true,board_initial:true,done_cards:2','startup-interactive',
        'tap=Checkout','until=scoped:true','tap=核对退款金额~·~已完成','until=session:true,status:completed',
        'expect=board_initial:true','probe=details',
        'until=board_initial:false,session:true','startup-live','probe=directory'
      ],step=>{
        if(step==='board')board.resolve();
        if(step==='details')details.resolve();
        if(step==='directory')directory.resolve();
      });
      reopen=true;
      await native(ctx,[
        'button=Checkout','expect=connected:false,done_cards:2','startup-preview','probe=spaces',
        'until=connected:true,done_cards:2','tap=Checkout','until=scoped:true','tap=核对退款金额~·~已完成','until=session:true'
      ],()=>spaces.resolve());
    });
  }finally{directory.resolve();board.resolve();details.resolve();spaces.resolve()}
}
async function offline(c){
  const picker=['picker','electron-picker'].includes(process.argv[2]);
  let fault=picker?'picker':'spaces',blocked=0,hold;
  let failStartup;
  const failed=new Set();
  const proxy=http.createServer((req,res)=>{
    const target=new URL(req.url,c.env.CALA_URL);
    const forward=http.request(target,{method:req.method,headers:req.headers},response=>{
      const send=()=>{res.writeHead(response.statusCode,response.headers);response.pipe(res)};
      const spaces=target.pathname==='/v1/spaces';
      const snapshot=target.pathname.endsWith('/snapshot');
      const name=target.pathname.split('/').at(-1);
      if(picker&&(((fault==='picker'||fault==='metadata')&&['agents','models','providers'].includes(name))||
        (fault==='picker'&&name==='installations'&&target.searchParams.has('executables_only'))||(fault==='models'&&name==='models'))){
        failed.add(name);
        response.resume();
        return response.on('end',()=>res.destroy());
      }
      if((fault==='spaces'&&spaces)||(fault==='board'&&snapshot)){
        response.resume();
        blocked++;
        if(fault==='spaces' && process.argv[2]!=='electron'){
          failStartup=()=>res.destroy();
          return;
        }
        return response.on('end',()=>res.destroy());
      }
      if(fault==='slow'&&spaces){hold=send;return}
      send();
    });
    forward.on('error',()=>res.destroy());
    req.pipe(forward);
  });
  proxy.listen(0,'127.0.0.1');
  await once(proxy,'listening');
  const context={...c,env:{...c.env,CALA_URL:'http://127.0.0.1:'+proxy.address().port}};
  try{
    if(process.argv[2]==='electron-picker'){
      await electron(context,async({open,page,one,shot})=>{
        await open();
        await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
        await one('[data-stage=SHIPPED] .board-task-link').click();
        await page.waitForTimeout(900);
        const show=()=>page.mouse.click(1078,822);
        await show();
        const panel=one('.combined-agent-panel');
        const retry=panel.getByRole('button',{name:'重试',exact:true}).first();
        await retry.waitFor();
        await shot('picker-failed');
        fault='metadata';
        await retry.click();
        await shot('picker-access');
        fault='models';
        await panel.getByText('重新加载权限',{exact:true}).click();
        await panel.getByText('重新加载 Provider',{exact:true}).click();
        await panel.locator('.agent-catalog-error').waitFor();
        await shot('picker-models-failed');
        fault='';
        await panel.locator('.agent-catalog-error button').click();
        await panel.locator('.agent-model-option').filter({hasText:'fixture-worker'}).first().click();
        await shot('picker-recovered');
        if(await panel.isVisible())await page.keyboard.press('Escape');
        await page.waitForTimeout(400);
        await show();
        const search=panel.locator('.agent-model-search input');
        await search.fill('zzzz-no-hit');
        await shot('picker-miss');
        await search.fill('fixture-worker');
        await search.press('ArrowDown');
        await search.press('Enter');
      });
      console.log('Failed loads',Array.from(failed).join(','));
      return;
    }
    if(picker){
      const steps=[
        'until=connected:true wait=840 wait=1100 click=65,354 wait=370 click=1150,302 wait=810 until=config_ready:true click=1078,822 wait=990 move=5,3',
        'picker-failed probe=installed wait=260 tap=重试 wait=640 picker-access probe=providers wait=210 tap=重新加载权限 wait=580',
        'tap=重新加载~Provider wait=680 move=5,3 picker-models-failed',
        'probe=restore wait=250 tap=重试 wait=530 tap=fixture-worker until=config_model:fixture-worker,config_saving:false',
        'move=5,3 wait=450 picker-recovered key=escape wait=340 click=1078,822 wait=700 text=zzzz-no-hit wait=360 picker-miss',
        'key=cmd-a text=fixture-worker wait=330 key=down key=enter wait=370 expect=config_model:fixture-worker,error:false'
      ];
      await native(context,steps.join(' ').split(' '),async step=>{
        if(step==='installed')fault='metadata';
        if(step==='providers')fault='models';
        if(step==='restore')fault='';
      });
      for(const name of ['agents','installations','models','providers'])assert.ok(failed.has(name),name+' interruption missing');
      console.log('Recovered provider, model, installation and permissions without reopening the selector.');
      return;
    }
    if(process.argv[2]==='electron'){
      await electron(context,async({page,one,shot})=>{
        await page.evaluate(()=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme','light')});
        await page.reload();
        const retry=one('.connection-retry');
        await retry.waitFor();
        await shot('connection-failed');
        await one('.connection-details summary').click();
        await shot('connection-detail');
        await one('.connection-details summary').click();
        fault='slow';
        await retry.click();
        await c.until(()=>!!hold);
        await shot('connection-retrying');
        fault='';
        hold();
        await one('.board-new-topic').waitFor();
        await shot('connection-restored');
        await page.mouse.click(65,354);
        await page.waitForTimeout(390);
        await page.mouse.click(1150,302);
        await page.waitForTimeout(690);
        await page.mouse.click(1130,755);
        await page.keyboard.insertText('断线草稿');
        fault='board';
        await one('.workspace-host-notice').waitFor({timeout:14000});
        await shot('connection-stale');
        fault='';
        await one('.workspace-host-notice').waitFor({state:'hidden',timeout:14000});
        assert.equal(await one('.session-compose textarea').inputValue(),'断线草稿');
        await shot('connection-current');
      });
    }else{
      const visited=[];
      const steps=[
        'button=前往或开始会话… expect=connecting:true,connected:false,sync_error:false window=state workspace-start probe=offline',
        'until=sync_error:true,connected:false wait=450 connection-failed tap=错误详情 wait=430 expect=connection_details:true connection-detail tap=错误详情 wait=230',
        'probe=delay tap=重新连接 move=4,2 wait=620 expect=connecting:true,connected:false connection-retrying probe=resume',
        'until=connected:true,sync_error:false wait=750 wait=1300 connection-restored click=65,354 wait=380 click=1150,302 wait=750 click=1130,755 text=断线草稿 wait=600 expect=draft:4 probe=lose',
        'until=sync_error:true wait=440 expect=connected:true,session:true,draft:4 connection-stale probe=recover',
        'until=sync_error:false wait=450 expect=connected:true,session:true,draft:4 connection-current',
        'probe=block wait=350 text=保留 until=draft_unsaved:true,draft:6 wait=320 draft-failed',
        'probe=unblock wait=350 tap=重试 until=draft_unsaved:false,draft:6 probe=check'
      ];
      await native(context,steps.join(' ').split(' '),async (step,pid,windowState)=>{
        visited.push(step);
        if(step==='offline'){
          if(process.platform==='darwin' && context.env.CALA_TEST_BACKGROUND!=='0'){
            assert.deepEqual(windowState,{active:false,visible:false});
          }
          await c.until(()=>!!failStartup);
          failStartup();
        }
        if(step==='delay')fault='slow';
        if(step==='resume'){fault='';assert.ok(hold);hold()}
        if(step==='lose')fault='board';
        if(step==='recover')fault='';
        const tmp=path.join(c.env.CALA_DATA_DIR,'desktop-'+pid+'.tmp');
        if(step==='block')fs.mkdirSync(tmp);
        if(step==='unblock')fs.rmdirSync(tmp);
        if(step==='check'){
          const prefs=JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
          assert.ok(Object.values(prefs.drafts).includes('断线草稿保留'));
        }
      });
      assert.deepEqual(visited,['offline','delay','resume','lose','recover','block','unblock','check']);
    }
    assert.ok(blocked>=2);
    console.log('Startup interruption, delayed retry and snapshot recovery verified.');
  }finally{proxy.close();proxy.closeAllConnections()}
}
withCore(process.argv[2]==='startup'?startup:offline).catch(e=>{console.error(e);process.exitCode=1});
