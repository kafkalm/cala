// Suggestions only. OpenSSH itself resolves the target and every connection option.
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');

async function aliases(home = os.homedir()) {
  const base = path.join(home, '.ssh'), found = new Set(), seen = new Set();
  async function read(file) {
    const real = await fs.realpath(file).catch(() => null);
    if (!real || seen.has(real)) return;
    seen.add(real);
    const contents = await fs.readFile(real, 'utf8').catch(() => '');
    for (const line of contents.split(/\r?\n/)) {
      const match = /^\s*(Host|Include)(?:\s*=\s*|\s+)([^#]*)/i.exec(line);
      if (!match) continue;
      const words = match[2].match(/"[^"]*"|'[^']*'|[^\s]+/g) || [];
      for (let word of words) {
        word = word.replace(/^(["'])(.*)\1$/, '$2');
        if (match[1].toLowerCase() === 'host') {
          if (/^[a-z0-9_][a-z0-9_.:-]*$/i.test(word)) found.add(word);
        } else {
          const pattern = path.resolve(base, word.replace(/^~\//, home+'/'));
          for await (const included of fs.glob(pattern)) await read(included);
        }
      }
    }
  }
  await read(path.join(base, 'config'));
  return [...found].sort();
}
module.exports = {aliases};
