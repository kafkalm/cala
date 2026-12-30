// Render the real composer with a provider ID the UI has never seen.
const { chromium } = require(require.resolve('playwright-core', { paths: [__dirname + '/../crates/cala-core/browser'] }));
const { build } = require('../desktop/node_modules/esbuild');
const assetBuild = require('../desktop/asset-build.cjs');
const { mkdtempSync, writeFileSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const assert = require('node:assert/strict');

async function check(page, file) {
  await page.goto(file);
  await page.locator('.combined-agent-trigger').click();
  const toggle = page.getByRole('switch', {name:'Account fallback'});
  await toggle.check();
  assert.deepEqual(await page.evaluate(() => window.saved), {id:'test-task', account:null, auto_switch:true});
  await page.evaluate(() => { window.supported = false; });
  await toggle.waitFor({state:'detached'});
}

async function main() {
  const dir = mkdtempSync(path.join(tmpdir(), 'cala-fallback-'));
  let browser;
  try {
    const file = path.join(dir, 'fixture.html');
    await build({...assetBuild,stdin:{resolveDir:path.resolve(__dirname,'../desktop'),loader:'tsx',contents:`
      import React from 'react';
      import {createRoot} from 'react-dom/client';
      import {SessionConfiguration} from './src/shared/session/SessionConfiguration';
      import {useAgentAccess} from './src/shared/topics/AgentPicker';
      window.supported=true;
      const selected={agent:'pi',provider_id:'new-provider',permission_mode:'full_access',model:null};
      const api=async(op,args)=>{
        switch(op){
          case 'agentInstallations':return {agents:[{id:'pi',installed:true}]};
          case 'agents':return {agents:[{id:'pi',defaults:{permission_mode:'full_access'},capabilities:{permission_modes:['full_access'],model_catalog:false}}]};
          case 'providers':return {providers:[{id:'new-provider',name:'New provider'}]};
          case 'sessionConfig':return {selected,can_update:true,account_fallback:window.supported};
          case 'setTaskAccount':window.saved=args;return {};
          default:throw Error(op);
        }
      };
      function Composer(){
        const options=useAgentAccess(api,'');
        const [saving,setSaving]=React.useState();
        return <SessionConfiguration id="test-task" api={api} options={options} autoSwitch={false} visible
          sending={false} saving={saving} setSaving={setSaving}/>;
      }
      createRoot(document.querySelector('main')).render(<Composer/>);
    `},bundle:true,outfile:path.join(dir,'bundle.js')});
    const materials = pathToFileURL(path.join(__dirname, '../desktop/src/materials.css'));
    writeFileSync(file,`<!doctype html><script>localStorage.setItem('cala.workspace.locale','en')</script><link rel="stylesheet" href="${materials}"><div class="workspace-app"><main class="session-compose"></main></div><script src="bundle.js"></script>`);
    const url = pathToFileURL(file).href;
    browser = await chromium.launch(process.env.CHROME_BIN ? {executablePath:process.env.CHROME_BIN} : {channel:"chrome"});
    await check(await browser.newPage(),url);
    console.log('PASS: shared composer shows, updates and hides fallback by connection capability');
  } finally {
    await browser?.close(); rmSync(dir,{recursive:true,force:true});
  }
}
main().catch(error=>{console.error(error);process.exitCode=1});
