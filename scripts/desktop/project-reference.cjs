const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

// Same OS boundary as smoke_card_extensions.cjs. Pass a real directory to
// Electron's main process. This does not verify the macOS picker itself.
async function choose({ctx,app,page}, selector, folder) {
  assert.ok(fs.realpathSync(folder).startsWith(fs.realpathSync(ctx.dir)+path.sep));
  await app.evaluate(({dialog},folder)=>{
    const show=dialog.showOpenDialog;
    dialog.showOpenDialog=async (_,options)=>{
      dialog.showOpenDialog=show;
      if(!options.properties.includes('openDirectory'))throw Error('Not a directory dialog');
      return {canceled:false,filePaths:[folder]};
    };
  },folder);
  await page.locator(selector).first().click();
  const selected=page.locator('.directory-row .truncate, .extension-install .extension-file').first();
  await page.waitForFunction(name=>[...document.querySelectorAll('.directory-row .truncate, .extension-install .extension-file')].some(el=>el.title.endsWith('/'+name)),path.basename(folder),{timeout:6600});
  assert.equal(fs.realpathSync(await selected.getAttribute('title')), fs.realpathSync(folder));
  console.log('Test-supplied directory received by real Electron form');
}

const projects = async ctx => (await ctx.api('workspace/spaces/personal/snapshot?cards=true')).projects;
async function local(d) {
  const {page,ctx,pick,shot} = d;
  const dir = path.join(ctx.dir,'工作区');
  fs.mkdirSync(dir);
  await page.locator('.new-project-pill').click();
  await choose(d,'.directory-change',dir);
  const name = page.locator('#new-project-name');
  await name.fill('本地工具');
  await shot('new-project-local');
  await pick('从 URL 克隆');
  const input=page.locator('#project-url');
  await input.fill('invalid.git');
  await input.press('Enter');
  await page.locator('.project-editor [role=alert]').first().waitFor();
  await shot('clone-invalid');
  await page.locator('.project-source button').first().click();
  assert.equal(await name.inputValue(),'本地工具');
  await name.press('Enter');
  await name.waitFor({state:'hidden'});
  await shot('local-created');
  const rows=(await projects(ctx)).filter(p=>p.name==='本地工具');
  assert.equal(rows.length,1);
  assert.equal(fs.realpathSync(rows[0].workdir),fs.realpathSync(dir));
}
async function clone(d){
  const {page,ctx,shot,pick,esc} = d;
  const {withSlowRepository} = require('./navigation-test.cjs');
  await withSlowRepository(ctx,async (url,parent)=>{
    for(const retry of [false,true]){
      await page.locator('.new-project-pill').click();
      await pick('从 URL 克隆');
      const input = page.locator('#project-url');
      await input.fill(url);
      await choose(d,'.directory-change',parent);
      assert.equal(await page.locator('#new-project-name').inputValue(),'slow');
      await input.press('Enter');
      if(retry){
        await page.locator('#project-path-error').waitFor();
        assert.equal(await input.inputValue(),url);
        await shot('clone-exists');
      }else{
        await page.waitForTimeout(1100);
        await esc();
        assert.ok(await input.isVisible());
        await shot('cloning');
        await input.waitFor({state:'hidden',timeout:45000});
        await shot('cloned',false,1080);
      }
      const files=(await projects(ctx)).filter(p=>p.name==='slow');
      assert.equal(files.length,1);
      assert.equal(fs.realpathSync(files[0].workdir),fs.realpathSync(path.join(parent,'slow')));
      assert.equal(fs.readFileSync(path.join(parent,'slow','README.md'),'utf8'),'本地克隆\n');
    }
  });
}
async function install(d){
  const {ctx,page,shot}=d;
  const {bundle,manifest}=require('./workspace-test.cjs').extensionBundle(ctx);
  const modal=page.locator('.extension-install');
  await modal.locator('[role=tab]').last().click();
  await choose(d,'.extension-file',bundle);
  await modal.getByText(manifest.name,{exact:true}).first().waitFor();
  const read=async()=>(await ctx.api('card-extensions/defaults')).find(r=>r.id===manifest.id);
  assert.equal(await read(),undefined);
  await shot('extension-inspect');
  await modal.locator('footer button').last().click();
  await modal.waitFor({state:'hidden'});
  await shot('extension-installed');
  assert.equal((await read()).enabled,false);
}
module.exports={choose,local,clone,install};
