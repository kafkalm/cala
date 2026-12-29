// Exercise the reports via file:// without a development server.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL, fileURLToPath} = require('node:url');
const {chromium} = require('../../crates/cala-core/browser/node_modules/playwright-core');

(async function () {
  const dir = path.resolve(process.argv[2] || 'docs/desktop-gpui');
  const data = JSON.parse(fs.readFileSync(path.join(dir, 'ui-data.json')));
  const perf = JSON.parse(fs.readFileSync(path.join(dir, 'performance-data.json')));
  const capacity = perf.measurements.capacity;
  const cases = [...data.scenes, ...(data.linux?.scenes ?? [])];
  const keys = new Set(cases.map(s => s.name));
  assert.equal(keys.size, cases.length);
  const home = pathToFileURL(path.join(dir, 'index.html')).href;
  const browser = await chromium.launch(process.env.CALA_CHROMIUM_BIN
    ? {executablePath:process.env.CALA_CHROMIUM_BIN} : {channel:'chrome'});
  try {
    for (const width of [1440, 768, 320]) {
      const page = await browser.newPage({offline:true, viewport:{width,height:868},
        colorScheme:width===768?'dark':'light'});
      page.setDefaultTimeout(5000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('request', req => {
        if (!req.url().startsWith('file:') && !req.url().startsWith('data:image/webp;')) errors.push('external resource');
      });
      async function checkLayout(name) {
        const body = await page.evaluate(() => ({
          width:document.documentElement.scrollWidth,
          missing:[...document.images].filter(i=>!i.naturalWidth).map(i=>i.alt)
        }));
        assert.equal(body.width, width, name);
        assert.deepEqual(body.missing, [], name);
        if(process.env.REPORT_SHOTS)
          await page.screenshot({path:path.join(process.env.REPORT_SHOTS, name+'-'+width+'.png')});
      }
      await page.goto(home);
      await checkLayout('overview');
      if (fs.existsSync(path.join(dir,'transition.html'))) {
        const current = JSON.parse(fs.readFileSync(path.join(dir,'transition-data.json')));
        assert.deepEqual(data.source,current.source);
        await page.locator('main > p [href="transition.html"]').first().click();
        await checkLayout('transition');
        for (const [key,row] of Object.entries(current.memory.MiB)) {
          await page.locator('#phase [data-key="'+key+'"]').click();
          for (const [id,client] of [['eval','Electron'],['gval','GPUI']]) {
            assert.equal(await page.locator('#'+id).textContent(),row[client].median.toFixed(1)+' MiB');
          }
        }
        for (const name of await page.locator('#screen option').evaluateAll(opts=>opts.map(o=>o.value))) {
          await page.selectOption('#screen',name);
          await page.evaluate(()=>Promise.all([...document.images].map(i=>i.decode())));
          const scene=current.ui.scenes.find(s=>s.name===name);
          assert.ok((await page.locator('#scores').textContent()).includes(scene.edge.toFixed(2)+'%'));
          assert.deepEqual(await page.locator('.viewer img').evaluateAll(imgs=>imgs.map(i=>i.naturalWidth)),[1440,1440]);
        }
        await page.locator('#region').check();
        assert.ok(await page.locator('#zone').isVisible());
        for (const [id,position] of [['left','100'],['right','0']]) {
          await page.locator('#'+id).click();
          assert.equal(await page.locator('#slider').inputValue(),position);
        }
        await page.selectOption('#workflow','retry');
        assert.match(await page.locator('#commands').textContent(), /creation\/pendingRejected/);
        await page.evaluate(()=>document.querySelectorAll('details').forEach(d=>d.open=true));
        await checkLayout('transition-details');
        await page.goto(home);
      }
      await page.locator('.reports [href="#delta"]').click();
      await checkLayout('changes');
      const reading = page.locator('table.prose');
      assert.ok(await reading.count() >= 3);
      assert.deepEqual(await reading.evaluateAll(tables => tables
        .filter(table => table.parentElement.scrollWidth > table.parentElement.clientWidth + 1)
        .map(table => table.querySelector('th').textContent)), [], 'prose table overflow');
      await page.locator('.reports [href="#size"]').click();
      await checkLayout('size');
      const bars = page.locator('#footprints');
      await bars.waitFor();
      const amount = bytes => (bytes / 1048576).toFixed(1)+' MiB';
      assert.deepEqual(await bars.locator('.foot-header b').allTextContents(),
        ['Electron','GPUI'].map(k => perf.headline[k].total.toFixed(1)+' MiB'));
      for (const group of perf.samplesByRole) {
        await bars.locator('[name=scenario]').selectOption(group.name);
        const end = group.stages.at(-1);
        await bars.locator('[name=stage]').selectOption(end.name);
        await bars.locator('[name=run]').selectOption('1');
        assert.deepEqual(await bars.locator('.foot-header b').allTextContents(),
          ['Electron','GPUI'].map(app => {
            if(group.name==='withDesktops') {
              const run=perf.withDesktops.runs.find(r=>r.desktop===app && r.trial===1);
              const point=run.samples.find(r=>r.phase===end.name);
              return amount(point.desktop+point.core+point.agents);
            }
            const rows = group.name==='foreground' ? perf.foreground.measurements.chat :
              perf.followup?.measurements[group.name] ?? perf.measurements[group.name];
            const row = rows.find(r => r.client===app && r.phase===end.name && r.trial===1);
            return amount(row.current + row.core);
          }));
        assert.equal(await bars.locator('.foot-bar div').count(),2*(group.roles?.length||5));
        assert(await bars.evaluate(node => [...node.querySelectorAll('select,.foot-header,[role=row]')].every(
          elem => elem.clientWidth>=elem.scrollWidth-1 && elem.getBoundingClientRect().right<=innerWidth)));
      }
      await bars.locator('[name=scenario]').selectOption(perf.samplesByRole[0].name);
      await bars.locator('[name=run]').selectOption('middle');
      await bars.evaluate(e=>e.scrollIntoView({block:'center'}));
      await checkLayout('processes');
      const plot=page.locator('#retention');
      await plot.waitFor();
      assert.equal(await plot.locator('polyline').count(),2);
      const range = plot.locator('input');
      const groups=[...new Set(capacity.runs.map(r=>r.count).filter(Boolean))];
      const history=perf.measurements.history;
      if (history) groups.push("history");
      assert.equal(await plot.locator('[name=volume] option').count(),groups.length);
      for(const count of groups){
        await plot.locator('[name=volume]').selectOption(String(count));
        const different=count==="history";
        const dataset=different ? history : capacity;
        assert.equal(await plot.locator('[name=trial] option').count(),dataset.trials);
        await plot.locator('[name=trial]').selectOption(String(dataset.trials));
        for(const mode of ['client','total','change']){
          await plot.locator('[name=quantity]').selectOption(mode);
          await range.press('End');
          const expected=dataset.runs.find(r=>(different || r.count===count) && r.trial===dataset.trials && r.client==='GPUI');
          const m={...expected.markers};
          if(different) Object.assign(m,{warm:m.start2-5000, repeat:m.start2, closed:m['closed'+history.passes]});
          const warm=expected.samples.filter(s=>s.ms>=m.warm && s.ms<m.repeat).map(s=>s.current).sort((a,b)=>a-b);
          const base=(warm[Math.floor(warm.length/2)]+warm[Math.floor((warm.length-1)/2)])/2;
          const sample=expected.samples.at(-1);
          const reading=(sample.current+(mode==='total'?sample.core:0)-(mode==='change'?base:0))/1048576;
          const time=Number(await range.inputValue());
          const late=Math.abs((sample.ms-m.closed)/1000-time)>1.5;
          assert.equal(await plot.locator('[data-series="1"] strong').textContent(),late?'—':reading.toFixed(1)+' MiB');
          await range.press('ArrowLeft');
          assert.equal(Number(await range.inputValue()),time-1);
        }
      }
      await plot.locator('[name=quantity]').selectOption('total');
      await plot.locator('[name=volume]').selectOption(String(Math.max(...groups.filter(Number.isFinite))));
      assert.equal(await plot.locator('polyline').evaluateAll(list=>list.every(l=>!l.getAttribute('points').includes('NaN'))),true);
      await plot.evaluate(e=>e.scrollIntoView({block:'center'}));
      await checkLayout('traces');
      const diagram = page.locator('.diagram');
      await diagram.evaluate(e=>e.scrollIntoView({block:'center'}));
      await checkLayout('architecture');
      assert.equal(await diagram.locator('.clients>div').count(),2);
      const {links,ids} = await page.evaluate(() => ({
        links:[...document.links].map(a=>a.href), ids:[...document.querySelectorAll('[id]')].map(n=>n.id)
      }));
      for (const target of links) {
        const url = new URL(target);
        // References are links only. The request listener above rejects any
        // attempt to load a resource from outside the report directory.
        if(url.protocol==='https:'){
          assert.ok(['flatpak.github.io','specifications.freedesktop.org','github.com'].includes(url.hostname));
          continue;
        }
        assert.equal(url.protocol, 'file:');
        assert.ok(fileURLToPath(url).startsWith(dir+path.sep), target);
        assert.ok(fs.existsSync(fileURLToPath(url)), target);
        if (!url.hash) continue;
        if(url.pathname.endsWith('/compare.html')) assert.ok(keys.has(url.hash.slice(1)), target);
        else assert.ok(ids.includes(url.hash.slice(1)),target);
      }
      await page.locator('.cards [href="#workflows"]').click();
      assert.equal(await page.locator('#workflows').textContent(), 'Mac 操作验收');
      const pending = cases.filter(row => !row.pass).sort((a,b) => a.edge-b.edge);
      const fullPending = cases.filter(row => !row.whole.pass).sort((a,b) => a.whole.edge-b.whole.edge);
      const misses=cases.filter(row=>!row.pass||!row.whole.pass);
      const allReview=page.locator('.reports [href="compare.html?review=any"]');
      if (misses.length) {
        await allReview.click();
        await page.waitForURL('**/compare.html?review=any#*');
        assert.equal(await page.locator('#gate').inputValue(),'any');
        assert.deepEqual((await page.locator('#mobile option').evaluateAll(opts=>opts.map(o=>o.value))).sort(),
          misses.map(r=>r.name).sort());
        const onlyWhole=misses.find(r=>r.pass);
        if (onlyWhole) {
          await page.locator('#search').fill(onlyWhole.name);
          await page.waitForURL('**/compare.html?review=any#'+onlyWhole.name);
          await page.locator('button[value=full][aria-pressed=true]').waitFor();
          assert.equal(await page.locator('#result').innerText(),'待核对');
          await checkLayout('review');
          await page.locator('button[value=local]').click();
          assert.equal(await page.locator('#result').innerText(),'达标');
          assert.equal(await page.locator('#mobile').inputValue(),onlyWhole.name);
        }
        await page.locator('header .logo').click();
      }
      const fullReview = page.locator('.reports [href="compare.html?review=full"]');
      assert.equal(await fullReview.count(), fullPending.length ? 1 : 0);
      if (fullPending.length) {
        await fullReview.click();
        await page.waitForURL('**/compare.html?review=full#'+fullPending[0].name);
        assert.equal(await page.locator('#mobile option').count(), fullPending.length);
        assert.equal(await page.locator('button[value=full]').getAttribute('aria-pressed'), 'true');
        assert.equal(await page.locator('#edge').innerText(),fullPending[0].whole.edge.toFixed(2)+'%');
        await page.locator('header .logo').click();
      }
      const review = page.locator('.reports [href="compare.html?review"]');
      assert.equal(await review.count(), pending.length ? 1 : 0);
      if (pending.length) {
        await review.click();
        await page.waitForURL('**/compare.html?review#'+pending[0].name);
        assert.equal(await page.locator('#mobile option').count(), pending.length);
        assert.equal(await page.locator('#gate').inputValue(),'review');
        if (pending.some(item => item.name === 'linux-account-reenter')) {
          await page.locator('#search').fill('linux-account-reenter');
          await page.waitForURL('**/compare.html?review#linux-account-reenter');
          assert.match(await page.locator('#detail').innerText(), /Electron \d+\/\d+，GPUI \d+\/\d+/);
        }
        await page.locator('header .logo').click();
      }
      await page.locator('header [href="#ui"]').click();
      assert.ok(await page.locator('#ui h2').evaluate(el=>el.getBoundingClientRect().top>=54));
      await page.locator('.shots [href="compare.html#session"]').click();
      await page.waitForFunction(() => ['gp','el'].every(id=>document.getElementById(id).naturalWidth===1440));
      await checkLayout('comparison');
      await page.locator('#range').press('ArrowRight');
      assert.equal(await page.locator('#range').inputValue(),'51');
      await page.locator('[value=delta]').click();
      assert.equal(await page.locator('#frame').getAttribute('data-view'), 'delta');
      await page.locator('button[value=full]').click();
      assert.match(await page.locator('#resolution').innerText(), /1440 × 868/);
      for (const item of cases.filter(entry=>entry.control)) {
        await page.locator('#search').fill(item.name);
        await page.waitForURL('**/compare.html#'+item.name);
        await page.locator('button[value=control]').click();
        assert.equal(await page.locator('#result').innerText(),'诊断');
        assert.equal(await page.locator('#edge').innerText(), item.control.whole.edge.toFixed(2)+'%');
        await page.waitForFunction(name=>['gp','el'].every(id=>{
          const img=document.getElementById(id);
          return img.src.endsWith('-'+name+'.webp') && img.complete && img.naturalWidth>0;
        }),item.control.name);
        await checkLayout('comparison-'+item.control.name);
        await page.locator('button[value=scored]').click();
        assert.equal(await page.locator('#edge').innerText(),item.whole.edge.toFixed(2)+'%');
      }
      for (const {name,size} of cases.filter(entry=>entry.group==='窄窗口')){
        await page.locator('#search').fill(name);
        await page.waitForURL('**/compare.html#'+name);
        await page.waitForFunction(([width,height])=>['gp','el'].every(id=>{
          const img=document.getElementById(id);
          return img.complete && img.naturalWidth===width && img.naturalHeight===height;
        }),size);
        assert.ok((await page.locator('#resolution').innerText()).startsWith(size.join(' × ')));
        await checkLayout('comparison-'+name);
      }
      await page.locator('#search').fill('board-light');
      await page.waitForURL('**/compare.html#board-light');
      await page.locator('#search').fill('no-results-999');
      await page.locator('#clear').click();
      assert.equal(await page.locator('#mobile option').count(), keys.size);
      await page.locator('header .logo').click();
      assert.equal(page.url(), home);
      assert.deepEqual(errors, []);
      console.log('PASS offline',width,links.length,'links',keys.size,'scenes');
      await page.close();
    }
  } finally {
    await browser.close();
  }
})().catch(error=>{console.error(error);process.exitCode=1});
