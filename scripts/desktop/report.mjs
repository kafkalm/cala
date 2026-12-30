// Build one offline entry point from the verified numbers and Markdown reports.
// Local file links and fragment navigation also work with scripting disabled.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { processChart, footprintPanel } from "./process-chart.mjs";
import { memoryTrace, traceControls } from "./memory-trace.mjs";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const load = createRequire(new URL("../../desktop/package.json", import.meta.url));
const { marked } = await import(pathToFileURL(load.resolve("marked")));
const root = fileURLToPath(new URL("../../docs/desktop-gpui/", import.meta.url));
const directory = resolve(process.argv[2] || root);
const hasTransition = existsSync(resolve(directory, "transition.html"));
const read = name => readFileSync(resolve(directory, name), "utf8");
const ui = JSON.parse(read("ui-data.json"));
const perf = JSON.parse(read("performance-data.json"));
// The Mac GUI harness is linked separately from the signed application.
// Only an explicitly named prior capture can supply unchanged cases.
assert.deepEqual(ui.source, perf.source, "UI and performance baselines");
assert.equal(ui.base, perf.source.commit.slice(0, 8));
assert.equal(perf.source.core, perf.sha256["cala-core"]);
for (const [name, test] of Object.entries(ui.tests)) {
  assert.equal(test.profile, "release", name);
  const retained = ui.incremental?.reused.includes(name);
  const patch = Object.entries(ui.incremental?.patches ?? {}).find(([, cases]) => cases.includes(name));
  const driver = retained ? ui.incremental.previous : patch?.[0] ?? perf.sha256.capture;
  assert.equal(test.capture, driver, name);
  assert.equal(test.core, perf.sha256["cala-core"], name);
}
if (ui.incremental) {
  assert.equal(ui.incremental.current, perf.sha256.capture);
  assert.equal(ui.incremental.updated.length + ui.incremental.reused.length, Object.keys(ui.tests).length);
  assert.equal(ui.scenes.find(r=>r.name==="long").capture, perf.sha256.capture);
}
if (perf.followup) {
  assert.deepEqual(perf.followup.source, ui.source, "Follow-up baseline");
  assert.ok(ui.incremental.patches[perf.followup.sha256.capture], "The memory build must have a verified UI run");
  assert.equal(perf.followup.sha256['cala-core'], ui.source.core);
}
if (ui.linux && perf.linux) {
  assert.deepEqual(ui.linux.source, perf.linux.source, "Linux UI and performance baselines");
  assert.equal(ui.source.commit, ui.linux.source.commit, "Mac and Linux baselines");
  for (const [i, binary] of ["cala-desktop", "cala-core", "index.html", "electron"].entries()) {
    assert.equal(ui.linux.sha256[i], perf.linux.sha256[binary], binary);
  }
  if (perf.packages && !ui.linuxPatches?.length) {
    assert.equal(perf.packages.linux.sha256["cala-desktop"], perf.linux.sha256["cala-desktop"]);
  }
}
if (ui.linuxPatches?.length) {
  for (const [i, binary] of ["cala-desktop", "cala-core"].entries()) {
    assert.equal(ui.linuxPatches.at(-1).sha256[i], perf.packages.linux.sha256[binary], "Linux package " + binary);
  }
}
const chat = perf.headline ?? perf.summary["chat/session"];
const separate = chat.label === "独立前台复测";
const otherCapture = separate && perf.foreground.sha256.capture !== perf.sha256.capture;
const chatLabel = otherCapture ? "早期前台样本" : chat.label;
const chatBatch = perf.followup ?? perf;
const chatMain = chatBatch.summary["chat/session"];
const {trials, runs} = perf.measurements.capacity;
const data = JSON.stringify({trials, runs:runs.filter(r=>r.target>0), history:perf.measurements.history}).replaceAll("<", "\\u003c");
const samples = JSON.stringify(perf.samplesByRole).replaceAll("<", "\\u003c");
const trace = "(" + memoryTrace.toString() + ")(" + data + ");" +
  "(" + processChart.toString() + ")(" + samples + ");";
