import {build} from 'esbuild';
import {readFile, writeFile} from 'node:fs/promises';
import postcss from 'postcss';
import tailwind from 'tailwindcss';

const speechBundle=await build({entryPoints:['src/features/session/speechWorker.ts'],bundle:true,minify:true,format:'esm',platform:'browser',write:false,define:{'process.env.NODE_ENV':'"production"'}});
const diagramBundle=await build({entryPoints:['src/features/session/mermaidRuntime.ts'],bundle:true,minify:true,format:'iife',globalName:'CalaMermaid',write:false,define:{'process.env.NODE_ENV':'"production"'}});

const bundle = await build({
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
const responsive = await readFile('src/responsive.css', 'utf8');
const materials = await readFile('src/materials.css', 'utf8');
const settings = await readFile('src/features/settings/settings.css', 'utf8');
const radar = await readFile('src/features/projects/radar.css', 'utf8');
const projects = await readFile('src/features/projects/project-settings.css', 'utf8');
const goTo = await readFile('src/features/navigation/goTo.css', 'utf8');
const mobile = await readFile('src/features/spaces/mobile.css', 'utf8');
const executionCards = await readFile('src/features/topics/topicExecutionCard.css', 'utf8');
const topicSources = await readFile('src/features/topics/topicSources.css', 'utf8');
const tokenStatistics = await readFile('src/features/monitor/tokenStatistics.css', 'utf8');
const languageMap = await readFile('src/ui/language-map.css', 'utf8');
const setup = await readFile('src/features/setup/setup.css', 'utf8');
const cove = '../docs/design/proposals/startup-guide/cove-styles';
const day = await readFile(`${cove}/12-jelly-sea-panorama.png`, 'base64');
const night = await readFile(`${cove}/12-jelly-sea-night.jpg`, 'base64');
const finish = await readFile('src/quiet-tide.css', 'utf8');
const script = (`window.CalaSpeechWorker=${JSON.stringify(speechBundle.outputFiles[0].text)};window.CalaMermaidLoader=()=>{${diagramBundle.outputFiles[0].text};return CalaMermaid;};`+bundle.outputFiles[0].text).replaceAll('</script', '<\\/script');
const brandUrl='data:image/svg+xml;base64,'+Buffer.from(await readFile('../docs/design/brand/cala-island-semicircle.svg')).toString('base64');
const preview = `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark"><script>try { const theme = localStorage.getItem('cala.workspace.theme'); if (theme === 'dark' || theme === 'light') document.querySelector('meta[name="color-scheme"]').content = theme; } catch {}</script><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><link rel="icon" type="image/svg+xml" href="../brand/cala-island-semicircle.svg"><title>Cala · Workbench</title><style>:root { color-scheme: light dark } :root:has(meta[name="color-scheme"][content="dark"]) { color-scheme: dark } :root:has(meta[name="color-scheme"][content="light"]) { color-scheme: light }${styles.css}
${responsive}
${materials}
${settings}
${radar}
${projects}
${executionCards}
${mobile}
${goTo}
${finish}
${tokenStatistics}
${topicSources}
${setup}
.setup-layout{background-image:url("data:image/png;base64,${day}")}
.setup-page[data-theme=dark] .setup-layout{background-image:url("data:image/jpeg;base64,${night}")}
${languageMap}</style><div id="root"></div><script>${script}</script></html>`.replaceAll('../brand/cala-island-semicircle.svg',brandUrl);

const output = '../docs/design/workspace';
await writeFile(`${output}/preview.html`, preview);
