// From desktop: ./node_modules/.bin/electron tests/mobile-cache.electron.cjs
const { app, BrowserWindow } = require('electron')
const { buildSync } = require('esbuild')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-cache-regression-'))
app.setPath('userData', folder)
async function exercise() {
  const scope = 'test'
  await cache.saveWorkspace('board', { title: 'preserved' }, scope)
  const small = (id, task) => ({ task_id: task, id, kind: 'started', payload: { prompt: 'keep' } })
  for (let i = 0; i < 100; i++) await cache.savePage('t' + i, [small(1, 't' + i)], scope)
  const output = 'log '.repeat(256 * 1024)
  for (let i = 0; i < 260; i++)
    await cache.savePage(
      'big',
      [
        {
          id: i + 1,
          task_id: 'big',
          kind: 'agent.frame',
          payload: {
            method: 'item/completed',
            params: { item: { type: 'commandExecution', aggregatedOutput: output } },
          },
        },
      ],
      scope,
    )
  const size = await cache.readWorkspace('size'),
    rows = await cache.storedHistory('big')
  if (size > 256 * 1024 ** 2 || !rows.some((r) => r.payload.params.item.aggregatedOutput.length < 1000))
    throw Error('budget')
  for (let i = 0; i < 100; i++) if (!(await cache.storedHistory('t' + i)).length) throw Error('text evicted')
  if ((await cache.readWorkspace('board')).title !== 'preserved') throw Error('board evicted')
  const events = Array.from({ length: 815 }, (_, i) => small(i + 1, 'timeline'))
  let limit = 215,
    seen
  const api = async (_, q) => {
    const list = events.slice(0, limit)
    const batch = q.tail
      ? list.slice(-100)
      : q.before
        ? list.filter((e) => e.id < q.before).slice(-100)
        : list.filter((e) => e.id > q.after).slice(0, 100)
    return { events: batch, task_id: 'timeline', next_cursor: batch.at(-1)?.id || q.after || 0 }
  }
  let history = cache.mobileHistory(
    'timeline',
    api,
    (rows) => (seen = rows),
    () => true,
  )
  await history.refresh()
  await history.earlier()
  await history.earlier()
  if (seen.length !== 215) throw Error('backfill')
  history = cache.mobileHistory(
    'timeline',
    api,
    (rows) => (seen = rows),
    () => true,
  )
  await history.hydrate()
  limit = 815
  await history.refresh()
  await history.earlier()
  await history.earlier()
  if (seen.length !== 815 || seen.some((r, i) => r.id !== i + 1)) throw Error('gap after relaunch')
  const afterReconnect = seen.length
  const legacyRows = Array.from({ length: 1200 }, (_, i) => small(i + 1, i % 2 ? 'old-task' : 'other-task'))
  const legacyApi = async (_, query) => {
    const page = legacyRows.filter((row) => row.id > (query.after || 0)).slice(0, 500)
    return { events: page, next_cursor: page.at(-1)?.id || query.after || 0 }
  }
  const old = cache.mobileHistory(
    'old-task',
    legacyApi,
    (rows) => {
      seen = rows
    },
    () => true,
  )
  await old.refresh()
  if (seen.length !== 600 || seen.some((row) => row.task_id !== 'old-task')) throw Error('legacy Core filter')
  window.calaMobile.scope = 'other'
  if ((await cache.storedHistory('timeline')).length) throw Error('scope')
  return { bytes: size, rows: rows.length, shortSessions: 100, afterReconnect, legacyTaskEvents: seen.length }
}
app
  .whenReady()
  .then(async () => {
    const file = path.join(folder, 'index.html')
    fs.writeFileSync(file, '<!doctype html><title>Cala cache test</title>')
    const win = new BrowserWindow({ show: false })
    await win.loadFile(file)
    const script = buildSync({
      entryPoints: [path.join(__dirname, '../src/api/mobileCache.ts')],
      bundle: true,
      write: false,
      format: 'iife',
      globalName: 'cache',
    }).outputFiles[0].text
    const stats = await win.webContents.executeJavaScript(
      "window.calaMobile={scope:'test',paired:true};" + script + ';(' + exercise.toString() + ')()',
    )
    console.log(stats)
    win.destroy()
    app.quit()
  })
  .catch((error) => {
    console.error(error)
    app.exit(1)
  })
app.on('quit', () => fs.rmSync(folder, { recursive: true, force: true }))
