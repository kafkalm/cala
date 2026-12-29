const {test} = require('node:test');
const assert = require('node:assert/strict');
const {devPath} = require('../dev-path.cjs');

test('GUI launches can find Homebrew, user tools and Cargo', () => {
  assert.equal(devPath('/usr/bin:/bin', '/Users/dev'),
    '/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin:/Users/dev/.local/bin:/Users/dev/.cargo/bin');
});

test('the selected Node toolchain stays first after repeated launches', () => {
  const value = devPath('/versions/node/bin:/opt/homebrew/bin:/bin');
  assert.ok(value.startsWith('/versions/node/bin:/opt/homebrew/bin:/bin:'));
  assert.equal(devPath(value), value);
});
