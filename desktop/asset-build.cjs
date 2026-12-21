const {readFile} = require('node:fs/promises');

// Keep themeable drawings in the DOM so they inherit currentColor and CSS animation.
const inlineSvg = {
  name: 'cala-inline-svg',
  setup(build) {
    build.onLoad({filter: /\.inline\.svg$/}, async ({path}) => {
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
  plugins: [inlineSvg],
};
