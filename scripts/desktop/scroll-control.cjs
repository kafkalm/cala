// Independent diagnostic captures. Never write to the scored reference directory.
const path = require('node:path');
const mode = process.argv[2];
process.env.CALA_TEST_OUTPUT = path.resolve(__dirname, '../../.cala/qa/scroll-control', mode === 'terminal' ? 'terminal' : 'history');
if (mode === 'terminal') {
  // Chromium converts each Playwright wheel event into wheelDeltaY=120.
  // xterm handles it as one tick of 50px, regardless of the DOM deltaY.
  const { withCore } = require('./core.cjs');
  const { images } = require('./terminal-test.cjs');
  withCore(ctx => images(ctx, 50)).catch(error => {
    console.error(error);
    process.exitCode = 1;
  });
} else if (mode === 'history') {
  process.env.CALA_TRACE_WHEEL = '1';
  const { longHistory } = require('./search-reference.cjs');
  const original = longHistory.run;
  longHistory.run = ctx => original({ ...ctx, shot: async (...args) => {
    if (args[0] === 'long-restored') {
      const pane = ctx.page.locator('.session-scroll').first();
      console.log('overflow-anchor', await pane.evaluate(el => {
        const before = getComputedStyle(el).overflowAnchor;
        el.style.overflowAnchor = 'none';
        return [before, getComputedStyle(el).overflowAnchor];
      }));
    }
    return ctx.shot(...args);
  } });
  process.argv.splice(2, 1, '--run', 'longHistory');
  require('./references.cjs');
} else {
  throw Error('Expected history or terminal');
}
