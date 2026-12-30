import assetBuild from './asset-build.cjs';
import { gzipSync } from 'node:zlib';
import { build } from 'esbuild';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import postcss from 'postcss';
import tailwind from 'tailwindcss';

const target = process.argv[2];
if (target && target !== 'ios') throw Error('Expected ios');

const speechBundle = await build({
  entryPoints: ['src/shared/session/speechWorker.ts'],
  bundle: true,
  minify: true,
  format: 'esm',
  platform: 'browser',
  write: false,
  define: { 'process.env.NODE_ENV': '"production"' },
});
const diagramBundle = await build({
  entryPoints: ['src/shared/session/mermaidRuntime.ts'],
  bundle: true,
  minify: true,
  format: 'esm',
  write: false,
  define: { 'process.env.NODE_ENV': '"production"' },
});

// Keep the iOS app usable offline without parsing the diagram
// engine on every launch. RichCodeBlock unpacks it on the first diagram.
const diagram = gzipSync(diagramBundle.outputFiles[0].contents, { level: 9 }).toString('base64');

// Load the shared controls before the iOS layout.
const sharedSheets = [
  'shared/spaces/layout',
  'materials',
  'shared/session/sessionPanel',
  'shared/session/sessionContent',
  'shared/session/sessionForward',
  'shared/topics/topicActions',
  'shared/session/markdownReview',
  'shared/session/sessionFiles',
  'shared/settings/settings',
  'shared/projects/radar',
  'shared/projects/project-settings',
  'shared/topics/topicExecutionCard',
  'shared/topics/sessionDirectory',
  'shared/navigation/goTo',
  'quiet-tide',
  'shared/topics/approval',
  'shared/monitor/tokenStatistics',
  'shared/topics/topicSources',
  'shared/topics/cardExtensions',
  'shared/topics/race', 'shared/topics/branchPicker',
  'shared/topics/raceCompare',
  'ui/language-map',
  'shared/monitor/mergeQueue',
  'shared/bot/bot',
  'shared/bot/chat',
  'shared/bot/tools',
  'ui/install',
];
const iosSheets = [
  'ios/spaces/layout',
  'ios/spaces/workspace',
  'ios/session/session',
  'ios/topics/topics',
  'ios/settings/settings',
  'ios/projects/projects',
  'ios/navigation/navigation',
  'ios/monitor/monitor',
  'ios/bot/bot',
  'ios/spaces/ios',
  'ios/spaces/onboarding/pairing',
];
const assets = '../assets';
async function readStyles(sheets) {
  const contents = await Promise.all(sheets.map((name) => readFile('src/' + name + '.css', 'utf8')));
  return contents.join('\n');
}

const [sharedCss, iosCss, brand, github] = await Promise.all([
  readStyles(sharedSheets),
  readStyles(iosSheets),
  readFile(`${assets}/shared/brand/cala-island-semicircle.svg`, 'base64'),
  readFile(`${assets}/shared/integrations/github.inline.svg`, 'base64'),
]);

const bundle = await build({
  charset: 'utf8',
  ...assetBuild,
  stdin: {
    contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import App from './src/ios/App';
      createRoot(document.getElementById('root')).render(React.createElement(App));
    `,
    resolveDir: process.cwd(),
  },
  bundle: true,
  minify: true,
  write: false,
  define: { 'process.env.NODE_ENV': '"production"' },
});
const content = ['./src/*.{ts,tsx}', './src/{ios,shared,ui}/**/*.{ts,tsx}'];
const styles = await postcss([tailwind({ content })]).process(
  '@tailwind base; @tailwind components; @tailwind utilities;',
  { from: undefined },
);
const script = (
  `window.CalaSpeechWorker=${JSON.stringify(speechBundle.outputFiles[0].text)};` +
  bundle.outputFiles[0].text
).replaceAll('</script', '<\\/script');
const brandUrl = 'data:image/svg+xml;base64,' + brand;
const html =
  `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark"><script>try { const theme = localStorage.getItem('cala.workspace.theme'); if (theme === 'dark' || theme === 'light') document.querySelector('meta[name="color-scheme"]').content = theme; } catch {}</script><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><link rel="icon" type="image/svg+xml" href="${brandUrl}"><title>Cala · Workbench</title><style data-ui="ios">:root { color-scheme: light dark } :root:has(meta[name="color-scheme"][content="dark"]) { color-scheme: dark } :root:has(meta[name="color-scheme"][content="light"]) { color-scheme: light }@layer base, workspace;
@layer base {
${styles.css}
}
@layer workspace {
${sharedCss}
.chat-markdown .github-ref::before {mask-image:url("data:image/svg+xml;base64,${github}")}
${iosCss}
} </style>
<script type="application/octet-stream" id="cala-mermaid">${diagram}</script>
<div id="root"></div><script>${script}</script></html>`;

await mkdir('../ios/Resources', { recursive: true });
// JavaScriptCore reads camera pixels on the capture queue, outside the UI thread.
await build({
  entryPoints: ['src/shared/pairing/scan.ts'],
  bundle: true,
  minify: true,
  globalName: 'Pairing',
  outfile: '../ios/Resources/pairing.js',
});
await writeFile('../ios/Resources/index.html', html);