const integrity = createHash("sha256").update(trace).digest("base64");
const joint = rows => (rows.length - missed(rows)) + " / " + rows.length;
const checks = Object.values(ui.tests);
const checked = checks.filter(t => t.capture === ui.incremental?.latest).length;
const all = [...ui.scenes, ...(ui.linux?.scenes ?? [])];
const pending = all.filter(scene => !scene.pass).length;
const fullPending = all.filter(scene => !scene.whole.pass).length;
const missed = rows => rows.filter(s => !s.pass || !s.whole.pass).length;
const review = [
  missed(all) && `<a href="compare.html?review=any">只看差异 ${missed(all)} 组 ↗</a>`,
  `<a href="#delta">差异说明 · Mac ${missed(ui.scenes)} 组${ui.linux ? " · Linux " + missed(ui.linux.scenes) + " 组" : ""} ↘</a>`,
  pending && `<a href="compare.html?review">区域待核对 ${pending} 组 ↗</a>`,
  fullPending && `<a href="compare.html?review=full">整窗待核对 ${fullPending} 组 ↗</a>`,
].filter(Boolean).join("");

// Keep numeric matrices aligned. Prose needs space to wrap, including
// without JavaScript in the exported report.
function reportTable(table) {
  const headers = [...table.matchAll(/<th(?: [^>]*)?>([^<]+)<\/th>/g)].map(m => m[1]);
  const cells = [...table.matchAll(/<td(?: [^>]*)?>(.*?)<\/td>/gs)];
  const wrap = headers.length > 0 && headers.length <= 4 && !table.includes("<img") &&
    cells.some(([,body]) => body.replace(/<[^>]+>/g, "").length >= 24);
  if (wrap) {
    let i = 0;
    table = table.replace("<table>", '<table class="prose">')
      .replace(/<td(?= |\>)/g, () => `<td data-title="${headers[i++ % headers.length].replaceAll('"', '&quot;')}"`);
  }
  return `<div class="scroll" tabindex="0">${table}</div>`;
}

function article(id, title, source) {
  const contents = [];
  const body = marked.parse(source)
    .replace(/^<h1>.*?<\/h1>/, "")
    .replaceAll('href="performance.md"', 'href="#performance"')
    .replaceAll('href="README.md"', 'href="#delivery"')
    .replace(/<a href="(\.\.\/[^"]+)">([^<]+)<\/a>/g, '<span title="仓库中的 $1">$2</span>')
    .replace(/<h3>(.*?)<\/h3>/g, "<h4>$1</h4>")
    .replace(/<h2>(.*?)<\/h2>/g, (_, label) => {
      const section = ({"Mac 操作验收":"workflows","剩余差异":"delta","代码量和复用":"size"})[label] ??
        id + "-" + (contents.length + 1);
      contents.push(`<a href="#${section}">${label}</a>`);
      const details = label === "会话长度与反复开关" ? traceControls :
        label === "内存用在哪里" ? footprintPanel : "";
      return `<h3 id="${section}">${label}</h3>${details}`;
    })
    .replace(/<table>.*?<\/table>/gs, reportTable);
  return `<article id="${id}"><h2>${title}</h2>
    <nav aria-label="${title}">${contents.join("")}</nav>${body}</article>`;
}

