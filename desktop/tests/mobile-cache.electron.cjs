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
  const name = 'cala.mobile.' + scope
  const read = (request) => new Promise((resolve,reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
  const small = (id, task) => ({ task_id: task, id, kind: 'started', payload: { prompt: 'keep' } })
  // Upgrade a V2 store containing many tiny sessions, all with the same timestamp.
  const oldDB = indexedDB.open(name, 2)
  oldDB.onupgradeneeded = () => {
    const db = oldDB.result
    const entries = db.createObjectStore('entries', {keyPath:['task','id']})
    entries.createIndex('task','task')
    const inventory = db.createObjectStore('inventory', {keyPath:['task','id']})
    const workspace = db.createObjectStore('workspace')
    let size = 0
    for (let i = 0; i < 10000; i++) {
      const task = 't' + i, id = 1, event = small(id, task)
      const bytes = new Blob([JSON.stringify(event)]).size
      entries.put({ task, id, event })
      inventory.put({ task, id, bytes, at: 1, detail: false })
      size += bytes
    }
    workspace.put(size, 'size')
    workspace.put({ t1: Date.now() }, 'visits')
  }
  const legacy = await read(oldDB)
  legacy.close()
  const board = cache.projectSnapshot({
    projects: [{ id: 'project', radar_pending: 4, card_extensions: ['device'], card_extension_zones: { device: 'below_title' } }],
    topics: [], tasks: [],
  })
  if (board.projects[0].radar_pending !== 4) throw Error('lost Radar review count')
  if (board.projects[0].card_extension_zones?.device !== 'below_title') throw Error('lost card placement')
  await cache.saveWorkspace('board', { title: 'preserved' }, scope)
  const db = await read(indexedDB.open(name))
  const all = async task => (await read(db.transaction('entries').objectStore('entries')
    .getAll(IDBKeyRange.bound([task,0],[task,Number.MAX_SAFE_INTEGER])))).map(row=>row.event)
  const inventory = () => db.transaction('inventory').objectStore('inventory')
  if (await read(inventory().index('oldest').count()) !== 10000) throw Error('lost history on upgrade')
  if (await cache.readWorkspace('visits')) throw Error('legacy visits not retired')
  await cache.saveWorkspace('requests.t0', [{id:'expired'}], scope)
  localStorage.setItem(cache.scopedKey('reading.t0'), 'old')
  localStorage.setItem(cache.scopedKey('cala.session.draft.t0'), 'keep')
  for (let i = 0; i < 205; i++) await cache.sessionHistory('t'+i, null, ()=>{}, ()=>true).hydrate()
  const visits = await cache.readWorkspace('visits')
  if (visits.length !== 200 || visits.includes('t0') || !visits.includes('t204')) throw Error('recent visits must be bounded')
  if (await cache.readWorkspace('requests.t0') || localStorage.getItem(cache.scopedKey('reading.t0')))
    throw Error('stale request and scroll caches')
  if (localStorage.getItem(cache.scopedKey('cala.session.draft.t0')) !== 'keep') throw Error('lost draft')
  await cache.sessionHistory('new', null, ()=>{}, ()=>true).hydrate()
  if ((await cache.readWorkspace('visits'))[0]!=='new') throw Error('first visit not retained')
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
    rows = await all('big')
  if (size > 256 * 1024 ** 2 || !rows.some((r) => r.payload.params.item.aggregatedOutput.length < 1000))
    throw Error('budget')
  for (let i = 0; i < 100; i++) if (!(await all('t' + i)).length) throw Error('text evicted')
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
  let history = cache.sessionHistory(
    'timeline',
    api,
    (rows) => (seen = rows),
    () => true,
  )
  await history.refresh()
  await history.earlier()
  await history.earlier()
  if (seen.length !== 215) throw Error('backfill')
  history = cache.sessionHistory(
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
  let newer = false
  const middle = cache.sessionHistory('timeline', api, rows => {seen = rows}, () => true,
    () => {}, 300, value => {newer = value})
  await middle.hydrate()
  if (seen.length !== 200 || !newer || seen[0].id !== 201) throw Error('unbounded anchor restore')
  await middle.refresh()
  if (seen.length !== 200) throw Error('background refresh jumped over anchor window')
  // Tool-only pages can leave the sentinel in view across several requests.
  const scroll = document.createElement('div')
  scroll.style.cssText = 'height:200px;overflow:auto'
  const marker = document.createElement('div')
  marker.style.cssText = 'margin-top:900px;height:1px'
  scroll.append(marker)
  document.body.append(scroll)
  await new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(Error('automatic paging stalled')), 5000)
    const stop = cache.observeLaterMessages(scroll, marker, async () => {
      if (!scroll.scrollTop) throw Error('loaded before approaching the end')
      await middle.later()
      if (!newer) {
        stop()
        clearTimeout(timeout)
        resolve()
      }
    }, reject)
    requestAnimationFrame(() => requestAnimationFrame(() => { scroll.scrollTop = 600 }))
  })
  // A backfilled turn can absorb the first visible activity into its reply.
  // Check both native Chromium anchoring and manual-only compensation.
  for (const anchoring of ['auto', 'none']) {
    scroll.style.overflowAnchor = anchoring
    const row = (id, height) => {
      const wrapper = document.createElement('div')
      wrapper.dataset.readingId = id
      wrapper.style.display = 'contents'
      const body = document.createElement('div')
      body.style.height = height + 'px'
      wrapper.append(body)
      return wrapper
    }
    const steps = row('steps', 140), reply = row('reply', 800)
    scroll.replaceChildren(steps, reply)
    scroll.scrollTop = 65
    await new Promise(requestAnimationFrame)
    const y = () => reply.firstChild.getBoundingClientRect().top
    const initial = y()
    cache.preserveReadingPosition(scroll, () => steps.replaceWith(row('older', 1250)))
    await new Promise(requestAnimationFrame)
    if (y() !== initial) throw Error('folding steps moved the reply')
    scroll.scrollTop = 1350
    const inside = y()
    cache.preserveReadingPosition(scroll, () => scroll.prepend(row('oldest', 900)))
    await new Promise(requestAnimationFrame)
    if (y() !== inside) throw Error('prepend moved a partially visible reply')

    scroll.replaceChildren(row('progress', 500), row('tool', 300), reply)
    scroll.scrollTop = 100
    cache.preserveReadingPosition(scroll, () => {
      scroll.firstChild.remove()
      scroll.firstChild.replaceWith(row('history', 1200))
    })
    if (y() !== scroll.getBoundingClientRect().top) throw Error('lost reply after a full screen folded')
  }
  scroll.remove()
  if (seen.at(-1).id !== 815 || seen.some((row, i) => row.id !== 201 + i)) throw Error('forward window gap')

  const jump = cache.sessionHistory('timeline', api, rows => {seen = rows}, () => true,
    () => {}, 300, value => {newer = value})
  await jump.hydrate()
  await jump.refresh()
  await jump.latest()
  if (newer || seen.length !== 100 || seen[0].id !== 716 || seen.at(-1).id !== 815)
    throw Error('jump did not replace the anchor with the latest page')
  await jump.earlier()
  if (seen.length !== 200 || seen[0].id !== 616) throw Error('gap above latest page')

  // A current Core bounds reconnect work to the tail. The next scroll
  // must load the adjacent page, even when a disconnected old page exists.
  const reopens = []
  const resumed = async (_, q) => {
    reopens.push(q)
    const page = await api(_, q.resume ? {tail:true} : q)
    return {...page, task_id:'resumed', rebased:!!q.resume,
      events:page.events.map(row=>({...row,task_id:'resumed'}))}
  }
  const seedResume = async () => cache.savePage('resumed',
    events.slice(115,215).map(row=>({...row, task_id:'resumed'})), scope,
    {cursor:215, legacy:false, before:116, older:true})
  await seedResume()
  const open = cache.sessionHistory('resumed', resumed, rows=>{seen=rows}, ()=>true)
  await open.hydrate()
  await open.refresh()
  if (reopens.length!==1 || !reopens[0].resume || seen.length!==100 || seen[0].id!==716)
    throw Error('offline reconnect replayed the backlog')
  await open.earlier()
  if (seen.length!==200 || seen[0].id!==616) throw Error('reconnect older page is not contiguous')
  await open.refresh()
  if (reopens.at(-1).resume) throw Error('live poll may never skip history')

  let following = true
  const scrolling = cache.sessionHistory('scrolling', async (_, q) => {
    const page = await resumed(_,q)
    if (q.resume) following = false
    return {...page,task_id:'scrolling',events:page.events.map(row=>({...row,task_id:'scrolling'}))}
  }, rows=>{seen=rows}, ()=>true, ()=>{}, undefined, ()=>{}, 'scrolling', ()=>following)
  await cache.savePage('scrolling',events.slice(115,215).map(row=>({...row,task_id:'scrolling'})),
    scope,{cursor:215,legacy:false,before:116,older:true})
  await scrolling.hydrate()
  await scrolling.refresh()
  if (seen.length!==700 || seen.some((row,i)=>row.id!==i+116)) throw Error('scroll interrupted by rebase')

  const partialRows = events.map(row => ({...row, task_id:'partial'}))
  await cache.savePage('partial', partialRows.slice(-115), scope,
    {cursor:815, legacy:false, before:701, older:true})
  let online = false, older = false
  const partialApi = async (_, query) => {
    if (!online) throw Error('offline')
    const batch = partialRows.filter(row => row.id < query.before).slice(-100)
    return {events:batch, task_id:'partial', next_cursor:batch.at(-1)?.id || 0}
  }
  const partial = cache.sessionHistory('partial', partialApi, rows => {seen = rows}, () => true,
    value => {older = value})
  await partial.hydrate()
  await partial.earlier()
  if (!older || seen[0].id !== 701) throw Error('offline partial page lost server history')
  online = true
  await partial.earlier()
  if (seen[0].id !== 601) throw Error('reconnected history not accessible')

  const uncached = 'removed-from-disk'
  const remoteOnly = async (op, query) => {
    const page = await api(op, query)
    return {...page, task_id:uncached, events:page.events.map(row => ({...row,task_id:uncached}))}
  }
  const restore = cache.sessionHistory(uncached, remoteOnly, rows => {seen = rows}, () => true,
    () => {}, 300, value => {newer = value})
  await restore.hydrate()
  await restore.refresh()
  if (!newer || seen.length !== 200 || seen[0].id !== 201 || seen.at(-1).id !== 400)
    throw Error('server anchor not recovered after cache eviction')
  const legacyRows = Array.from({ length: 1200 }, (_, i) => small(i + 1, i % 2 ? 'old-task' : 'other-task'))
  const legacyApi = async (_, query) => {
    const page = legacyRows.filter((row) => row.id > (query.after || 0)).slice(0, 500)
    return { events: page, next_cursor: page.at(-1)?.id || query.after || 0 }
  }
  const old = cache.sessionHistory(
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
  db.close()
  let other
  await cache.sessionHistory('timeline', null, rows=>{other = rows}, ()=>true).hydrate()
  if (other) throw Error('scope')
  return { bytes: size, rows: rows.length, shortSessions: 10000, afterReconnect, legacyTaskEvents: seen.length }
}
app
  .whenReady()
  .then(async () => {
    const file = path.join(folder, 'index.html')
    fs.writeFileSync(file, '<!doctype html><title>Cala cache test</title>')
    const win = new BrowserWindow({ show: false, webPreferences: { backgroundThrottling: false } })
    await win.loadFile(file)
    const script = buildSync({
      stdin: { contents: "export * from './src/api/offline'; export * from './src/ui/readingPosition'", resolveDir: path.join(__dirname, '..') },
      bundle: true,
      write: false,
      format: 'iife',
      globalName: 'cache',
    }).outputFiles[0].text
    const stats = await win.webContents.executeJavaScript(
      "window.calaMobile={scope:'test',paired:true};" + script + ';(' + exercise.toString() + ')()',
    )
    const hostScript = buildSync({
      entryPoints:[path.join(__dirname,'../src/api/host.ts')], bundle:true, write:false,
      format:'iife', globalName:'host'
    }).outputFiles[0].text
    await win.webContents.executeJavaScript(`(async () => {
      delete window.calaMobile
      const location={pathname:'/app'}
      let device='one'
      const fetch=async path => path==='/v1/pairing/claim'
        ? Response.json({token:device,device_id:device}) : Response.json({}, {status:401})
      ${hostScript}
      if(!host.canManageDevices()||!host.canEditTopicSources('peer'))throw Error('host lost administration')
      await host.pairDevice('code','Browser')
      if(host.canManageDevices()||host.canEditTopicSources('peer')||!host.canEditTopicSources(''))
        throw Error('paired desktop browser has incorrect permissions')
      const first=host.pairedStorageScope(), key='cala.mobile.'+first+'.queue'
      localStorage.setItem(key,'sensitive queued reply')
      await host.pairedHost('spaces').catch(()=>{})
      if(localStorage.getItem(key)||host.pairedStorageScope())throw Error('revoked browser queue survives')
      device='two'
      await host.pairDevice('code','Browser')
      if(host.canManageDevices()||host.canEditTopicSources('peer')||!host.canEditTopicSources(''))
        throw Error('re-paired browser has incorrect permissions')
      if(!host.pairedStorageScope()||host.pairedStorageScope()===first)throw Error('browser scope reused')
    })()`)
    console.log(stats)
    win.destroy()
    app.quit()
  })
  .catch((error) => {
    console.error(error)
    app.exit(1)
  })
app.on('quit', () => fs.rmSync(folder, { recursive: true, force: true }))
