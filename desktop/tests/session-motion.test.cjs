const assert = require('node:assert/strict')
const { join } = require('node:path')
const { test } = require('node:test')
const { runInNewContext } = require('node:vm')
const { buildSync } = require('esbuild')

test('an interrupted Session close starts from the current position and cannot close a newer task', async () => {
  const source = buildSync({
    entryPoints: [join(__dirname, '../src/ui/sessionMotion.ts')],
    format: 'cjs',
    write: false,
  }).outputFiles[0].text
  const animations = []
  const transform = 'matrix(1, 0, 0, 1, 185, 0)'
  const panel = {
    animate(frames) {
      const { promise: finished, resolve, reject } = Promise.withResolvers()
      const animation = { frames, finished, resolve, cancel: () => reject(Error('cancelled')) }
      animations.push(animation)
      return animation
    },
  }
  let activeTask, reduced = false
  const workspace = {
    querySelector: selector => {
      assert.equal(selector, ':scope > .session-page')
      return activeTask && panel
    },
  }
  const module = { exports: {} }
  runInNewContext(source, {
    module,
    require: () => ({ flushSync: update => update() }),
    document: { querySelector: selector => { assert.equal(selector, '.workspace-body'); return workspace } },
    matchMedia: () => ({ matches: reduced }),
    getComputedStyle: () => ({ transform }),
  })
  const { sessionMotion } = module.exports
  const open = task => sessionMotion(() => { activeTask = task }, 'open')
  const close = () => sessionMotion(() => { activeTask = undefined }, 'close')

  open('A')
  close()
  assert.equal(animations[1].frames[0].transform, transform)
  open('B')
  animations[1].resolve()
  await Promise.resolve()
  assert.equal(activeTask, 'B')
  assert.equal(animations.length, 2)

  reduced = true
  close()
  open('C')
  assert.equal(activeTask, 'C')
  assert.equal(animations.length, 2)

  // WKWebView can invoke the skipped close callback after the next session opens.
  reduced = false
  workspace.dataset = {}
  let finishClose
  workspace.startViewTransition = update => {
    const { promise: finished, resolve } = Promise.withResolvers()
    finishClose = update
    return { ready: Promise.resolve(), finished, skipTransition: resolve }
  }
  close()
  assert.equal(workspace.dataset.sessionMotion, 'close')
  open('D')
  finishClose()
  await Promise.resolve()
  assert.equal(activeTask, 'D')
  assert.equal(workspace.dataset.sessionMotion, undefined)
})
