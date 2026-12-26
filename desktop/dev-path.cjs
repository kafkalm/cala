const path = require('node:path');
const {homedir} = require('node:os');

// Finder and launchd normally provide only the system directories. Preserve
// the developer's existing toolchain order, including version managers.
function devPath(value, home = homedir()) {
  const dirs = (value || '/usr/bin:/bin:/usr/sbin:/sbin').split(':');
  return [...new Set([...dirs, '/opt/homebrew/bin', '/usr/local/bin',
    path.join(home, '.local/bin'), path.join(home, '.cargo/bin')])].join(':');
}

module.exports = {devPath};
