const { readFile } = require('node:fs/promises');

// Keep themeable drawings in the DOM so they inherit currentColor and CSS animation.
const inlineAssets = {
  name: 'cala-inline-assets',
  setup(build) {
    build.onResolve({ filter: /^cala:emoji$/ }, () => ({ path: 'emoji', namespace: 'cala' }));
    build.onLoad({ filter: /^emoji$/, namespace: 'cala' }, () => ({
      contents: JSON.stringify(require('./emoji-data.cjs')),
      loader: 'json',
    }));
    build.onLoad({ filter: /\.inline\.svg$/ }, async ({ path }) => {
      const svg = (await readFile(path, 'utf8'))
        .replace(/\bclass=/g, 'className=')
        .replace(/\b(fill|stroke)-([a-z])/g, (_, name, letter) => name + letter.toUpperCase())
        .replace(/<svg\b/, '<svg {...props}');
      return {
        loader: 'jsx',
        resolveDir: __dirname,
        contents: `import React from 'react'; export default function Icon(props) { return (${svg}); }`,
      };
    });
  },
};

module.exports = {
  loader: { '.css': 'text', '.png': 'dataurl', '.webp': 'dataurl', '.svg': 'dataurl' },
  plugins: [inlineAssets],
};
