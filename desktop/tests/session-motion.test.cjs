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
  const layer = {
    dataset: {},
    querySelector: () => activeTask && panel,
    startViewTransition(update) {
      assert.equal(this.dataset.sessionMotion, 'resize')
      return { ready: Promise.resolve(), finished: Promise.resolve().then(update), skipTransition() {} }
    },
  }
  const module = { exports: {} }
  runInNewContext(source, {
    module,
    require: () => ({ flushSync: update => update() }),
    document: { querySelector: selector => { assert.equal(selector, '.session-layer'); return layer } },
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

  let expanded = false
  sessionMotion(() => { expanded = true }, 'resize')
  assert.equal(layer.dataset.sessionMotion, 'resize')
  await new Promise(resolve => setImmediate(resolve))
  assert.equal(expanded, true)
  assert.equal(layer.dataset.sessionMotion, undefined)

  reduced = true
  close()
  open('C')
  assert.equal(activeTask, 'C')
  assert.equal(animations.length, 2)
})