const sections = readFileSync(resolve(root, "README.md"), "utf8").split(/^#{1,2}\s/m);
const chapter = name => sections.find(part => part.startsWith(name + "\n")).slice(name.length);
const notes = `## 启动与回退
${chapter("运行")}

## 架构

<div class="diagram" role="group" aria-label="桌面端与 Core 的关系">
  <div class="clients">
    <div><b>Electron</b><br><small>历史对照 · 68b9ac73</small>
      <div class="branch">Chromium<br><small>页面、编辑器与浏览器</small></div>
    </div>
    <div><b>GPUI · Rust</b><br><small>看板、会话、输入、工具与终端</small>
      <div class="surfaces">
        <div class="branch">本地绘制<br><small>Mac · Metal<br>Linux · wgpu</small></div>
        <div class="branch">网页与 PDF<br><small>WebKit 与 PDFKit<br>WebKitGTK 与 Poppler</small></div>
      </div>
    </div>
  </div>
  <div class="protocol"><span aria-hidden="true">↕　</span>HTTP · WebSocket<span aria-hidden="true">　↕</span></div>
  <div class="core"><b>Cala Core</b><br><small>工作区、会话事件、Git 与设备连接</small></div>
  <div class="arrow" aria-hidden="true">↕</div>
  <div class="fork"><div>Agent 进程</div><div>终端与命令</div><div>任务浏览器</div></div>
</div>

${chapter("架构").split("\x60\x60\x60").at(-1)}
## 剩余差异
${chapter("如何读历史结果")}
## 代码量和复用
${chapter("重构前的代码量和复用")}`;
const preview = [
  ["board-light", "工作台"], ["session", "会话"], ["hunks", "代码变更"],
].filter(([key]) => ui.scenes.some(row => row.name === key)).map(([key, title]) =>
  `<a href="compare.html#${key}"><img alt="" width="1440" height="868" src="screens/native-${key}.webp">${title}对照 ↗</a>`
).join("");

const html = `<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none';img-src 'self' data:;style-src 'unsafe-inline';script-src 'sha256-${integrity}'">
<title>Cala · GPUI 桌面端验收</title>
<style>
:root{color-scheme:light dark;--ink:#202126;--muted:#636871;--line:#dedfe2;--paper:#fff;--base:#f6f7f8;--accent:#165fc6;scroll-padding-top:72px}
@media(prefers-color-scheme:dark){:root{--ink:#ecedf0;--muted:#acb1bc;--line:#3b3d41;--paper:#222328;--base:#18191c;--accent:#8bb9ff}}
*{box-sizing:border-box}
body{font:15px/1.75 -apple-system,BlinkMacSystemFont,"PingFang SC",sans-serif;color:var(--ink);background:var(--base);margin:0;font-variant-numeric:tabular-nums}
a{color:var(--accent);text-decoration:none}
a:hover{text-decoration:underline;text-underline-offset:3px}
a:focus-visible,.scroll:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
header{position:sticky;top:0;z-index:1;background:var(--paper);border-bottom:1px solid var(--line)}
nav,main,footer{max-width:1110px;margin:auto;padding:0 26px}
nav{display:flex;gap:8px 24px;flex-wrap:wrap;font-size:14px;align-items:center}
header nav{height:56px}
header nav a:first-child{font:italic bold 24px Georgia,serif;margin-right:auto}
h1,h2,h3,h4{line-height:1.4}
h1{font-size:34px;letter-spacing:-1px;margin:42px 0 21px}
h2{font-size:26px;margin:0 0 16px}
h3{font-size:21px;margin:42px 0 10px}
h4{font-size:17px;margin:28px 0 8px}
small,footer{font-size:13px;color:var(--muted)}
.cards,.shots,.fork{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}
.cards a,article,.diagram{padding:24px;border-radius:16px;background:var(--paper);border:1px solid var(--line)}
.cards a,.shots a{display:grid;gap:7px;align-content:start}
.cards a{color:var(--ink);line-height:1.5}
.cards strong{font-size:30px;letter-spacing:-1px;color:var(--accent)}
.cards a:hover,.shots a:hover{text-decoration:none;color:var(--accent);border-color:var(--accent)}
.condition{font-size:14px;margin:12px 0}
.shots{margin:22px 0;font-size:14px}
.reports{display:flex;gap:4px 24px;flex-wrap:wrap}
.shots img{width:100%;height:auto;border:1px solid var(--line);border-radius:12px}
.shots a:hover img{border-color:var(--accent)}
article{margin:24px 0;padding:clamp(18px,4vw,42px);overflow-wrap:anywhere}
article nav{padding:12px 0;border-block:1px solid var(--line);gap:4px 18px;margin-bottom:20px}
article>p,article li{max-width:86ch}
article>p:has(img){max-width:100%}
article img{vertical-align:middle;max-width:100%;height:auto}
article img[src="memory.svg"]{background:white;border-radius:12px;width:100%}
.scroll{overflow-x:auto;border:1px solid var(--line);border-radius:12px;margin:14px 0 24px}
table{border-collapse:collapse;width:100%;font-size:14px;text-align:left;overflow-wrap:normal;white-space:nowrap}
th,td{padding:9px 14px;border-bottom:1px solid var(--line)}
th{background:var(--base);font-weight:600}
tbody tr:last-child td{border-bottom:none}
tbody tr:hover{background:var(--base)}
td:has(img){white-space:normal}
#delivery table:has(img[src^="screens/fork-"]){table-layout:fixed}
#delivery table:has(img[src^="screens/fork-"]) td img{max-width:100%}
table.prose{white-space:normal;overflow-wrap:anywhere;line-height:1.65}
.prose td{vertical-align:top}
.prose th{white-space:nowrap}
.prose th:first-child{min-width:9em}
.prose td:first-child{min-width:8em}
@media(max-width:680px){
  table.prose,.prose tbody,.prose tr,.prose td{display:block}
  .prose thead{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  .prose tr{padding:12px 14px}
  .prose tr+tr{border-top:1px solid var(--line)}
  .prose td{border:0;text-align:left;padding:0}
  .prose td:first-child{font-weight:600}
  .prose td+td{margin-top:6px}
  .prose td:not(:first-child)::before{content:attr(data-title);display:block;font-size:12px;color:var(--muted)}
}
td img{max-height:90px}
td img[src^='screens/fork-']{width:300px;max-height:none}
td img[src^='screens/board-stream-']{width:300px;max-height:none}
td img[src^='screens/nav-']{width:198px;max-height:none}
ul{padding-left:1.4em}
li+li{margin-top:8px}
code{font-size:.9em;background:var(--base);padding:2px 4px;border-radius:4px}
.diagram{text-align:center;background:var(--base);padding:clamp(10px,2vw,22px)}
.clients,.surfaces{display:grid;grid-template-columns:1fr 2fr;gap:12px}
.clients>div,.core{padding:12px;background:var(--paper);border:1px solid var(--line);border-radius:12px}
.clients>div{display:flex;flex-direction:column;align-items:stretch}
.clients>div>br,.branch>br{display:none}
.surfaces{grid-template-columns:1fr 1fr}
.branch{display:grid;align-content:center;background:var(--base);border-radius:8px;margin-top:12px;padding:10px;line-height:1.5;flex:1}
.protocol{margin:9px auto;font-size:13px;color:var(--accent)}
.core{border-color:var(--accent)}
.core b,.clients>div:nth-child(2) b{color:var(--accent)}
.arrow{font-size:22px;color:var(--accent)}
.fork>div{background:var(--paper);border:1px solid var(--line);padding:10px;border-radius:10px}
#footprints{margin:15px 0 24px;border:1px solid var(--line);padding:clamp(10px,2vw,20px);border-radius:12px}
#footprints .toolbar{display:flex;flex-wrap:wrap;gap:8px}
#footprints .toolbar select{min-width:0;flex:1 1 auto}
.foot-0{background:#3c7bc9}.foot-1{background:#13846c}.foot-2{background:#ac7cc8}.foot-3{background:#df9537}.foot-4{background:#77808f}
.foot-header{display:flex;align-items:baseline;gap:10px;margin:15px 0 4px;line-height:1.5}
.foot-header small,#footprints figcaption{color:var(--muted);font-size:13px}
.foot-header b{margin-left:auto;font-weight:600}
.foot-bar{height:18px;border-radius:5px;overflow:hidden;background:var(--base);display:flex}
.by-role{margin:15px 0;border-block:1px solid var(--line);padding-block:6px;font-size:14px}
.by-role [role=row]{display:grid;grid-template-columns:1.4fr 1fr 1fr;gap:8px;text-align:right;line-height:2}
.by-role [role=row]:first-child{font-size:13px;color:var(--muted)}
.by-role span:first-child{display:flex;align-items:center;gap:7px}
.by-role i{width:11px;height:11px;border-radius:3px}
#footprints output{font-size:14px;color:var(--ink);font-weight:600}
@media(max-width:440px){.by-role{font-size:13px}#footprints .toolbar select{width:100%}.foot-header{gap:6px;font-size:13px}}
#retention{--c0:#7b549e;--c1:#047055;margin:15px 0 24px;border:1px solid var(--line);padding:clamp(10px,2vw,20px);border-radius:12px}
@media(prefers-color-scheme:dark){#retention{--c0:#d0afea;--c1:#75dbb0}}
#retention .toolbar,.readings,.readings div{display:flex;flex-wrap:wrap;align-items:center;gap:6px 12px}
#footprints select,#retention select{font:inherit;font-size:14px;color:var(--ink);background:var(--base);border:1px solid var(--line);border-radius:8px;padding:6px 10px;max-width:100%}
.readings{margin:17px 0 8px;gap:4px 28px;font-size:14px}
.readings strong{min-width:5em}
.readings div:first-child{color:var(--c0)}
.readings div:nth-child(2){color:var(--c1)}
.readings div::before{content:"";background:currentColor;width:11px;height:11px;border-radius:50%}
.readings output{margin-left:auto;color:var(--muted)}
#retention svg{display:block;font-size:12px;cursor:crosshair;touch-action:pan-y}
#retention input{width:calc(100% - 48px);margin:7px 0 0 36px;accent-color:var(--accent)}
#retention figcaption{font-size:13px;color:var(--muted);margin-top:10px}
@media(max-width:560px){.readings{display:grid}.readings div{gap:7px}.readings small{font-size:12px}.readings output{margin-left:0}}
footer{padding-bottom:32px}
@media(max-width:780px){.cards,.fork,.clients{grid-template-columns:1fr;gap:8px}.cards a{padding:14px 18px;grid-template-columns:1fr auto;align-items:center}.cards small{grid-column:1/-1}.cards strong{font-size:24px}h1{font-size:27px;margin:24px 0 14px}.shots{gap:10px;font-size:12px}.shots img{border-radius:7px}header nav,main,footer{padding-inline:12px}header nav{font-size:13px;gap:12px;flex-wrap:nowrap}.diagram{padding:12px}}
@media(max-width:520px){.surfaces{grid-template-columns:1fr;gap:0}}
@media(max-width:390px){header nav{font-size:12px;gap:9px}header nav a:first-child{font-size:19px}.shots{gap:6px}.cards a{padding:13px}.cards strong{font-size:21px}h1{font-size:24px}}
@media print{header,.shots,article nav{display:none}article{break-before:page;border:0;padding:0}.scroll{overflow:visible}table{white-space:normal;font-size:10px}td,th{padding:3px}tr{break-inside:avoid}}
</style>
<header><nav aria-label="验收报告">
  <a href="#top">Cala</a><a href="#performance">性能</a><a href="#ui">还原度</a><a href="#delivery">运行</a><a href="compare.html">拖动对照 ↗</a>
</nav></header>
<main id="top">
<h1>GPUI 桌面端验收 · ${ui.base}</h1>
${hasTransition ? '<p>本页保留重构前的全量对照。<a href="transition.html">查看新包、增量验收与开发成本 ↗</a></p>' : ''}
<div class="cards">
  <a href="#performance">${chatLabel ? chatLabel + " · " : ""}120 轮会话 · 含 Core
    <strong>${chat.savingPct >= 0 ? "节省" : "增加"} ${Math.abs(chat.savingPct).toFixed(1)}%</strong>
    <small>Mac 内存中位数　${chat.Electron.total.toFixed()} → ${chat.GPUI.total.toFixed()} MiB</small></a>
  <a href="#ui">Mac 画面 · 两项均达标
    <strong>${joint(ui.scenes)}</strong>
    <small>目标区域与整窗${ui.linux ? "　Linux " + joint(ui.linux.scenes) : ""}</small></a>
  <a href="#workflows">Mac 交互脚本 · 通过
    <strong>${checks.filter(x => x.ok).length} / ${checks.length}</strong>
    <small>${ui.incremental ? `最新构建 ${checked} 组　先前构建 ${checks.length - checked} 组` : `Electron 基线 ${ui.base}`}</small></a>
</div>
${separate ? `<p class="condition">${otherCapture ? "上方前台样本来自较早的 GPUI 构建。" : ""}${perf.followup ? "最新复测" : "增量主测"}${chatBatch.screenLocked?.chat ? "期间检测到锁屏" : "未确认窗口始终可见"}，同一场景为 ${chatMain.Electron.total.toFixed(1)} → ${chatMain.GPUI.total.toFixed(1)} MiB。</p>` : ""}
<div class="shots">${preview}</div>
<p class="reports"><a href="compare.html">查看全部 ${all.length} 组对照 ↗</a>${review}<a href="#size">代码量和复用 ↘</a></p>
${article("performance","性能对比", read("performance.md"))}
${article("ui","UI 还原度", read("ui.md"))}
${article("delivery","使用说明", notes)}
</main>
<footer><a href="#top">返回顶部 ↑</a></footer>
<script>${trace}</script>
</html>
`;

writeFileSync(resolve(directory, "index.html"), html);
