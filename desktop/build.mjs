import {build} from 'esbuild';
import {readFile, writeFile} from 'node:fs/promises';
import postcss from 'postcss';
import tailwind from 'tailwindcss';

const speechBundle=await build({entryPoints:['src/features/session/speechWorker.ts'],bundle:true,minify:true,format:'esm',platform:'browser',write:false,define:{'process.env.NODE_ENV':'"production"'}});
const diagramBundle=await build({entryPoints:['src/features/session/mermaidRuntime.ts'],bundle:true,minify:true,format:'iife',globalName:'CalaMermaid',write:false,define:{'process.env.NODE_ENV':'"production"'}});

const bundle = await build({
  charset: 'utf8',
  loader: {'.png':'dataurl','.webp':'dataurl'},
  stdin: {
    contents: "import React from 'react'; import {createRoot} from 'react-dom/client'; import App from './src/App'; createRoot(document.getElementById('root')).render(React.createElement(App));",
    resolveDir: process.cwd()
  },
  bundle: true,
  minify: true,
  write: false,
  define: {'process.env.NODE_ENV': '"production"'}
});
const styles = await postcss([tailwind({content:['./src/**/*.{ts,tsx}']})]).process(
  '@tailwind base; @tailwind components; @tailwind utilities;', {from:undefined}
);
// Source order resolves ties within each layer. Keep shared defaults below feature styles.
const sheets = [
  'responsive', 'materials',
  'features/session/sessionPanel', 'features/session/sessionTerminal', 'features/session/sessionContent',
  'features/topics/topicActions', 'features/session/markdownReview', 'features/session/sessionFiles',
  'features/settings/settings', 'features/projects/projectNavigation', 'features/projects/radar', 'features/projects/project-settings',
  'features/topics/topicExecutionCard', 'features/topics/sessionDirectory', 'features/spaces/mobile', 'features/navigation/goTo',
  'quiet-tide', 'features/topics/approval', 'features/monitor/tokenStatistics',
  'features/topics/topicSources', 'features/topics/cardExtensions', 'features/topics/race', 'features/setup/setup', 'ui/language-map', 'features/monitor/workspaceMonitor', 'features/spaces/ios',
  'features/spaces/onboarding/pairing',
];
const workspaceCss = (await Promise.all(sheets.map(name=>readFile('src/'+name+'.css','utf8')))).join('\n');
const cove = '../docs/design/proposals/startup-guide/cove-styles';
const day = await readFile(`${cove}/12-jelly-sea-panorama.png`, 'base64');
const night = await readFile(`${cove}/12-jelly-sea-night.jpg`, 'base64');
const script = (`window.CalaSpeechWorker=${JSON.stringify(speechBundle.outputFiles[0].text)};window.CalaMermaidLoader=()=>{${diagramBundle.outputFiles[0].text};return CalaMermaid;};`+bundle.outputFiles[0].text).replaceAll('</script', '<\\/script');
const brandUrl='data:image/svg+xml;base64,'+Buffer.from(await readFile('../docs/design/brand/cala-island-semicircle.svg')).toString('base64');
const preview = `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark"><script>try { const theme = localStorage.getItem('cala.workspace.theme'); if (theme === 'dark' || theme === 'light') document.querySelector('meta[name="color-scheme"]').content = theme; } catch {}</script><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><link rel="icon" type="image/svg+xml" href="../brand/cala-island-semicircle.svg"><title>Cala · Workbench</title><style>:root { color-scheme: light dark } :root:has(meta[name="color-scheme"][content="dark"]) { color-scheme: dark } :root:has(meta[name="color-scheme"][content="light"]) { color-scheme: light }@layer base, workspace;
@layer base {
${styles.css}
}
@layer workspace {
${await readFile('node_modules/@xterm/xterm/css/xterm.css','utf8')}
${workspaceCss}
.setup-layout{background-image:url("data:image/png;base64,${day}")}
.setup-page[data-theme=dark] .setup-layout{background-image:url("data:image/jpeg;base64,${night}")}
}</style><div id="root"></div><script>${script}</script></html>`.replaceAll('../brand/cala-island-semicircle.svg',brandUrl);

const output = '../docs/design/workspace';
await writeFile(`${output}/preview.html`, preview);
