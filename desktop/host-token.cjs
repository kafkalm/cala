const {readFile} = require('node:fs/promises');
const {homedir} = require('node:os');
const path = require('node:path');

async function hostToken() {
  if (process.env.CALA_TOKEN !== undefined) return process.env.CALA_TOKEN;
  const directory = process.env.CALA_DATA_DIR || path.join(homedir(), '.cala');
  return (await readFile(path.join(directory, 'token'), 'utf8')).trim();
}

module.exports = {hostToken};
