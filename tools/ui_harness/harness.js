// UI harness: the real Svelte UI (vite dev server) in WebKit at iPad mini
// size, with the Tauri backend replaced by an in-memory mock. Exercises the
// library (search, metadata, setlists), the reader (transpose, parts, page
// modes, pitch pipe, presets) and annotations, and saves screenshots.
const { webkit, devices } = require('playwright')
const fs = require('fs')
const path = require('path')
// macOS Low Power Mode (on battery) caps animation frames at 30 Hz, so the
// 60 fps drag checks cannot pass there. Detect it and check for 30 fps
// instead, saying so loudly; a real 60 fps check needs mains power.
const LOW_POWER = (() => {
  try {
    return process.platform === 'darwin' && /lowpowermode\s+1/.test(require('child_process').execSync('pmset -g').toString())
  } catch {
    return false
  }
})()
if (LOW_POWER) console.log('WARNING: macOS Low Power Mode is on: frame checks use 30 fps, not 60 fps')

const DIR = __dirname
const out = path.join(DIR, 'shots')
fs.mkdirSync(out, { recursive: true })

const W = Number(process.env.W || 744)
const H = Number(process.env.H || 1133)

;(async () => {
  const browser = await webkit.launch()
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, hasTouch: true })
  const page = await ctx.newPage()
  const errors = []
  // The vite dev server's own client sometimes fails to load during the many
  // reloads and viewport changes ("Cannot load …/@vite/client", then
  // "Importing a module script failed"). That is the test server, not the app;
  // a real app error still fails the run.
  let viteGlitch = false
  page.on('pageerror', (e) => {
    if (viteGlitch && /Importing a module script failed/.test(e.message)) return
    errors.push('pageerror: ' + e.message)
  })
  page.on('console', (m) => {
    if (m.type() !== 'error') return
    if (/\/@vite\/client|\/node_modules\/vite\/dist\/client\//.test(m.text())) {
      viteGlitch = true
      return
    }
    errors.push('console: ' + m.text())
  })
  await require('./mock.js').setup(page, DIR)
  const shot = async (n) => page.screenshot({ path: path.join(out, `${n}.png`) })
  let failed = 0
  // ONLY=<regex>: run just the steps whose name matches (quick checks; later
  // steps may depend on earlier ones, e.g. ONLY='set_01 create|lib_01 hold|lib_11').
  const only = process.env.ONLY ? new RegExp(process.env.ONLY) : null
  const step = async (name, fn) => {
    if (only && !only.test(name)) return
    try {
      await fn()
      console.log('ok  ', name)
    } catch (e) {
      failed++
      console.log('FAIL', name, '-', e.message.split('\n')[0])
      if (process.env.STACK) console.log(e.stack)
      await shot('fail-' + name.replace(/\W+/g, '_'))
    }
  }

  await page.goto((process.env.CANTOR_UI_URL || 'http://localhost:5173/'))

  await step('lib_00 cold start shows the flapping Songbird, then the library', async () => {
    await page.waitForSelector('.splash img[src="/songbird-flap.gif"]', { timeout: 3000 })
    await shot('00-splash')
    await page.waitForSelector('.splash', { state: 'detached', timeout: 5000 })
  })
  await page.waitForSelector('text=Lacrymosa')
  await shot('01-library')

  await step('lib_04 search filters', async () => {
    await page.fill('input[type=search]', 'christ')
    await page.waitForTimeout(400)
    const n = await page.locator('ul.scores > li').count()
    if (n !== 1) throw new Error(`expected 1 hit, got ${n}`)
    await page.fill('input[type=search]', '')
    await page.waitForTimeout(300)
  })

  await step('lib_04 back from a score returns to the same place in the library', async () => {
    // Scroll down, open the last score, come back: the list is where it
    // was, not at the top. At iPad size (a short window is the phone
    // layout); room above the list so the few mock scores scroll and the
    // last one is still in view at the bottom.
    const lib = page.locator('main.library')
    await page.addStyleTag({ content: 'main.library ul.scores { margin-top: 1600px !important }' })
    await page.evaluate(() => (document.head.lastElementChild.id = 'tallLib'))
    try {
      await page.waitForTimeout(300)
      const max = await lib.evaluate((el) => el.scrollHeight - el.clientHeight)
      if (max < 80) throw new Error('library does not scroll in the test window: ' + max)
      await lib.evaluate((el, y) => el.scrollTo({ top: y }), max - 20)
      await page.waitForTimeout(800)
      // Where the list is when the score is tapped (it may still have grown).
      const at = await lib.evaluate((el) => el.scrollTop)
      if (at < 400) throw new Error('library not scrolled down: ' + at)
      await page.locator('ul.scores > li').last().locator('button.open').click()
      await page.waitForSelector('main.reader')
      await page.waitForTimeout(500)
      // The first open shows the intro hint over the reader.
      if (await page.locator('.hintbg').count()) await page.locator('.hintbg').click({ position: { x: 5, y: 5 } })
      await page.waitForTimeout(300)
      await page.click(`.top button[aria-label="Library"]`)
      await page.waitForSelector('main.library')
      await page.waitForTimeout(800)
      const back = await page.locator('main.library').evaluate((el) => el.scrollTop)
      if (Math.abs(back - at) > 4) throw new Error(`library back at ${back}, was ${at}`)
    } finally {
      if (await page.locator('main.reader').count()) await page.click(`.top button[aria-label="Library"]`).catch(() => {})
      await page.evaluate(() => document.getElementById('tallLib')?.remove())
      await lib.evaluate((el) => el.scrollTo({ top: 0 })).catch(() => {})
      await page.waitForTimeout(200)
    }
  })

  await step('lib_04 a status-bar tap (iOS cb-scroll-top) scrolls the library to the top', async () => {
    const lib = page.locator('main.library')
    await page.addStyleTag({ content: 'main.library ul.scores { margin-top: 1600px !important }' })
    await page.evaluate(() => (document.head.lastElementChild.id = 'tallLib2'))
    try {
      await page.waitForTimeout(300)
      await lib.evaluate((el) => el.scrollTo({ top: 600 }))
      await page.waitForTimeout(300)
      if ((await lib.evaluate((el) => el.scrollTop)) < 300) throw new Error('library not scrolled down')
      await page.evaluate(() => window.dispatchEvent(new Event('cb-scroll-top')))
      await page.waitForTimeout(1200)
      const top = await lib.evaluate((el) => el.scrollTop)
      if (top !== 0) throw new Error('library at ' + top + ' after the status-bar tap')
    } finally {
      await page.evaluate(() => document.getElementById('tallLib2')?.remove())
      await lib.evaluate((el) => el.scrollTo({ top: 0 })).catch(() => {})
      await page.waitForTimeout(200)
    }
  })

  await step('lib_03 metadata editor saves', async () => {
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).locator('button.info').click()
    await page.waitForSelector('.metasheet')
    await shot('02-meta')
    const inputs = page.locator('.metasheet input')
    await inputs.nth(1).fill('Bellman')
    await inputs.nth(6).fill('vår, konsert')
    await page.locator('.metasheet .stars').first().locator('button').nth(3).click()
    await page.locator('.metasheet button.primary').click()
    await page.waitForSelector('.metasheet', { state: 'detached' })
    const m = await page.evaluate(() => window.__store.metadata['1:Lacrymosa'])
    if (m.composer !== 'Bellman' || m.tags.length !== 2 || m.rating !== 4) throw new Error(JSON.stringify(m))
    await page.waitForSelector('text=Bellman')
  })

  await step('lib_03 read title and credits from the PDF page (on-device text recognition)', async () => {
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.info').click()
    await page.waitForSelector('.metasheet')
    await page.click('.metasheet button >> text=Read from the page')
    await page.waitForSelector('.metasheet [role=status]')
    const bytes = await page.evaluate(() => window.__store.ocrBytes)
    // pdf.js rendered page 1 to a real PNG and sent it.
    if (!(bytes > 10000)) throw new Error('no page image sent ' + bytes)
    // Keep the exact bytes the UI sent, so the real recogniser can be run on
    // them (tools/ui_harness/run.sh ocr-check; cargo example read_title).
    const png = await page.evaluate(() => window.__store.ocrPng)
    fs.writeFileSync(path.join(out, 'ocr-input.png'), Buffer.from(png))
    const vals = await page.locator('.metasheet input').evaluateAll((els) => els.map((e) => e.value))
    if (vals[0] !== 'Vårvindar friska' || vals[1] !== 'Svensk folkmelodi' || vals[2] !== 'Hugo Alfvén') throw new Error('fields ' + vals.slice(0, 3))
    const tags = await page.locator('.metasheet input').nth(6).inputValue()
    if (!tags.includes('Words: Julia Nyberg') || !tags.includes('SATB')) throw new Error('tags ' + tags)
    await shot('31-read-title-page')
    await page.click('.metasheet button >> text=Cancel')
  })

  await step('lib_04 start view: group by tags, pick one, restored after restart', async () => {
    // Default: setlists grouping with "All scores".
    if ((await page.locator('.viewsel select').inputValue()) !== 'setlists') throw new Error('default grouping')
    await page.selectOption('.viewsel select', 'tags')
    await page.click('[role=tab] >> text=vår')
    const titles = await page.locator('ul.scores > li .t > span:first-child').allInnerTexts()
    if (titles.length !== 1 || titles[0] !== 'Lacrymosa') throw new Error('filter ' + titles)
    // Scores without tags are reachable under "None".
    await page.click('[role=tab] >> text=None')
    const rest = await page.locator('ul.scores > li').count()
    if (rest !== 3) throw new Error('none ' + rest)
    await page.click('[role=tab] >> text=vår')
    await shot('32-group-tags')
    await page.waitForTimeout(500)
    const saved = await page.evaluate(() => window.__store.home)
    if (saved.group !== 'tags' || saved.tab !== 'vår') throw new Error('not saved ' + JSON.stringify(saved))
    // Restart: the app opens on the same view.
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    if ((await page.locator('.viewsel select').inputValue()) !== 'tags') throw new Error('grouping not restored')
    const sel = (await page.locator('[role=tab][aria-selected=true]').innerText()).replace(/\s+/g, ' ').trim()
    if (sel !== 'vår 1') throw new Error('tab not restored: ' + sel)
    // Back to the default for the following steps.
    await page.selectOption('.viewsel select', 'setlists')
    await page.waitForTimeout(400)
  })

  await step('lib_05 suggest combining a MusicXML and a PDF of the same piece', async () => {
    // A MusicXML ("Ave verum") and its PDF under a download name arrived
    // separately; the backend says they match (title on the PDF's page 1).
    await page.evaluate(() => {
      window.__addScores([
        { file: '1:aveverum', title: 'Ave verum', playable: true, pdf: false, user: true },
        { file: '1:score-b503fb', title: 'score-b503fb', playable: false, pdf: true, user: true },
      ])
      window.__store.pairs = [['1:aveverum', '1:score-b503fb']]
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.click('[role=tab] >> text=All scores')
    // Coming back to the app reloads the library and asks.
    await page.waitForSelector('.pending >> text=look like the same piece')
    await shot('33-combine-ask')
    const before = await page.locator('ul.scores > li').count()
    await page.click('.pending button:has-text("Combine")')
    await page.waitForSelector('.pending >> text=look like the same piece', { state: 'detached' })
    const combined = await page.evaluate(() => window.__store.combined)
    if (!combined || combined[0] !== '1:aveverum') throw new Error('not combined ' + combined)
    const after = await page.locator('ul.scores > li').count()
    if (after !== before - 1) throw new Error(`cards ${before} -> ${after}`)
    const card = page.locator('ul.scores > li', { hasText: 'Ave verum' })
    if (!(await card.locator('text=PDF').count())) throw new Error('combined card has no PDF badge')
    // Leave the library as the later steps expect it.
    await page.evaluate(() => {
      window.__removeScore('1:aveverum')
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForSelector('ul.scores > li >> text=Ave verum', { state: 'detached' })
  })

  await step('lib_12 scan with the camera from Import: named, saved as a PDF score, opened; cancel adds nothing', async () => {
    const imp = page.locator('.libbar button.import')
    // No camera scanner (desktop, simulator): Import goes straight to files.
    if ((await imp.getAttribute('aria-haspopup')) !== null) throw new Error('Import has a menu without a scanner')
    await page.evaluate(() => (window.__store.scanAvailable = true))
    await page.reload()
    await page.waitForSelector('.libbar button.import[aria-haspopup=menu]')
    // The menu is on top of the cards (nothing shows through) and a tap
    // outside closes it.
    await page.click('.libbar button.import')
    await page.waitForSelector('.importmenu')
    const top = await page.evaluate(() => {
      const r = document.querySelector('.importmenu .scan').getBoundingClientRect()
      return document.elementFromPoint(r.right - 8, r.top + r.height / 2)?.closest('.importmenu') != null
    })
    if (!top) throw new Error('something covers the Import menu')
    await page.mouse.click(5, 5)
    await page.waitForSelector('.importmenu', { state: 'detached' })
    const scanFromImport = async () => {
      await page.click('.libbar button.import')
      await page.waitForSelector('.importmenu [role=menuitem] >> text=From files')
      await page.click('.importmenu [role=menuitem].scan')
    }
    const before = await page.evaluate(() => (window.__store.scans ?? []).length)
    // Cancel at the name: the scanner is not even started.
    await scanFromImport()
    await page.waitForSelector('.dlg input')
    if (await page.locator('.importmenu').count()) throw new Error('menu stays open')
    const def = await page.inputValue('.dlg input')
    if (!/^Scan \d{4}-\d\d-\d\d \d\d\.\d\d$/.test(def)) throw new Error('default name ' + def)
    await page.click('.dlg button:not(.primary)')
    if ((await page.evaluate(() => (window.__store.scans ?? []).length)) !== before) throw new Error('scanned after cancel')
    // Cancel in the camera: nothing added, no message.
    const cards = await page.locator('ul.scores > li').count()
    await page.evaluate(() => (window.__store.scanResult = 'cancel'))
    await scanFromImport()
    await page.fill('.dlg input', 'Nothing')
    await page.click('.dlg button.primary')
    await page.waitForFunction(() => !document.querySelector('.libbar button.import[disabled]'))
    if ((await page.locator('ul.scores > li').count()) !== cards) throw new Error('cancel added a score')
    // A scanner error is shown in plain words.
    await page.evaluate(() => (window.__store.scanResult = 'Camera in use'))
    await scanFromImport()
    await page.click('.dlg button.primary')
    await page.waitForSelector('.libbar .notice >> text=The scan could not be saved')
    // A scan: the named PDF score is added and opens in the reader.
    await page.evaluate(() => (window.__store.scanResult = 'ok'))
    await scanFromImport()
    await page.fill('.dlg input', 'Vårvindar friska')
    await page.click('.dlg button.primary')
    await page.waitForSelector('main.reader')
    const title = await page.locator('.top h2').first().innerText()
    if (!title.includes('Vårvindar friska')) throw new Error('opened ' + title)
    if (await page.locator('.hintbg').count()) await page.locator('.hintbg').click({ position: { x: 5, y: 5 } })
    await shot('lib12-scanned')
    await page.click(`.top button[aria-label="Library"]`)
    await page.waitForSelector('ul.scores > li >> text=Vårvindar friska')
    // Leave the library as the later steps expect it.
    await page.evaluate(() => {
      window.__removeScore('1:Vårvindar friska', true)
      window.__store.scanAvailable = false
    })
    await page.reload()
    await page.waitForSelector('main.library')
  })

  await step('lib_05 combine later from Info after answering no', async () => {
    // The user said "No, they differ" (or the names never matched): the
    // pair is no longer suggested, but Info still offers "Combine with".
    await page.evaluate(() => {
      window.__addScores([
        { file: '1:gloria', title: 'Gloria', playable: true, pdf: false, user: true },
        { file: '1:scan-77', title: 'scan-77', playable: false, pdf: true, user: true },
      ])
      window.__store.pairs = [['1:gloria', '1:scan-77']]
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForSelector('.pending >> text=look like the same piece')
    await page.click('.pending button:has-text("No, they differ")')
    await page.waitForSelector('.pending >> text=look like the same piece', { state: 'detached' })
    // From the PDF's side: Info, pick the notes, combine.
    await page.click('ul.scores > li:has-text("scan-77") button.info')
    const sheet = page.locator('.metasheet')
    await sheet.locator('select[aria-label="Combine with"]').selectOption('1:gloria')
    await sheet.locator('button:has-text("Combine")').click()
    await page.waitForSelector('.metasheet', { state: 'detached' })
    const combined = await page.evaluate(() => window.__store.combined)
    if (!combined || combined[0] !== '1:gloria' || combined[1] !== '1:scan-77') throw new Error('not combined ' + combined)
    const card = page.locator('ul.scores > li', { hasText: 'Gloria' })
    if (!(await card.locator('text=PDF').count())) throw new Error('combined card has no PDF badge')
    if (await page.locator('ul.scores > li', { hasText: 'scan-77' }).count()) throw new Error('PDF card still there')
    // Bundled and complete scores offer nothing to combine.
    await page.click('ul.scores > li:has-text("Gloria") button.info')
    if (await page.locator('.metasheet select[aria-label="Combine with"]').count()) throw new Error('complete score offers combine')
    await page.click('.metasheet button:has-text("Cancel")')
    await page.evaluate(() => {
      window.__removeScore('1:gloria')
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForSelector('ul.scores > li >> text=Gloria', { state: 'detached' })
  })

  await step('vox_00 nothing in the UI mentions sung lyrics before singing ships', async () => {
    // Singing is parked (plan section 8): no UI text may promise it.
    const txt = (await page.locator('body').innerText()).toLowerCase()
    for (const w of ['sung lyrics', 'sjungen text', 'singing voice', 'sångröst']) {
      if (txt.includes(w)) throw new Error(`UI mentions "${w}"`)
    }
  })

  await step('lib_04 search by composer', async () => {
    await page.fill('input[type=search]', 'bellman')
    await page.waitForTimeout(400)
    const n = await page.locator('ul.scores > li').count()
    if (n !== 1) throw new Error(`expected 1, got ${n}`)
    await page.fill('input[type=search]', '')
    await page.waitForTimeout(300)
  })

  await step('set_01 create setlist, add, reorder', async () => {
    await page.click('text=New setlist')
    await page.waitForSelector('.dlg input')
    await page.fill('.dlg input', 'Vårkonsert')
    await page.click('.dlg button.primary')
    await page.waitForSelector('h2.setname')
    await page.click('[role=tab] >> text=All scores')
    for (const t of ['Christmas Day', 'Lacrymosa']) {
      await page.locator('ul.scores > li', { hasText: t }).locator('button.add').click()
      await page.locator('.addmenu button', { hasText: 'Vårkonsert' }).click()
    }
    await page.click('[role=tab] >> text=Vårkonsert')
    await shot('03-setlist')
    const items = await page.locator('ol.setlist > li').count()
    if (items !== 2) throw new Error('items ' + items)
    await page.locator('ol.setlist > li').nth(1).locator('button.up').click()
    await page.waitForTimeout(200)
    const first = await page.evaluate(() => window.__store.setlists[0].items[0].score)
    if (first !== '1:Lacrymosa') throw new Error('reorder failed ' + first)
  })

  // Drag with a long press, measuring every frame while the item moves.
  // Returns frame deltas (ms) and the layout reads the drag caused.
  const longDrag = async (from, to, { hold = 520, steps = 40, dwell = 0 } = {}) => {
    const a = await from.boundingBox()
    const b = typeof to.x === 'number' ? to : await to.boundingBox()
    const ax = a.x + a.width / 2
    const ay = a.y + a.height / 2
    const bx = b.x + (b.width ?? 0) / 2
    const by = b.y + (b.height ?? 0) / 2
    await page.evaluate(() => {
      window.__frames = []
      let last = performance.now()
      const tick = (t) => {
        window.__frames.push(t - last)
        last = t
        if (window.__framesOn) requestAnimationFrame(tick)
      }
      window.__framesOn = false
    })
    await page.mouse.move(ax, ay)
    await page.mouse.down()
    await page.waitForTimeout(hold)
    await page.evaluate(() => {
      window.__framesOn = true
      let last = performance.now()
      const tick = (t) => {
        window.__frames.push(t - last)
        last = t
        if (window.__framesOn) requestAnimationFrame(tick)
      }
      requestAnimationFrame((t) => {
        last = t
        requestAnimationFrame(tick)
      })
    })
    for (let i = 1; i <= steps; i++) {
      await page.mouse.move(ax + ((bx - ax) * i) / steps, ay + ((by - ay) * i) / steps)
      await page.waitForTimeout(16)
    }
    if (dwell) await page.waitForTimeout(dwell)
    const frames = await page.evaluate(() => {
      window.__framesOn = false
      return window.__frames.slice(2)
    })
    await page.mouse.up()
    await page.waitForTimeout(450)
    return frames
  }
  const frameReport = (frames) => {
    const s = [...frames].sort((x, y) => x - y)
    const p = (q) => s[Math.min(s.length - 1, Math.floor(q * s.length))]
    const slow = frames.map((f, i) => [i, +f.toFixed(0)]).filter((x) => x[1] > (LOW_POWER ? 50 : 25))
    return { n: s.length, p50: +p(0.5).toFixed(1), p95: +p(0.95).toFixed(1), max: +s[s.length - 1].toFixed(1), slow }
  }
  const checkFrames = (frames, what) => {
    const r = frameReport(frames)
    console.log('     ', what, 'frames', JSON.stringify(r))
    // 60 fps: a frame every 16.7 ms. Vsync jitter of a few ms is normal; a
    // dropped frame shows up as a gap of ~33 ms. Require none over 25 ms.
    const k = LOW_POWER ? 2 : 1
    if (r.n < 20 / k) throw new Error('too few frames ' + r.n)
    if (r.p50 > 17.5 * k) throw new Error('below ' + 60 / k + ' fps ' + JSON.stringify(r))
    // One outlier per drag is tolerated: on the shared CI host another job
    // can steal a frame (seen once in ~10 runs). Two means the drag is janky.
    if (r.slow.length > 1) throw new Error('dropped frames ' + JSON.stringify(r))
  }
  const titles = () => page.locator('ul.scores > li .t > span:first-child').allInnerTexts()

  await step('set_01 long-press drag reorders a setlist at 60 fps', async () => {
    const items = page.locator('ol.setlist > li')
    const before = await page.evaluate(() => window.__store.setlists[0].items.map((i) => i.score))
    const frames = await longDrag(items.nth(0), items.nth(1), { steps: 30 })
    const after = await page.evaluate(() => window.__store.setlists[0].items.map((i) => i.score))
    if (after[0] !== before[1] || after[1] !== before[0]) throw new Error('not reordered ' + after)
    checkFrames(frames, 'setlist')
    // The DOM is in the saved order and no transforms are left behind.
    const left = await page.evaluate(() => [...document.querySelectorAll('ol.setlist > li')].map((l) => l.style.transform).join(''))
    if (left) throw new Error('transforms left: ' + left)
    if (!(await page.locator('.library.editing').count())) throw new Error('no edit mode')
    // In edit mode a drag starts at once (no long press); drag it back up.
    const back = await longDrag(items.nth(1), items.nth(0), { hold: 30, steps: 30 })
    try {
      checkFrames(back, 'setlist back')
    } catch (e) {
      await page.click('button.done')
      throw e
    }
    const again = await page.evaluate(() => window.__store.setlists[0].items.map((i) => i.score))
    if (JSON.stringify(again) !== JSON.stringify(before)) throw new Error('not back ' + again)
    await page.click('button.done')
  })

  await step('lib_01 long-press drag rearranges the library, glitch-free, saved', async () => {
    await page.click('[role=tab] >> text=All scores')
    const t0 = await titles()
    const cards = page.locator('ul.scores > li')
    // Sample every frame: during the drag the cards under the finger must
    // only move by transform (no layout change), and each card must show
    // at most one target per slot change (no bouncing back and forth).
    await page.evaluate(() => {
      window.__moves = 0
      window.__mo = new MutationObserver((ms) => {
        for (const m of ms) if (m.type === 'childList') window.__moves++
      })
      window.__mo.observe(document.querySelector('ul.scores'), { childList: true, subtree: true })
    })
    // Drag the first card to the gap between the 3rd and the 4th (the
    // left edge of the last card): an edge, so it moves, not a merge.
    const n = await cards.count()
    const last = await cards.nth(n - 1).boundingBox()
    const frames = await longDrag(cards.nth(0), { x: last.x + 6, y: last.y + last.height / 2 }, { steps: 50, dwell: 300 })
    const domChangesDuringDrag = await page.evaluate(() => {
      const n = window.__moves
      window.__mo.disconnect()
      return n
    })
    checkFrames(frames, 'library')
    await page.waitForTimeout(300)
    const t1 = await titles()
    const want = [...t0.slice(1), t0[0]]
    if (JSON.stringify(t1) !== JSON.stringify(want)) throw new Error(`order ${t1} want ${want}`)
    const saved = await page.evaluate(() => window.__store.scoreOrder.length)
    if (saved !== n) throw new Error('order not saved')
    // Only the drop changes the DOM (one reorder), never mid-drag.
    if (domChangesDuringDrag > 12) throw new Error('DOM churn during drag ' + domChangesDuringDrag)
    // The saved order is what the backend gets back on the next start
    // (persistence itself: set_01_manual_order_… in the library crate).
    const t2 = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke('list_scores', {})).filter((s) => s.user).map((s) => s.title))
    if (JSON.stringify(t2) !== JSON.stringify(want)) throw new Error('not saved in order ' + t2)
    await shot('28-library-reordered')
  })

  await step('lib_01 hold on another piece makes a list; drop on a tab adds', async () => {
    const cards = page.locator('ul.scores > li')
    const n0 = await page.evaluate(() => window.__store.setlists.length)
    const order0 = await titles()
    // A quick move straight to the middle of the next card, then a hold.
    await longDrag(cards.nth(0), cards.nth(1), { steps: 6, dwell: 800 })
    await page.waitForSelector('.dlg input')
    // The keyboard (iOS) needs focus taken inside the drop gesture: the
    // primer input is focused in pointerup, then the dialog's input.
    await page.waitForTimeout(100)
    const focused = await page.evaluate(() => document.activeElement?.closest('.dlg') !== null && !!document.getElementById('kbd-primer'))
    if (!focused) throw new Error('name field not focused after the drop')
    await shot('29-make-list')
    await page.fill('.dlg input', 'Duo')
    await page.click('.dlg button.primary')
    await page.waitForTimeout(300)
    const sl = await page.evaluate(() => window.__store.setlists.at(-1))
    if ((await page.evaluate(() => window.__store.setlists.length)) !== n0 + 1) throw new Error('no list')
    if (sl.name !== 'Duo' || sl.items.length !== 2) throw new Error('list ' + JSON.stringify(sl))
    // Making a list does not reorder the library.
    if (JSON.stringify(await titles()) !== JSON.stringify(order0)) throw new Error('library moved')
    // Drop the third card on the "Duo" tab.
    const tab = page.locator('[role=tab]', { hasText: 'Duo' })
    if ((await page.locator('.library.editing').count()) === 0) throw new Error('edit mode off')
    await longDrag(cards.nth(2), tab, { hold: 50, steps: 25 })
    const after = await page.evaluate(() => window.__store.setlists.at(-1).items.length)
    if (after !== 3) throw new Error('drop on tab: ' + after)
    // Rearrange the tabs: Duo first.
    const tabs = page.locator('.tablist > [data-sort-id]')
    await longDrag(tabs.nth(1), tabs.nth(0), { hold: 50, steps: 20 })
    const order = await page.locator('.tablist > [data-sort-id]').allInnerTexts()
    if (order[0] !== 'Duo') throw new Error('tabs ' + order)
    // Sort in edit mode: by title, saved as the manual order.
    await page.click('[role=tab] >> text=All scores')
    await page.click('.sortbar button >> text=Sort A–Z')
    await page.waitForTimeout(200)
    const az = await titles()
    if (JSON.stringify(az) !== JSON.stringify([...az].sort((x, y) => x.localeCompare(y, 'sv')))) throw new Error('not sorted ' + az)
    await shot('30-library-edit')
    await page.click('button.done')
    // A plain tap still opens a card (no drag left over).
    if (await page.locator('.library.editing').count()) throw new Error('still editing')
  })

  // LIB-11: home layouts. Standard (the chips above one list), Lists (setlists as rows with an
  // arrow into each) and Columns (scores | setlists, and the list's content
  // as a third column in landscape) with drag-to-add.
  const layoutBtn = (name) => page.locator('.layoutsel button', { hasText: name })
  const rowNames = (scope = '') => page.locator(`${scope} .rows > li .rowname`).allInnerTexts()

  await step('lib_11 the layout, colour and About pills sit side by side at the same height, also on iPhone', async () => {
    const check = async (label) => {
      await page.waitForTimeout(300)
      const r = await page.evaluate(() => {
        const box = (s) => document.querySelector(s)?.getBoundingClientRect()
        return { lay: box('header .layoutsel'), skin: box('header .segmented[role=radiogroup]'), about: box('header button.aboutpill.aboutbtn'), w: window.innerWidth }
      })
      if (!r.lay || !r.skin || !r.about) throw new Error(`${label}: pills not in the header ${JSON.stringify(r)}`)
      const pills = [r.lay, r.skin, r.about]
      for (const p of pills) if (p.left < -0.5 || p.right > r.w + 0.5) throw new Error(`${label}: a pill is off screen ${JSON.stringify(r)}`)
      const mid = (p) => p.top + p.height / 2
      if (Math.abs(r.lay.height - r.skin.height) > 2 || Math.abs(r.about.height - r.skin.height) > 2) throw new Error(`${label}: heights differ ${JSON.stringify(pills.map((p) => p.height))}`)
      if (label === 'iPhone') {
        // Narrow: layout and About on one row, the colours on the next.
        if (Math.abs(mid(r.lay) - mid(r.about)) > 2) throw new Error(`${label}: layout and About not on one row`)
        const g = r.about.left - r.lay.right
        if (g < 4 || g > 16) throw new Error(`${label}: gap ${g}`)
        const v = r.skin.top - r.lay.bottom
        if (v < 4 || v > 16) throw new Error(`${label}: row gap ${v}`)
      } else {
        // Same row, in this order, with a small gap.
        if (Math.abs(mid(r.lay) - mid(r.skin)) > 2 || Math.abs(mid(r.about) - mid(r.skin)) > 2) throw new Error(`${label}: not on one row`)
        const g1 = r.skin.left - r.lay.right
        const g2 = r.about.left - r.skin.right
        if (g1 < 4 || g1 > 16 || g2 < 4 || g2 > 16) throw new Error(`${label}: gaps ${g1}, ${g2}`)
      }
      // The old icon is gone.
      if (await page.locator('header button.icon').count()) throw new Error(`${label}: the ⓘ icon is still there`)
    }
    await page.waitForSelector('header .layoutsel')
    // The first layout is called Standard (not Tabs).
    if ((await page.locator('header .layoutsel button').first().innerText()).trim() !== 'Standard') throw new Error('first layout is not called Standard')
    await check('iPad')
    await shot('36-header-pills')
    try {
      await page.setViewportSize({ width: 390, height: 844 })
      await check('iPhone')
      await shot('37-header-pills-iphone')
      await page.locator('header button.aboutpill.aboutbtn').click()
      await page.waitForSelector('.about')
      await page.locator('.about button', { hasText: 'Close' }).first().click()
      // iPhone in landscape: one row beside a small title, header low.
      await page.setViewportSize({ width: 852, height: 393 })
      await check('iPhone landscape')
      const headH = await page.evaluate(() => document.querySelector('.library header').getBoundingClientRect().bottom)
      if (headH > 110) throw new Error('header too tall in landscape: ' + headH)
      await shot('38-header-pills-iphone-landscape')
      // The notch / Dynamic Island is kept clear in landscape. WebKit here
      // has no safe area to simulate, so check that the library pads by it
      // on every side (the device is the real check).
      const css = await page.evaluate(() => {
        const s = [...document.styleSheets].flatMap((x) => { try { return [...x.cssRules] } catch { return [] } }).map((r) => r.cssText).join('\n')
        return ['left', 'right'].every((side) => new RegExp(`\\.library[^{]*\\{[^}]*(safe-area-inset-${side}|--sai-${side})`).test(s)) &&
          /--sai-left:\s*env\(safe-area-inset-left/.test(s)
      })
      if (!css) throw new Error('the library does not keep clear of the side safe areas (notch in landscape)')
    } finally {
      await page.setViewportSize({ width: W, height: H })
      await page.waitForTimeout(300)
    }
  })

  await step('lib_11 lists layout: setlists as rows, the arrow opens a list, back returns; kept after restart', async () => {
    await layoutBtn('Lists').click()
    await page.waitForSelector('.rows')
    const rows = await rowNames()
    for (const want of ['All scores', 'Vårkonsert', 'Duo']) if (!rows.includes(want)) throw new Error('rows ' + rows)
    if (await page.locator('ul.scores').count()) throw new Error('scores shown on the index')
    if ((await page.locator('.rows > li .chev').count()) < 3) throw new Error('no arrows')
    await shot('31-lists-layout')
    await page.locator('.rows > li', { hasText: 'Vårkonsert' }).locator('button').first().click()
    await page.waitForSelector('h2.setname >> text=Vårkonsert')
    if ((await page.locator('ol.setlist > li').count()) !== 2) throw new Error('items')
    await page.click('button.drillback')
    await page.waitForSelector('.rows')
    await page.locator('.rows > li', { hasText: 'All scores' }).locator('button').first().click()
    await page.waitForSelector('ul.scores > li')
    await page.click('button.drillback')
    await page.waitForSelector('.rows')
    // Kept after a restart (per device).
    await page.reload()
    await page.waitForSelector('.rows')
  })

  await step('lib_11 columns layout (portrait): scores | setlists, drag a score onto a list adds it at 60 fps', async () => {
    await layoutBtn('Columns').click()
    await page.waitForSelector('.pane.songs ul.scores > li')
    await page.waitForSelector('.pane.lists .rows')
    // Portrait: two columns on screen; the list content waits off to the right.
    const off = await page.evaluate(() => document.querySelector('.pane.content').getBoundingClientRect().left >= document.querySelector('.colclip').getBoundingClientRect().right - 2)
    if (!off) throw new Error('three columns on screen in portrait')
    // The panes scroll, the page does not.
    const pageScroll = await page.locator('main.library').evaluate((el) => el.scrollHeight - el.clientHeight)
    if (pageScroll > 2) throw new Error('the page itself scrolls: ' + pageScroll)
    const order0 = await page.locator('.pane.songs ul.scores > li .t > span:first-child').allInnerTexts()
    const n0 = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').items.length)
    // The dragged card is drawn above both panes (not clipped by its pane).
    await page.evaluate(() => {
      window.__ghost = 0
      new MutationObserver((ms) => {
        for (const m of ms) for (const a of m.addedNodes) if (a.classList?.contains('sort-ghost')) window.__ghost++
      }).observe(document.body, { childList: true })
    })
    const song = page.locator('.pane.songs ul.scores > li', { hasText: 'Christmas Day' })
    const target = page.locator('.pane.lists .rows > li', { hasText: 'Vårkonsert' })
    const frames = await longDrag(song, target, { steps: 40 })
    checkFrames(frames, 'columns drag')
    const sl = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert'))
    if (sl.items.length !== n0 + 1 || sl.items.at(-1).score !== '1:Christmas') throw new Error('not added ' + JSON.stringify(sl.items))
    if (!(await page.evaluate(() => window.__ghost))) throw new Error('no floating card while dragging')
    const order1 = await page.locator('.pane.songs ul.scores > li .t > span:first-child').allInnerTexts()
    if (JSON.stringify(order1) !== JSON.stringify(order0)) throw new Error('scores reordered by the drop')
    await shot('32-columns-portrait')
    // Tap the list: the view slides left so its content shows beside the
    // lists (songs slide out); remove the added item; back slides home.
    if (await page.locator('.library.editing').count()) await page.click('button.done')
    await target.locator('button').first().click()
    await page.waitForSelector('.pane.content h2.setname >> text=Vårkonsert')
    await page.waitForFunction(() => document.querySelector('.columns')?.classList.contains('shifted'))
    await page.waitForTimeout(400)
    const vis = await page.evaluate(() => {
      const clip = document.querySelector('.colclip').getBoundingClientRect()
      const box = (s) => document.querySelector(s).getBoundingClientRect()
      return { songsRight: box('.pane.songs').right - clip.left, contentLeft: box('.pane.content').left - clip.left, contentRight: box('.pane.content').right - clip.left, w: clip.width }
    })
    if (vis.songsRight > 8 || vis.contentRight > vis.w + 2 || vis.contentLeft < vis.w / 3) throw new Error('not slid to the content ' + JSON.stringify(vis))
    await page.locator('.pane.content ol.setlist > li').last().locator('button.remove').click()
    await page.waitForTimeout(200)
    const back = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').items.length)
    if (back !== n0) throw new Error('remove ' + back)
    await page.click('.pane.content button.drillback')
    await page.waitForFunction(() => !document.querySelector('.columns')?.classList.contains('shifted'))
  })

  await step('lib_11 columns (portrait): hold a score over a list opens it beside; drop between two items puts it there', async () => {
    const sl0 = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').items.map((i) => i.score))
    if (sl0.length < 2) throw new Error('need 2 items ' + sl0)
    const song = page.locator('.pane.songs ul.scores > li', { hasText: 'Skannad' })
    const row = page.locator('.pane.lists .rows > li', { hasText: 'Vårkonsert' })
    // Long press, carry to the list row and hold there: the list opens and
    // the view slides; keep dragging into the content, between items 1 and 2.
    // Measure after the previous step's slide back has finished.
    await page.waitForTimeout(500)
    const a = await song.boundingBox()
    const r = await row.boundingBox()
    await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2)
    await page.mouse.down()
    await page.waitForTimeout(520)
    for (let i = 1; i <= 20; i++) {
      await page.mouse.move(a.x + a.width / 2 + (r.x + r.width / 2 - a.x - a.width / 2) * (i / 20), a.y + a.height / 2 + (r.y + r.height / 2 - a.y - a.height / 2) * (i / 20))
      await page.waitForTimeout(16)
    }
    await page.waitForTimeout(900)
    await shot('34a-holding-over-list')
    await page.waitForFunction(() => document.querySelector('.columns')?.classList.contains('shifted'), null, { timeout: 2000 })
    await page.waitForTimeout(450)
    const items = page.locator('.pane.content ol.setlist > li')
    const first = await items.nth(0).boundingBox()
    const second = await items.nth(1).boundingBox()
    const gapY = (first.y + first.height + second.y) / 2
    const x = first.x + first.width / 2
    for (let i = 1; i <= 15; i++) {
      await page.mouse.move(r.x + r.width / 2 + (x - r.x - r.width / 2) * (i / 15), r.y + r.height / 2 + (gapY - r.y - r.height / 2) * (i / 15))
      await page.waitForTimeout(16)
    }
    await page.waitForTimeout(150)
    if (!(await page.locator('.pane.content .insert-line').count())) throw new Error('no insertion line')
    await page.mouse.up()
    await page.waitForTimeout(500)
    const sl1 = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').items.map((i) => i.score))
    const want = [sl0[0], '1:Scanned', ...sl0.slice(1)]
    if (JSON.stringify(sl1) !== JSON.stringify(want)) throw new Error(`order ${sl1} want ${want}`)
    await shot('34-columns-drop-between')
    // Tidy up: remove it again, slide back.
    if (await page.locator('.library.editing').count()) await page.click('button.done')
    await page.locator('.pane.content ol.setlist > li').nth(1).locator('button.remove').click()
    await page.waitForTimeout(200)
    await page.click('.pane.content button.drillback')
    await page.waitForFunction(() => !document.querySelector('.columns')?.classList.contains('shifted'))
  })

  await step('lib_11 columns (portrait): whole titles in the song column, ⋯ menu adds to a list and opens Info', async () => {
    // A long title must show in full (wrapping, not hidden under buttons).
    await page.evaluate(() => {
      window.__store.metadata = window.__store.metadata || {}
      window.__store.metadata['1:Mine'] = { ...(window.__store.metadata['1:Mine'] || {}), title: 'Min egen mycket långa titel på ett stycke' }
    })
    await page.reload()
    await page.waitForSelector('.pane.songs ul.scores > li')
    await page.waitForSelector('.splash', { state: 'detached' })
    const cut = await page.evaluate(() => {
      const out = []
      for (const li of document.querySelectorAll('.pane.songs ul.scores > li')) {
        const t = li.querySelector('.t > span:first-child')
        const tr = t.getBoundingClientRect()
        if (t.scrollWidth > t.clientWidth + 1) out.push(t.textContent + ': clipped')
        // Nothing clickable lies on top of the title.
        for (const b of li.querySelectorAll('button:not(.open)')) {
          const br = b.getBoundingClientRect()
          if (br.width && br.left < tr.right - 1 && br.right > tr.left + 1 && br.top < tr.bottom - 1 && br.bottom > tr.top + 1) out.push(t.textContent + ': under ' + (b.getAttribute('aria-label') || b.textContent))
        }
      }
      return out
    })
    if (cut.length) throw new Error(cut.join('; '))
    // Lists column narrower than the songs column.
    const w = await page.evaluate(() => [document.querySelector('.pane.songs').getBoundingClientRect().width, document.querySelector('.pane.lists').getBoundingClientRect().width])
    if (!(w[0] > w[1] * 1.2)) throw new Error('songs column not wider: ' + w)
    await shot('35-columns-titles')
    // One ⋯ button per row: Add to list, Info, Delete.
    const row = page.locator('.pane.songs ul.scores > li', { hasText: 'Skannad' })
    if ((await row.locator('button.side, button.remove').count()) !== 0) throw new Error('old row buttons still in the column')
    // The ⋯ sits in the card's lower right corner (inside the card).
    const pos = await row.evaluate((li) => {
      const c = li.querySelector('button.open').getBoundingClientRect()
      const m = li.querySelector('button.more').getBoundingClientRect()
      return { inside: m.left >= c.left && m.right <= c.right + 0.5 && m.top >= c.top && m.bottom <= c.bottom + 0.5, right: c.right - m.right, bottom: c.bottom - m.bottom, h: c.height }
    })
    if (!pos.inside || pos.right > 12 || pos.bottom > 12) throw new Error('⋯ not in the card corner ' + JSON.stringify(pos))
    await row.locator('button.more').click()
    await page.waitForSelector('.rowmenu')
    await page.locator('.rowmenu button', { hasText: 'Duo' }).click()
    await page.waitForTimeout(200)
    const duo = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Duo').items.at(-1).score)
    if (duo !== '1:Scanned') throw new Error('not added via menu: ' + duo)
    await row.locator('button.more').click()
    await page.locator('.rowmenu button', { hasText: 'Info' }).click()
    await page.waitForSelector('.metasheet')
    await page.locator('.metasheet button', { hasText: 'Cancel' }).click()
    await page.waitForSelector('.metasheet', { state: 'detached' })
    // Delete is offered (not used here: the score is needed later).
    await row.locator('button.more').click()
    if (!(await page.locator('.rowmenu button', { hasText: 'Delete' }).count())) throw new Error('no Delete in the menu')
    await page.keyboard.press('Escape')
    await page.waitForSelector('.rowmenu', { state: 'detached' })
    // Tidy: remove the added item from Duo.
    await page.evaluate(() => {
      const d = window.__store.setlists.find((s) => s.name === 'Duo')
      d.items.pop()
    })
    await page.reload()
    await page.waitForSelector('.pane.songs ul.scores > li')
  })

  await step('lib_11 columns (portrait): swipe right goes back to the scores, swipe left reopens the list', async () => {
    await page.waitForSelector('.splash', { state: 'detached' })
    await page.locator('.pane.lists .rows > li', { hasText: 'Vårkonsert' }).locator('button').first().click()
    await page.waitForFunction(() => document.querySelector('.columns')?.classList.contains('shifted'))
    await page.waitForTimeout(400)
    const swipe = async (dx) => {
      const box = await page.locator('.colclip').boundingBox()
      const x0 = box.x + box.width / 2 - dx / 2
      const y = box.y + 200
      await page.evaluate(([x0, y, dx]) => {
        const el = document.elementFromPoint(x0, y)
        const o = { pointerId: 11, isPrimary: true, pointerType: 'touch', bubbles: true, cancelable: true }
        el.dispatchEvent(new PointerEvent('pointerdown', { ...o, clientX: x0, clientY: y }))
        return new Promise((done) => {
          let i = 0
          const step = () => {
            i++
            window.dispatchEvent(new PointerEvent('pointermove', { ...o, clientX: x0 + (dx * i) / 12, clientY: y + i }))
            if (i < 12) requestAnimationFrame(step)
            else {
              window.dispatchEvent(new PointerEvent('pointerup', { ...o, clientX: x0 + dx, clientY: y + 12 }))
              done()
            }
          }
          requestAnimationFrame(step)
        })
      }, [x0, y, dx])
      await page.waitForTimeout(500)
    }
    // While dragging, the row follows the finger (checked by the end state).
    await swipe(320)
    if (await page.locator('.columns.shifted').count()) throw new Error('swipe right did not go back')
    await swipe(-320)
    if (!(await page.locator('.columns.shifted').count())) throw new Error('swipe left did not reopen the list')
    if (!(await page.locator('.pane.content h2.setname', { hasText: 'Vårkonsert' }).count())) throw new Error('not the same list')
    // A small sideways wobble while scrolling does nothing.
    await swipe(30)
    if (!(await page.locator('.columns.shifted').count())) throw new Error('a short wobble went back')
    await page.click('.pane.content button.drillback')
    await page.waitForFunction(() => !document.querySelector('.columns')?.classList.contains('shifted'))
  })

  await step('lib_11 columns in edit mode: the song column still scrolls with a swipe', async () => {
    // Enough cards to scroll the column.
    await page.addStyleTag({ content: '.pane.songs ul.scores { padding-bottom: 1400px !important }' })
    await page.evaluate(() => (document.head.lastElementChild.id = 'tallSongs'))
    try {
      // Edit mode on (long press a card and let go without moving), once
      // the previous step's slide back has finished.
      await page.waitForTimeout(500)
      const card = page.locator('.pane.songs ul.scores > li').first()
      const b = await card.boundingBox()
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2)
      await page.mouse.down()
      await page.waitForTimeout(520)
      await page.mouse.up()
      await page.waitForSelector('.library.editing')
      // The long press's card has flown back.
      await page.waitForSelector('.sort-ghost', { state: 'detached' })
      const pane = page.locator('.pane.songs')
      const before = await pane.evaluate((el) => el.scrollTop)
      // A quick vertical swipe on a card scrolls (touch: WebKit pans unless
      // a drag took the touch): no drag may start from it.
      const dragged = await pane.evaluate(async (el) => {
        const card = el.querySelector('ul.scores > li')
        const r = card.getBoundingClientRect()
        const x = r.left + r.width / 2
        const y = r.top + r.height / 2
        const o = { pointerId: 9, isPrimary: true, pointerType: 'touch', bubbles: true }
        card.dispatchEvent(new PointerEvent('pointerdown', { ...o, clientX: x, clientY: y }))
        for (let i = 1; i <= 6; i++) window.dispatchEvent(new PointerEvent('pointermove', { ...o, clientX: x, clientY: y - i * 12 }))
        const lifted = !!document.querySelector('.sort-ghost')
        window.dispatchEvent(new PointerEvent('pointerup', { ...o, clientX: x, clientY: y - 72 }))
        return lifted
      })
      if (dragged) throw new Error('a quick vertical swipe started a drag instead of scrolling')
      await pane.evaluate((el) => el.scrollBy(0, 300))
      await page.waitForTimeout(100)
      if ((await pane.evaluate((el) => el.scrollTop)) <= before) throw new Error('song column did not scroll')
    } finally {
      await page.evaluate(() => document.getElementById('tallSongs')?.remove())
      if (await page.locator('.library.editing').count()) await page.click('button.done')
    }
  })

  await step('lib_11 columns layout (landscape): scores | setlists | list content; drop on the content adds; no columns on a phone', async () => {
    try {
      await page.setViewportSize({ width: H, height: W })
      await page.waitForSelector('.pane.content')
      await page.locator('.pane.lists .rows > li', { hasText: 'Duo' }).locator('button').first().click()
      await page.waitForSelector('.pane.content h2.setname >> text=Duo')
      // The lists column keeps showing the lists.
      if (!(await page.locator('.pane.lists .rows').count())) throw new Error('lists column replaced')
      const n0 = await page.locator('.pane.content ol.setlist > li').count()
      const frames = await longDrag(page.locator('.pane.songs ul.scores > li', { hasText: 'Skannad' }), page.locator('.pane.content'), { steps: 40 })
      checkFrames(frames, 'columns drag to content')
      await page.waitForTimeout(200)
      const n1 = await page.locator('.pane.content ol.setlist > li').count()
      if (n1 !== n0 + 1) throw new Error(`content ${n0} -> ${n1}`)
      await shot('33-columns-landscape')
      if (await page.locator('.library.editing').count()) await page.click('button.done')
      await page.locator('.pane.content ol.setlist > li').last().locator('button.remove').click()
      await page.waitForTimeout(200)
      // Open a piece from the songs column and come back: Duo is still open
      // in the third column.
      await page.locator('.pane.songs ul.scores > li', { hasText: 'Christmas Day' }).locator('button.open').click()
      await page.waitForSelector('main.reader')
      await page.waitForTimeout(400)
      if (await page.locator('.hintbg').count()) await page.locator('.hintbg').click({ position: { x: 5, y: 5 } })
      await page.click('.top button[aria-label="Library"]')
      await page.waitForSelector('.pane.content h2.setname >> text=Duo')
      // A phone has no room for columns: the choice is not offered, the
      // Lists layout shows instead (here with Duo still open).
      await page.setViewportSize({ width: 390, height: 844 })
      await page.waitForTimeout(300)
      if (await layoutBtn('Columns').count()) throw new Error('columns offered on a phone')
      if (await page.locator('.pane').count()) throw new Error('panes on a phone')
      if (!(await layoutBtn('Lists').evaluate((b) => b.classList.contains('on')))) throw new Error('Lists not shown on a phone')
      await page.waitForSelector('h2.setname >> text=Duo')
      await page.click('button.drillback')
      await page.waitForSelector('.rows')
    } finally {
      await page.setViewportSize({ width: W, height: H })
      await page.waitForTimeout(300)
      if (await page.locator('button.drillback').count()) await page.click('button.drillback')
      await layoutBtn('Standard').click()
      await page.waitForSelector('[role=tab] >> text=All scores')
    }
  })

  await step('set_01 open from setlist, next piece', async () => {
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.click('text=Play setlist')
    await page.waitForSelector('.top h2 >> text=Lacrymosa')
    await page.waitForSelector('.pdfhost canvas')
    await page.waitForTimeout(1500)
    await shot('04-reader-pdf')
    await page.click('.top button[aria-label="Next piece"]')
    await page.waitForSelector('.top h2 >> text=Christmas')
    await page.click('.top button[aria-label="Previous piece"]')
    await page.waitForSelector('.top h2 >> text=Lacrymosa')
  })

  await step('perf_02 page turn by tap and key while paused (follow must not snap back)', async () => {
    await page.waitForFunction(() => !/\/0$/.test(document.querySelector('.pageno')?.textContent ?? '/0'))
    const before = await page.locator('.pageno').textContent()
    await page.click('.pageturn.right')
    await page.waitForTimeout(500)
    const a = await page.locator('.pageno').textContent()
    if (parseInt(a) !== parseInt(before) + 1) throw new Error(`tap: ${before} -> ${a}`)
    await page.keyboard.press('ArrowLeft')
    await page.waitForTimeout(500)
    const k = await page.locator('.pageno').textContent()
    if (parseInt(k) !== parseInt(before)) throw new Error(`key: ${a} -> ${k}`)
  })

  await step('perf_03 pitch pipe all + one', async () => {
    await page.click('text=♪ Pitch')
    await page.click('.top button:has-text("Mixer")')
    await page.locator('.strip').nth(2).locator('button.pipe').click()
    const p = await page.evaluate(() => window.__store.pipe)
    if (JSON.stringify(p) !== JSON.stringify(['all', 2])) throw new Error(JSON.stringify(p))
    await shot('05-mixer')
  })

  await step('play_09 choose an instrument per voice and a voice set for the choir', async () => {
    if (!(await page.locator('aside.mixer').count())) await page.locator('.top button:has(svg)').last().click()
    await page.waitForSelector('aside.mixer')
    // One voice: the instrument name on Bas 1's row opens its picker.
    const bas1 = page.locator('.strip', { hasText: 'Bas 1' })
    const mineBefore = await page.locator('.strip.mine').count()
    await bas1.locator('button.inst').click()
    const dlg = page.locator('dialog.instpicker')
    await dlg.waitFor()
    if (!(await dlg.locator('h3').innerText()).includes('Bas 1')) throw new Error('picker for the wrong part')
    if (!(await dlg.locator('.reset').isDisabled())) throw new Error('default offered when it is in use')
    // Church Organ (GM 19): saved for this score, and heard at once.
    await page.evaluate(() => (window.__store.pipe = []))
    await dlg.locator('.opt', { hasText: 'Church Organ' }).first().click()
    await page.waitForFunction(() => window.__store.instrumentCalls?.at(-1)?.[2] === 19 && window.__store.pipe?.includes(2))
    await shot('34-voices')
    // Any instrument, by family: Cello is under Strings.
    await dlg.locator('details').nth(5).locator('summary').click()
    await dlg.locator('details').nth(5).locator('.opt', { hasText: 'Cello' }).click()
    await page.waitForFunction(() => window.__store.instrumentCalls.at(-1)[2] === 42)
    await dlg.locator('.opt', { hasText: 'Church Organ' }).first().click()
    await page.waitForFunction(() => window.__store.instrumentCalls.at(-1)[2] === 19)
    await page.keyboard.press('Escape')
    await dlg.waitFor({ state: 'detached' })
    if (!(await bas1.locator('button.inst').evaluate((b) => b === document.activeElement))) throw new Error('focus not back on the instrument')
    if (!(await bas1.innerText()).includes('Church Organ')) throw new Error('strip not updated')
    if ((await page.locator('.strip.mine').count()) !== mineBefore) throw new Error('choosing an instrument changed my part')
    // Moving a volume afterwards must not forget the instrument.
    await bas1.locator('input[type=range]').fill('-6')
    await page.waitForTimeout(500)
    if ((await page.evaluate(() => window.__store.settings['1:Lacrymosa'].programs?.[2])) !== 19) throw new Error('instrument lost when the mix was saved')
    await bas1.locator('input[type=range]').fill('0')
    // Back to the default.
    await bas1.locator('button.inst').click()
    await dlg.locator('.reset').click()
    await page.waitForFunction(() => window.__store.instrumentCalls.at(-1)[2] === null)
    await dlg.locator('.done').click()
    if (!(await bas1.innerText()).includes('Cello')) throw new Error('default not shown')
    // On a phone the row and the picker fit, and the targets are big enough.
    const size = page.viewportSize()
    await page.setViewportSize({ width: 390, height: 844 })
    // Wait for the phone layout: before it, the last such button is Export.
    await page.waitForSelector('.reader.phone')
    if (!(await page.locator('.practicesheet').count())) await page.locator('.reader.phone button.icon[aria-expanded]', { hasText: '⌃' }).click()
    await page.waitForSelector('.practicesheet .strip button.inst')
    await page.locator('.strip button.inst').first().scrollIntoViewIfNeeded()
    await shot('34-voices-iphone-row')
    const small = await page.locator('.strip button.name, .strip button.inst').evaluateAll((bs) => bs.map((b) => b.getBoundingClientRect()).filter((r) => r.height < 27 || r.right > innerWidth).length)
    if (small) throw new Error(small + ' targets too small or off screen')
    await page.locator('.strip button.inst').first().click()
    await dlg.waitFor()
    await page.waitForTimeout(300)
    await shot('34-voices-iphone')
    const box = await dlg.boundingBox()
    if (box.x < 0 || box.x + box.width > 390 || box.y < 0 || box.y + box.height > 844) throw new Error('picker off screen ' + JSON.stringify(box))
    await dlg.locator('.done').click()
    await page.locator('.practicesheet .sheethead button').click()
    await page.setViewportSize(size)
    await page.waitForSelector('.reader:not(.phone)')
    await page.waitForTimeout(300)
    if (!(await page.locator('aside.mixer').count())) await page.locator('.top button:has(svg)').last().click()
    await page.click('aside.mixer button.vstoggle')
    await page.waitForSelector('.vsbar select')
    // A whole voice set: Choir aahs for every voice; the score reopens with it.
    await page.locator('.vsbar select').selectOption('choir-aahs')
    await page.waitForFunction(() => [...document.querySelectorAll('.strip .inst')].every((e) => e.textContent.trim() === 'Choir Aahs'))
    // Make it the default for male choirs, and save the current mix as an own set.
    await page.click('.vsbar button:has-text("Make default")')
    if ((await page.evaluate(() => window.__store.defaultMale)) !== 'choir-aahs') throw new Error('default not saved')
    await page.click('.vsbar button:has-text("Save as set")')
    await page.waitForSelector('.dlg input')
    await page.fill('.dlg input', 'Vår TTBB')
    await page.click('.dlg button.primary')
    await page.waitForFunction(() => (window.__store.ownSets ?? []).some((v) => v.name_en === 'Vår TTBB' && v.roles.tenor?.length === 2))
    // Back to Classic for the steps that follow.
    await page.locator('.vsbar select').selectOption('classic')
    await page.waitForTimeout(300)
  })

  await step('play_04 custom preset saved per score', async () => {
    await page.locator('.strip').nth(0).locator('button.m').click()
    await page.click('text=Save mix')
    await page.fill('.dlg input', 'Utan T1')
    await page.click('.dlg button.primary')
    await page.waitForTimeout(600)
    const s = await page.evaluate(() => window.__store.settings['1:Lacrymosa'])
    if (!s || s.presets[0]?.name !== 'Utan T1' || !s.presets[0].strips[0].mute) throw new Error(JSON.stringify(s))
    await page.click('.top button:has-text("Hide mixer")')
  })

  await step('view_02 page modes', async () => {
    for (const m of ['two', 'half', 'scroll', 'single']) {
      await page.click('.top button:has-text("•••")')
      await page.selectOption('.popover.more select.pagemodesel', m)
      await page.click('.top button:has-text("•••")')
      await page.waitForTimeout(900)
      await shot('06-mode-' + m)
      if (m === 'half') {
        await page.click('.pageturn.right')
        await page.waitForSelector('.halfover')
        await shot('06-mode-half-turned')
      }
    }
  })

  await step('ann_01 annotate: pen stroke, stamp, undo, layer', async () => {
    await page.click('.top button:has-text("Annotate")')
    await page.waitForSelector('.annbar')
    const svg = page.locator('svg.annot').first()
    const b = await svg.boundingBox()
    // Start inside bar 1 of the fixture's measure map, so the stroke lands
    // on a bar whatever the score's layout (title space, indents).
    const m0 = await page.evaluate(() => window.__boxes?.[0] ?? null)
    const sx = m0 ? b.x + b.width * (m0.x + m0.w * 0.2) : b.x + 100
    const sy = m0 ? b.y + b.height * (m0.y + m0.h * 0.4) : b.y + 200
    await page.mouse.move(sx, sy)
    await page.mouse.down()
    for (let i = 1; i <= 10; i++) await page.mouse.move(sx + i * 15, sy + i * 3)
    await page.mouse.up()
    await page.click('.annbar button:has-text("Stamp")')
    await page.click('.annbar .stamps button:has-text("mf")')
    await page.mouse.click(b.x + 300, b.y + 300)
    await page.waitForTimeout(300)
    await shot('07-annotated')
    let d = await page.evaluate(() => window.__store.ann)
    if (d.items.length !== 2 || !('Ink' in d.items[0].item) || d.items[1].item.Stamp.kind !== 'Mf') throw new Error(JSON.stringify(d.items.map((i) => Object.keys(i.item))))
    if (d.items[0].item.Ink.points.length < 5) throw new Error('few points')
    await page.click('.annbar button[aria-label="Undo"]')
    await page.waitForTimeout(200)
    d = await page.evaluate(() => window.__store.ann)
    if (d.items.length !== 1) throw new Error('undo')
    const lines = await page.locator('svg.annot line').count()
    if (lines < 5) throw new Error('ink not drawn: ' + lines)
    await page.click('.annbar button:has-text("Layer")')
    await page.click('text=New layer')
    await page.fill('.dlg input', 'Dirigent')
    await page.click('.dlg button.primary')
    await page.waitForTimeout(300)
    d = await page.evaluate(() => window.__store.ann)
    if (d.layers.length !== 2) throw new Error('layer')
    if (!(await page.locator('.layers').count())) await page.click('.annbar button:has-text("Layer")')
    await page.locator('.layers input[type=checkbox]').first().uncheck()
    await page.waitForTimeout(300)
    const after = await page.locator('svg.annot line').count()
    if (after !== 0) throw new Error('hidden layer still drawn ' + after)
    await page.locator('.layers input[type=checkbox]').first().check()
    if (await page.locator('.layers').count()) await page.click('.annbar button:has-text("Layer")')
    await page.click('.top button:has-text("Done")')
  })

  await step('ann_04 ink on PDF bar is bar-anchored', async () => {
    // The pen stroke drawn on the PDF earlier landed on a bar (measure map).
    let d = await page.evaluate(() => window.__store.ann)
    const ink = d.items.find((a) => 'Ink' in a.item)
    if (!ink || !('Measure' in ink.anchor)) throw new Error('PDF stroke not bar-anchored: ' + JSON.stringify(ink?.anchor))
  })

  await step('ann_04 draw on notation, survives reflow', async () => {
    await page.click('.seg button:has-text("Notation")')
    await page.waitForSelector('.score svg g.measure', { timeout: 20000 })
    await page.waitForTimeout(800)
    await page.click('.top button:has-text("Annotate")')
    await page.waitForSelector('.annbar')
    await page.click('.annbar button:has-text("Pen")')
    // Draw across the middle of the 3rd bar on the page.
    const bar = page.locator('.score svg g.measure').nth(2)
    const bb = await bar.boundingBox()
    const y = bb.y + bb.height * 0.5
    await page.mouse.move(bb.x + bb.width * 0.2, y)
    await page.mouse.down()
    for (let i = 1; i <= 8; i++) await page.mouse.move(bb.x + bb.width * (0.2 + i * 0.075), y + (i % 2) * 4)
    await page.mouse.up()
    await page.waitForTimeout(300)
    let d = await page.evaluate(() => window.__store.ann)
    const it = d.items[d.items.length - 1]
    if (!('Measure' in it.anchor)) throw new Error('not bar-anchored ' + JSON.stringify(it.anchor))
    const m = it.anchor.Measure.measure
    const check = async (label) => {
      // Stroke bbox vs. its bar's bbox on screen.
      const res = await page.evaluate((id) => {
        const lines = document.querySelectorAll(`.score svg.annot g[data-ann="${id}"] line`)
        if (!lines.length) return { err: 'no ink drawn' }
        let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity
        for (const l of lines) {
          const r = l.getBoundingClientRect()
          x0 = Math.min(x0, r.left); x1 = Math.max(x1, r.right); y0 = Math.min(y0, r.top); y1 = Math.max(y1, r.bottom)
        }
        const bars = document.querySelectorAll('.score svg g.measure')
        return { x0, x1, y0, y1, bars: [...bars].map((b) => { const r = b.getBoundingClientRect(); return [r.left, r.right, r.top, r.bottom] }) }
      }, it.id)
      if (res.err) throw new Error(label + ': ' + res.err)
      const cx = (res.x0 + res.x1) / 2, cy = (res.y0 + res.y1) / 2
      // The smallest bar box holding the centre: a bar's box can include
      // text that runs far past it (Lacrymosa's lyric line in bar 1).
      let inBar = -1
      res.bars.forEach(([l, r, t, b], i) => {
        if (cx >= l && cx <= r && cy >= t && cy <= b && (inBar < 0 || (r - l) * (b - t) < (res.bars[inBar][1] - res.bars[inBar][0]) * (res.bars[inBar][3] - res.bars[inBar][2]))) inBar = i
      })
      return { cx, cy, inBar, w: res.x1 - res.x0 }
    }
    const before = await check('before')
    await shot('12-notation-ink')
    // Reflow: open the mixer (narrower pane), notation is engraved again.
    await page.click('.top button:has-text("Mixer")')
    await page.waitForTimeout(2500)
    const after = await check('after')
    await shot('13-notation-ink-reflowed')
    const barIdAfter = await page.evaluate((m) => {
      const bars = [...document.querySelectorAll('.score svg g.measure')]
      return bars.map((b) => b.getAttribute('data-id'))
    }, m)
    if (after.inBar < 0) throw new Error('stroke left its bar after reflow ' + JSON.stringify(after))
    if (before.inBar !== 2) throw new Error('stroke not on bar 3 before: ' + before.inBar)
    console.log('     stroke centre in bar', before.inBar, '->', after.inBar, 'width', Math.round(before.w), '->', Math.round(after.w))
    await page.click('.top button:has-text("Hide mixer")')
    await page.waitForTimeout(1500)
    // Erase it on the notation.
    await page.click('.annbar button:has-text("Eraser")')
    const bb2 = await page.locator('.score svg g.measure').nth(2).boundingBox()
    await page.mouse.move(bb2.x + bb2.width * 0.2, bb2.y + bb2.height * 0.5)
    await page.mouse.down()
    for (let i = 1; i <= 10; i++) await page.mouse.move(bb2.x + bb2.width * (0.2 + i * 0.07), bb2.y + bb2.height * 0.5)
    await page.mouse.up()
    await page.waitForTimeout(300)
    d = await page.evaluate(() => window.__store.ann)
    if (d.items.some((a) => a.id === it.id)) throw new Error('eraser missed bar-anchored ink')
    await page.click('.annbar button[aria-label="Undo"]')
    await page.waitForTimeout(300)
    d = await page.evaluate(() => window.__store.ann)
    if (!d.items.some((a) => a.id === it.id)) throw new Error('undo of erase failed')
    // The same stroke on the original page (measure map).
    await page.click('.top button:has-text("Done")')
    await page.click('.seg button:has-text("Original")')
    await page.waitForTimeout(1500)
    await shot('14-notation-ink-on-pdf')
  })

  await step('view_04 transpose + hide part (notation)', async () => {
    await page.click('.seg button:has-text("Notation")')
    await page.waitForSelector('.score svg', { timeout: 20000 })
    await page.click('.top button:has-text("•••")')
    await page.click('.popover.more button[aria-label="+1"]')
    await page.waitForTimeout(1500)
    const tr = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'open_score').pop()[1].transpose)
    if (tr !== 1) throw new Error('transpose arg ' + tr)
    await page.waitForSelector('.score svg', { timeout: 20000 })
    if (!(await page.locator('.popover.more').count())) await page.click('.top button:has-text("•••")')
    // Staves per system: fewer parts fit more systems on a page.
    const before = await page.evaluate(() => document.querySelector('.score svg g.system')?.querySelectorAll('g.staff').length ?? 0)
    await page.locator('.popover.more .check input').first().uncheck()
    await page.waitForTimeout(2500)
    await page.click('.top button:has-text("•••")')
    const after = await page.evaluate(() => document.querySelector('.score svg g.system')?.querySelectorAll('g.staff').length ?? 0)
    await shot('08-notation-hidden')
    if (!(after < before)) throw new Error(`staves ${before} -> ${after}`)
    const s = await page.evaluate(() => window.__store.settings['1:Lacrymosa'])
    if (s.transpose !== 1 || s.hidden_parts[0] !== 0) throw new Error(JSON.stringify(s))
  })

  await step('play_04 settings restored on reopen', async () => {
    await page.click('.top button[aria-label="Library"]')
    await page.waitForSelector('text=New setlist')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).locator('button.open').click()
    await page.waitForSelector('.top h2')
    await page.waitForTimeout(1500)
    const last = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'open_score').pop()[1])
    if (last.transpose !== 1) throw new Error('transpose not restored')
    const view = await page.locator('.top .seg button.on').first().textContent()
    if (!/Notation/.test(view)) throw new Error('view not restored: ' + view)
  })

  await step('perf_01 performance mode locks editing, big turn zones', async () => {
    await page.click('.top button:has-text("Original")')
    await page.waitForTimeout(800)
    await page.click('.top button:has-text("Annotate")')
    await page.waitForSelector('.annbar')
    await page.click('.modeswitch button:has-text("Performance")')
    await page.waitForSelector('.perfexit')
    await shot('09-performance')
    // Annotation tools gone, overlay not drawable: no accidental ink.
    if (await page.locator('.annbar').count()) throw new Error('annotation toolbar visible in performance mode')
    const active = await page.locator('svg.annot.active').count()
    if (active) throw new Error('ink layer accepts drawing in performance mode')
    const before = (await page.evaluate(() => window.__store.ann.items.length))
    const vp = page.viewportSize()
    await page.mouse.move(vp.width * 0.5, vp.height * 0.5)
    await page.mouse.down()
    await page.mouse.move(vp.width * 0.55, vp.height * 0.55)
    await page.mouse.up()
    if ((await page.evaluate(() => window.__store.ann.items.length)) !== before) throw new Error('stroke added in performance mode')
    // Turn zones cover at least a third of the width each side.
    const z = await page.locator('.turnzone.right').boundingBox()
    if (z.width < vp.width * 0.3) throw new Error('turn zone too small ' + z.width)
    const p0 = await page.locator('.pageno').textContent()
    await page.locator('.turnzone.right').click()
    await page.waitForTimeout(400)
    const p1 = await page.locator('.pageno').textContent()
    if (parseInt(p1) !== parseInt(p0) + 1) throw new Error(`turn zone: ${p0} -> ${p1}`)
    await page.click('.perfexit')
  })

  await step('perf_07 practice and performance modes: small controls, step and jump through pages and pieces', async () => {
    // A setlist of two pieces, opened from the library (added beside the
    // others, removed again at the end).
    await page.evaluate(() => {
      window.__store.setlists = [...window.__store.setlists, { id: 'gig', name: 'Gig', items: [
        { kind: 'score', score: '1:Lacrymosa', start_page: null },
        { kind: 'score', score: '1:Christmas', start_page: null },
      ] }]
    })
    const wasOpen = await page.locator('.top h2').innerText().catch(() => '')
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    await page.click('[role=tab] >> text=Gig')
    await page.locator('ol.setlist > li').first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    // Practice: rehearsal controls are there.
    const mode = page.locator('.modeswitch')
    if (!(await mode.locator('button[aria-pressed="true"]:has-text("Practice")').count())) throw new Error('not in practice mode')
    if (!(await page.locator('.transport').isVisible())) throw new Error('no transport in practice')
    await mode.locator('button:has-text("Performance")').click()
    await page.waitForSelector('.perfbar')
    await shot('53-performance-bar')
    // Performance: no rehearsal controls, a small bar.
    for (const sel of ['.transport', '.top', '.mixer']) if (await page.locator(sel).isVisible().catch(() => false)) throw new Error(sel + ' visible in performance')
    const bar = await page.locator('.perfbar').boundingBox()
    const vp = page.viewportSize()
    if (bar.height > 72 || bar.width > vp.width * 0.9) throw new Error('performance bar is not small: ' + JSON.stringify(bar))
    const pg = async () => (await page.locator('.perfbar select[aria-label="Go to page"] option:checked').innerText()).trim()
    const pgsel = async () => (await page.locator('.perfbar select[aria-label="Go to page"] option:checked').innerText()).trim()
    if (!/^1\s*\/\s*5$/.test(await pgsel())) throw new Error('page indicator ' + (await pgsel()))
    await page.click('.perfbar button[aria-label="Next page"]')
    await page.waitForTimeout(300)
    if (!/^2\s*\//.test(await pg())) throw new Error('next page: ' + (await pg()))
    // Jump to a chosen page.
    await page.selectOption('.perfbar select[aria-label="Go to page"]', '4')
    await page.waitForTimeout(300)
    if (!/^4\s*\//.test(await pg())) throw new Error('jump to page: ' + (await pg()))
    await page.click('.perfbar button[aria-label="Previous page"]')
    await page.waitForTimeout(300)
    if (!/^3\s*\//.test(await pg())) throw new Error('previous page: ' + (await pg()))
    // Pieces in the setlist: next piece, and jump back to the first.
    const piece = () => page.evaluate(() => document.querySelector('.perfbar select[aria-label="Go to piece"]')?.selectedOptions[0]?.textContent ?? '')
    if (!(await piece()).startsWith('1/2')) throw new Error('piece position missing: ' + (await piece()))
    await page.click('.perfbar button[aria-label="Next piece"]')
    await page.waitForFunction(() => document.querySelector('.perfbar select[aria-label="Go to piece"]')?.selectedOptions[0]?.textContent.startsWith('2/2'))
    if (!(await page.locator('.perfbar').isVisible())) throw new Error('left performance mode on next piece')
    await page.selectOption('.perfbar select[aria-label="Go to piece"]', '0')
    await page.waitForFunction(() => document.querySelector('.perfbar select[aria-label="Go to piece"]')?.selectedOptions[0]?.textContent.startsWith('1/2'))
    // Back to practice: rehearsal controls return.
    await page.click('.perfbar button:has-text("Practice")')
    await page.waitForSelector('.transport')
    if (await page.locator('.perfbar').count()) throw new Error('performance bar left in practice')
    // Leave things as the later steps expect: no Gig list, the same score open.
    await page.evaluate(() => {
      window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'gig')
      document.activeElement?.blur()
    })
    await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores').catch(() => {})
    const title = wasOpen.split('·')[0].trim() || 'Lacrymosa'
    await page.locator('ul.scores > li', { hasText: title }).first().locator('button.open').click()
    await page.waitForSelector('.top h2')
    await page.waitForTimeout(800)
  })

  await step('perf_02 pedal keys are configurable', async () => {
    await page.click('.top button:has-text("•••")')
    await page.click('.popover.more button:has-text("Pedal")')
    // Make ArrowDown do nothing, then check it no longer turns.
    const sel = page.locator('.popover.more .pedals label', { hasText: 'ArrowDown' }).locator('select')
    await sel.selectOption('none')
    await page.click('.top button:has-text("•••")')
    const p0 = await page.locator('.pageno').textContent()
    await page.keyboard.press('ArrowDown')
    await page.waitForTimeout(300)
    if ((await page.locator('.pageno').textContent()) !== p0) throw new Error('ArrowDown still turns after setting None')
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('cantor.pedals')))
    if (saved.ArrowDown !== 'none') throw new Error('pedal map not saved')
  })

  await step('set_02 share setlist as bundle, lib_09 as forScore set', async () => {
    await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.click('button:has-text("Share: ChoirBird")')
    await page.click('.libbar button:has-text("forScore")')
    await page.waitForTimeout(300)
    const ex = await page.evaluate(() => window.__store.exports)
    const kinds = ex.map((e) => e[0]).join(',')
    if (!/setlist/.test(kinds) || !/4ss/.test(kinds)) throw new Error('exports ' + kinds)
    await page.click('[role=tab] >> text=All scores')
  })

  // COND-02: instructions are written in ConductorBird; these steps run as it.
  const setEdition = async (e) => {
    await page.evaluate((v) => sessionStorage.setItem('__edition', v), e)
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await page.waitForFunction((v) => document.querySelector('header h1')?.textContent === (v === 'conductor' ? 'ConductorBird' : 'ChoirBird'), e)
  }
  // COND-23: ConductorBird's choir actions are in the native Conductor menu; a
  // chosen item reaches the page as a `conductor-action` event.
  const menu = (a) => page.evaluate((x) => window.__emit('conductor-action', x), a)
  await step('cond_02 ConductorBird shows its own name and its C-and-bird mark: library, About, help; ChoirBird keeps its own', async () => {
    await setEdition('conductor')
    const mark = await page.getAttribute('header img.mark', 'src')
    if (mark !== '/conductorbird-mark.svg') throw new Error('library mark ' + mark)
    const pill = await page.getAttribute('header button.aboutbtn', 'aria-label')
    if (pill !== 'About ConductorBird') throw new Error('About pill ' + pill)
    await page.click('header button.aboutbtn')
    if ((await page.getAttribute('.about img', 'src')) !== '/conductorbird-mark.svg') throw new Error('About mark')
    const about = await page.locator('.about').innerText()
    if (!about.includes('ConductorBird') || /ChoirBird shows your scores/.test(about)) throw new Error('About text: ' + about.slice(0, 200))
    await page.locator('.about button', { hasText: 'Close' }).first().click()
    // The help that both editions share names the running one.
    const help = await page.evaluate(async () => {
      const m = await import('/src/lib/helpText.ts')
      return JSON.stringify(m.helpTopics('en', { platform: 'mac', conductor: true }))
    })
    const stray = help.match(/[^.]{0,60}ChoirBird (offers|refuses)[^.]{0,20}/)
    if (stray) throw new Error('ConductorBird help says: ' + stray[0])
    // The mark image exists.
    const ok = await page.evaluate(async () => (await fetch('/conductorbird-mark.svg')).ok)
    if (!ok) throw new Error('conductorbird-mark.svg missing')
    await setEdition('choir')
    if ((await page.getAttribute('header img.mark', 'src')) !== '/choirbird-mark.svg') throw new Error('ChoirBird lost its mark')
    if ((await page.getAttribute('header button.aboutbtn', 'aria-label')) !== 'About ChoirBird') throw new Error('ChoirBird About pill')
  })
  await step('cond_25 ConductorBird asks before it updates: Later, Skip this version, Update now; nothing downloads before yes', async () => {
    await page.evaluate(() => {
      window.__store.update = { enabled: true, offer: { version: '1.2.8', current: '1.2.7', notes: 'Faster note editing\nFixes for the register' } }
      window.__store.updateChecks = []
    })
    await setEdition('conductor')
    // The automatic check at start asks, in the page's language.
    const dlg = page.locator('.dlg[role=dialog]')
    await dlg.waitFor({ timeout: 6000 })
    const text = await dlg.innerText()
    if (!text.includes('ConductorBird 1.2.8 is available. You have 1.2.7.')) throw new Error('question: ' + text)
    if (!text.includes('Faster note editing') || !text.includes('Fixes for the register')) throw new Error('notes missing: ' + text)
    const checks = await page.evaluate(() => window.__store.updateChecks)
    if (!checks.some((c) => c.manual === false && c.lang === 'en')) throw new Error('no automatic check: ' + JSON.stringify(checks))
    const labels = await dlg.locator('button').allInnerTexts()
    if (labels.join('|') !== 'Later|Skip this version|Update now') throw new Error('buttons ' + labels.join('|'))
    // Later: nothing is downloaded, nothing remembered.
    await dlg.locator('button', { hasText: 'Later' }).click()
    await dlg.waitFor({ state: 'detached' })
    let u = await page.evaluate(() => window.__store.update)
    if (u.installs || u.skipped) throw new Error('Later did something: ' + JSON.stringify(u))
    // Skip this version: remembered; the next automatic check stays quiet.
    await page.evaluate(() => window.__emit('check-updates', null))
    await dlg.waitFor()
    await dlg.locator('button', { hasText: 'Skip this version' }).click()
    await dlg.waitFor({ state: 'detached' })
    u = await page.evaluate(() => window.__store.update)
    if (u.skipped !== '1.2.8' || u.installs) throw new Error('skip: ' + JSON.stringify(u))
    await page.evaluate(() => (window.__store.updateChecks = []))
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await page.waitForFunction(() => window.__store.updateChecks?.length >= 1, null, { timeout: 6000 })
    await page.waitForTimeout(300)
    if (await dlg.count()) throw new Error('a skipped version was offered again at start')
    // From the menu it is offered anyway; Update now installs and says so.
    await page.evaluate(() => window.__emit('check-updates', null))
    await dlg.waitFor()
    await dlg.locator('button', { hasText: 'Update now' }).click()
    await page.waitForSelector('.notice >> text=Installing ConductorBird 1.2.8')
    u = await page.evaluate(() => window.__store.update)
    if (u.installs !== 1) throw new Error('installs ' + u.installs)
    // Nothing newer: the menu says so.
    await page.evaluate(() => {
      window.__store.update.offer = null
      window.__emit('check-updates', null)
    })
    await page.waitForSelector('.notice >> text=You have the newest version of ConductorBird (1.2.7).')
    await page.evaluate(() => {
      window.__store.update = null
    })
    await setEdition('choir')
  })
  await step('desk_01 ChoirBird for Mac also asks before it updates, in its own name', async () => {
    await page.evaluate(() => {
      window.__store.update = { enabled: true, offer: { version: '1.2.8', current: '1.2.7', notes: '' } }
    })
    await page.evaluate(() => window.__emit('check-updates', null))
    const dlg = page.locator('.dlg[role=dialog]')
    await dlg.waitFor({ timeout: 6000 })
    const text = await dlg.innerText()
    if (!text.includes('ChoirBird 1.2.8 is available. You have 1.2.7. Download and install it now? ChoirBird restarts')) throw new Error('question: ' + text)
    if (text.includes('ConductorBird')) throw new Error('ConductorBird named in ChoirBird: ' + text)
    await dlg.locator('button', { hasText: 'Later' }).click()
    await dlg.waitFor({ state: 'detached' })
    const u = await page.evaluate(() => window.__store.update)
    if (u.installs || u.skipped) throw new Error('Later did something: ' + JSON.stringify(u))
    await page.evaluate(() => {
      window.__store.update = null
    })
  })
  await step('set_03 instructions per score: write, bar reference jumps, member gets their part', async () => {
    await setEdition('conductor')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    if (await page.locator('.inspanel').count()) throw new Error('panel open with no instructions')
    await page.click('.top button[aria-label="Instructions"]')
    await page.click('.inspanel button:has-text("Edit")')
    await page.fill('.inspanel textarea', 'Breathe before m. 3.\n\n**Piano** from bar 2, see [notes](https://example.org).')
    await page.fill('.inspanel input[aria-label="Name or group"]', 'Bo')
    await page.locator('.inspanel select[aria-label="Part"]').selectOption('Tenor 1')
    await page.click('.inspanel button:has-text("Save")')
    await page.waitForSelector('.inspanel .barref')
    const saved = await page.evaluate(() => window.__store.instructions['1:Lacrymosa'])
    if (!saved.text.includes('m. 3') || saved.parts[0].who !== 'Bo' || saved.parts[0].part !== 'Tenor 1') throw new Error('saved ' + JSON.stringify(saved))
    if ((await page.locator('.inspanel .ins p').count()) !== 2) throw new Error('paragraphs')
    if ((await page.locator('.inspanel .ins strong', { hasText: 'Piano' }).count()) !== 1) throw new Error('bold')
    const href = await page.locator('.inspanel .ins a').getAttribute('href')
    if (href !== 'https://example.org') throw new Error('link ' + href)
    if ((await page.locator('.inspanel .barref').count()) !== 2) throw new Error('bar refs')
    // "m. 3" seeks to bar 3 (mock: 2 s per bar, so 4 s).
    await page.click('.inspanel .barref >> text=m. 3')
    await page.waitForTimeout(200)
    const seek = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'seek').at(-1))
    if (!seek || seek[1].seconds !== 4) throw new Error('seek ' + JSON.stringify(seek))
    // Pick "I am Bo": the part is named and marked in the mixer.
    await page.locator('.inspanel label:has-text("I am") select').selectOption('Bo')
    await page.waitForSelector('.inspanel >> text=Your part: Tenor 1')
    if ((await page.evaluate(() => window.__store.member)) !== 'Bo') throw new Error('member not saved')
    if (!(await page.locator('aside.mixer').count())) await page.click('.top button[aria-label="Mixer"]')
    await page.waitForSelector('.strip.hinted')
    if ((await page.locator('.strip.hinted .label').textContent()).trim() !== 'Tenor 1') throw new Error('wrong part marked')
    await shot('40-instructions')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('set_03 setlist instructions on the setlist page', async () => {
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.click('.setins button:has-text("Edit")')
    await page.fill('.setins textarea', 'Meet at **17.30**. Black clothes.')
    await page.click('.setins button:has-text("Save")')
    await page.waitForSelector('.setins strong >> text=17.30')
    const sl = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert'))
    if (sl.instructions !== 'Meet at **17.30**. Black clothes.') throw new Error('set instructions ' + sl.instructions)
  })

  await step('set_05 note per setlist item, shown in the list and the reader', async () => {
    const first = page.locator('ol.setlist > li').first()
    await first.locator('button.notebtn').click()
    await page.waitForSelector('.dlg input')
    await page.fill('.dlg input', 'Start at bar 9')
    await page.click('.dlg button.primary')
    await page.waitForSelector('ol.setlist .itemnote >> text=Start at bar 9')
    const it = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').items[0])
    if (it.note !== 'Start at bar 9') throw new Error('note ' + JSON.stringify(it))
    await shot('41-setlist-instructions')
    // Opening the set shows set instructions, the item note and the piece's own.
    await page.click('text=Play setlist')
    await page.waitForSelector('.inspanel')
    const txt = await page.locator('.inspanel').innerText()
    for (const want of ['Meet at', 'Start at bar 9', 'Breathe before']) if (!txt.includes(want)) throw new Error('panel lacks ' + want)
    if (!(await page.locator('.inspanel .barref >> text=bar 9').count())) throw new Error('note bar ref')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('set_01 add scores from inside a setlist: search, pick several in order, import new', async () => {
    await page.evaluate(() => {
      window.__store.setlists.push({ id: 'inne', name: 'Inifrån', items: [] })
    })
    await page.reload()
    await page.click('[role=tab] >> text=Inifrån')
    // An empty list offers the picker right in the empty message.
    await page.click('.setlist .empty button.addscores')
    await page.waitForSelector('.addsheet')
    const offered = await page.locator('.addsheet .pick .title').allInnerTexts()
    if (!offered.includes('Lacrymosa') || !offered.includes('Christmas Day')) throw new Error('offered ' + offered)
    // Search narrows the list; picks are kept in the order tapped.
    await page.fill('.addsheet input[type=search]', 'lacry')
    if ((await page.locator('.addsheet .pick li').count()) !== 1) throw new Error('search did not narrow')
    await page.locator('.addsheet .pick label', { hasText: 'Lacrymosa' }).click()
    await page.fill('.addsheet input[type=search]', '')
    await page.locator('.addsheet .pick label', { hasText: 'Christmas Day' }).click()
    // Importing from here adds the new score to the picks.
    await page.setInputFiles('.addsheet input[type=file]', { name: 'Ny psalm.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4 ny') })
    await page.locator('.addsheet .note', { hasText: '1 imported and picked.' }).waitFor()
    await page.click('.addsheet button:has-text("Add (3)")')
    await page.waitForSelector('.addsheet', { state: 'detached' })
    const items = await page.evaluate(() => window.__store.setlists.find((s) => s.id === 'inne').items.map((i) => i.score))
    if (JSON.stringify(items) !== '["1:Lacrymosa","1:Christmas","1:Ny psalm"]') throw new Error('items ' + JSON.stringify(items))
    if ((await page.locator('ol.setlist > li').count()) !== 3) throw new Error('not shown')
    // The bar button marks what is already in the list; Escape closes without adding.
    await page.click('.libbar button.addscores')
    await page.waitForSelector('.addsheet')
    const marked = await page.locator('.addsheet .pick label', { hasText: 'Already in the setlist' }).count()
    if (marked !== 3) throw new Error('marked ' + marked)
    await shot('set-01-add-scores')
    await page.keyboard.press('Escape')
    await page.waitForSelector('.addsheet', { state: 'detached' })
    await page.evaluate(() => {
      window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'inne')
      window.__store.added = (window.__store.added ?? []).filter((s) => s.file !== '1:Ny psalm')
    })
    await page.reload()
  })

  await step('set_01 rename a setlist; delete it and only the scores no other setlist has', async () => {
    await page.click('[role=tab] >> text=All scores')
    // Two throwaway lists: "Gamla" has a score only it uses (Tillfällig)
    // plus Lacrymosa, which Vårkonsert also has; "Tom" has only Lacrymosa.
    await page.evaluate(() => {
      window.__addScore({ file: '1:Temp', title: 'Tillfällig', playable: false, pdf: true, user: true })
      const it = (score) => ({ kind: 'score', score, start_page: null, note: '' })
      window.__store.setlists.push({ id: 'old', name: 'Gamla', items: [it('1:Temp'), it('1:Lacrymosa'), it('0:Demo')] })
      window.__store.setlists.push({ id: 'tom', name: 'Tom', items: [it('1:Lacrymosa')] })
    })
    await page.reload()
    await page.waitForSelector('[role=tab] >> text=Gamla')
    // Rename.
    await page.click('[role=tab] >> text=Gamla')
    await page.click('.libbar button:has-text("Rename")')
    await page.waitForSelector('.dlg input')
    if ((await page.inputValue('.dlg input')) !== 'Gamla') throw new Error('rename starts from the old name')
    await page.fill('.dlg input', '  Höstkonsert  ')
    await page.click('.dlg button.primary')
    await page.waitForSelector('h2.setname >> text=Höstkonsert')
    const names = await page.evaluate(() => window.__store.setlists.map((s) => s.name))
    if (!names.includes('Höstkonsert') || names.includes('Gamla')) throw new Error('names ' + names)
    // On a phone (found on the Galaxy S10, 411 px) every setlist action is on screen.
    const vp = page.viewportSize()
    await page.setViewportSize({ width: 393, height: 852 })
    await page.waitForTimeout(200)
    const off = await page.evaluate(() =>
      [...document.querySelectorAll('.libbar button')]
        .filter((b) => b.getBoundingClientRect().right > innerWidth + 0.5)
        .map((b) => b.textContent.trim()),
    )
    await page.setViewportSize(vp)
    if (off.length) throw new Error('off screen on a phone: ' + off.join(', '))
    // Delete: the question lists only Tillfällig (Lacrymosa is in other lists, the demo is bundled).
    await page.click('.libbar button:has-text("Delete")')
    await page.waitForSelector('.dlg .details')
    const listed = await page.locator('.dlg .details li').allInnerTexts()
    if (JSON.stringify(listed) !== '["Tillfällig"]') throw new Error('offered ' + JSON.stringify(listed))
    // Cancel keeps everything.
    await page.click('.dlg button:has-text("Cancel")')
    if (!(await page.evaluate(() => window.__store.setlists.some((s) => s.id === 'old')))) throw new Error('cancel deleted')
    await page.click('.libbar button:has-text("Delete")')
    await page.click('.dlg button:has-text("Setlist and scores (1)")')
    await page.waitForFunction(() => !window.__store.setlists.some((s) => s.id === 'old'))
    const gone = await page.evaluate(() => window.__store.deletedScores)
    if (JSON.stringify(gone) !== '["1:Temp"]') throw new Error('deleted ' + JSON.stringify(gone))
    await page.click('[role=tab] >> text=All scores')
    if (await page.locator('ul.scores > li', { hasText: 'Tillfällig' }).count()) throw new Error('score still shown')
    if (!(await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).count())) throw new Error('shared score deleted')
    // A list whose scores are all elsewhere gets the plain question and keeps them.
    await page.click('[role=tab] >> text=Tom')
    await page.click('.libbar button:has-text("Delete")')
    await page.waitForSelector('.dlg')
    if (await page.locator('.dlg .details').count()) throw new Error('nothing to offer, yet a list')
    await page.click('.dlg button.primary')
    await page.waitForFunction(() => !window.__store.setlists.some((s) => s.id === 'tom'))
    if ((await page.evaluate(() => window.__store.deletedScores)).length !== 1) throw new Error('plain delete removed scores')
  })

  await step('set_04 a received set opens with its instructions and offers practise my part', async () => {
    await setEdition('choir')
    await page.evaluate(() => {
      // COND-02: in ChoirBird only a verified conductor's set shows them.
      const origin = { choir_id: 'ch1', choir_name: 'Kammarkören', conductor_name: 'Hans', set_id: 'rx', version: 1 }
      window.__store.setlists.push({ id: 'rx', name: 'Mottagen', origin, instructions: 'Welcome! Learn **m. 5** first.', items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }] })
      window.__store.receivedSet = 'rx'
      window.__store.practice = { '1:Lacrymosa': ['Tenor 1', 'Bas 1'] }
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForSelector('[role=status] >> text=You received the setlist')
    if ((await page.locator('h2.setname').textContent()).trim() !== 'Mottagen') throw new Error('not on the received set')
    await page.waitForSelector('.setins strong >> text=m. 5')
    await shot('42-received-set')
    await page.click('text=Play setlist')
    await page.waitForSelector('.inspanel')
    await page.waitForSelector('.inspanel button:has-text("Practise my part (Tenor 1)")')
    if ((await page.locator('.inspanel .tracks button').count()) !== 2) throw new Error('practice tracks')
    await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
  })

  await step('cond_02 ChoirBird hides instructions on a set no conductor signed and has no editor', async () => {
    await page.evaluate(() => {
      window.__store.setlists.push({ id: 'plain', name: 'Från en vän', instructions: 'Secret **plan**', rehearsal: [{ id: 'n1', date: '2026-11-30', title: 'Hidden note', text: '' }], items: [{ kind: 'score', score: '1:Christmas', start_page: null, note: '' }] })
      window.__store.instructions = { ...(window.__store.instructions ?? {}), '1:Christmas': { text: 'Hidden piece text', parts: [] } }
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await page.click('[role=tab] >> text=Från en vän')
    await page.waitForSelector('h2.setname >> text=Från en vän')
    if (await page.locator('.setins, .rehearsal').count()) throw new Error('unsigned set shows conductor content')
    if ((await page.locator('main').innerText()).includes('Hidden note')) throw new Error('note shown')
    // The signed set shows them, read-only.
    await page.click('[role=tab] >> text=Mottagen')
    await page.waitForSelector('.setins strong >> text=m. 5')
    await page.waitForSelector('.origin >> text=From Hans, Kammarkören')
    if (await page.locator('.setins button:has-text("Edit"), .rehearsal button').count()) throw new Error('ChoirBird offers an editor')
    // The reader: no instructions for the unsigned piece, no Edit button anywhere.
    await page.click('[role=tab] >> text=Från en vän')
    await page.click('text=Play setlist')
    await page.waitForSelector('.top button[aria-label="Instructions"]')
    await page.click('.top button[aria-label="Instructions"]')
    await page.waitForSelector('.inspanel')
    const txt = await page.locator('.inspanel').innerText()
    if (txt.includes('Hidden piece text') || txt.includes('Secret')) throw new Error('reader shows unsigned instructions')
    if (await page.locator('.inspanel button:has-text("Edit")').count()) throw new Error('reader offers an editor')
    await page.click('.top button[aria-label="Library"]')
    await page.evaluate(() => {
      window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'plain')
    })
  })

  await step('cond_05 a member joins with the invitation code and password and gets the conductor set', async () => {
    await page.click('header button[aria-label="My choir"]')
    await page.waitForSelector('.choir[role=dialog]')
    if (await page.locator('.choir > .row button:has-text("Join")').isEnabled()) throw new Error('Join enabled with nothing typed')
    const codeBox = page.locator('.choir input[placeholder="KQ7M-2XPA"]')
    await codeBox.fill('abc')
    await page.fill('.choir input[autocomplete="one-time-code"]', 'wrong')
    await page.click('.choir > .row button:has-text("Join")')
    await page.waitForSelector('.choir [role=status] >> text=type the invitation code')
    // Typed loosely: lower case, a space instead of the dash.
    await codeBox.fill('kq7m 2xpa')
    await page.click('.choir > .row button:has-text("Join")')
    await page.waitForSelector('.choir [role=status] >> text=wrong password')
    await page.evaluate(() => {
      window.__store.choirIncoming = [{ id: 'cs1', name: 'Julkonsert', origin: { choir_id: 'ch1', choir_name: 'Kammarkören', conductor_name: 'Hans', set_id: 'cs1', version: 2 }, instructions: 'Svart klädsel', rehearsal: [{ id: 'r1', date: '2026-11-30', title: 'Uppsjungning', text: 'Tenorer: t. 12 mjukare', parts: ['Tenor 1'] }, { id: 'r2', date: '2026-12-07', title: 'Genrep', text: '' }], items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }] }]
    })
    await page.fill('.choir input[autocomplete="one-time-code"]', 'viola-lark-motet-42')
    await page.click('.choir > .row button:has-text("Join")')
    await page.waitForSelector('.choir [role=status] >> text=Fetched: Julkonsert')
    await page.waitForSelector('.choir .member >> text=Kammarkören')
    await shot('80-choir-joined')
    await page.click('.choir button.close')
    await page.waitForSelector('h2.setname >> text=Julkonsert')
    const notes = await page.locator('.rehearsal .notes li strong').allInnerTexts()
    if (JSON.stringify(notes) !== '["Genrep","Uppsjungning"]') throw new Error('notes newest first: ' + JSON.stringify(notes))
    await page.waitForSelector('.rehearsal .barref, .rehearsal >> text=t. 12')
    await shot('81-rehearsal-notes-member')
  })

  await step('cond_05 the join page opens ChoirBird with the invitation filled in', async () => {
    const url = 'choirbird://join?server=https%3A%2F%2Fch.example&invite=inv_1&token=tok-123'
    await page.evaluate((u) => {
      window.__store.pendingLink = u
      window.__emit('choir-link', u)
    }, url)
    await page.waitForSelector('.choir[role=dialog]')
    const v = await page.locator('.choir input[placeholder="KQ7M-2XPA"]').inputValue()
    if (v !== url) throw new Error('link not filled in: ' + v)
    // Taken once: the app does not open it again later.
    if (await page.evaluate(() => window.__store.pendingLink)) throw new Error('pending link not taken')
    await page.click('.choir button.close')
  })

  await step('cond_11 a singer scans the room QR code, types a name and is in the choir', async () => {
    await setEdition('choir')
    await page.evaluate(() => {
      const u = 'choirbird://pass?server=https%3A%2F%2Fch.example&pass=v1.ch1.1800000000.c2ln'
      window.__store.pendingLink = u
      window.__emit('choir-link', u)
    })
    await page.waitForSelector('.choir [role=note] >> text=You scanned the choir')
    if (await page.locator('.choir input[autocomplete="one-time-code"]').count()) throw new Error('password asked for a QR join')
    const join = page.locator('.choir > .row button:has-text("Join")')
    if (await join.isEnabled()) throw new Error('join enabled without a name')
    await page.locator('.choir > label:has-text("Name") input').fill('Cecilia')
    await page.locator('.choir > label:has-text("Part") input').fill('Alt 2')
    await join.click()
    await page.waitForSelector('.choir [role=status] >> text=You are in Rehearsal Choir (Alt 2)')
    await page.click('.choir button.close')
    await page.evaluate(() => {
      window.__store.memberships = window.__store.memberships.filter((m) => m.choir_id !== 'qr1')
    })
  })

  await step('cond_07 without a server: the conductor shares a choir through a folder, a member joins from it', async () => {
    await setEdition('conductor')
    await menu('choir')
    await page.waitForSelector('.choir >> text=Write your name and create a choir')
    // No server form in the dialog: choirs are made in Settings.
    if (await page.locator('.choir input[autocomplete="url"]').count()) throw new Error('server form in the choir dialog')
    await page.fill('.choir > label input[autocomplete="name"]', 'Hans')
    await page.locator('.choir > label input[autocomplete="name"]').blur()
    // COND-12: "Make a choir" opens Settings at Choirs.
    await page.click('.choir button:has-text("Make a choir")')
    await page.waitForSelector('.settings h3 >> text=Choirs')
    const create = page.locator('.settings button:has-text("Create the choir")')
    await page.fill('.settings input[aria-label="Name of the folder choir"]', 'Kammarkören')
    if (await create.isEnabled()) throw new Error('create enabled without a folder')
    await page.fill('.settings input[aria-label="Folder of the folder choir"]', '~/Dropbox/Kören')
    await create.click()
    await page.waitForSelector('.settings [role=status] >> text=Kammarkören is created')
    await page.waitForSelector('.settings .folder-choirs >> text=Kammarkören')
    if (await page.locator('.settings .server-choirs >> text=Kammarkören').count()) throw new Error('folder choir listed with the ChoirBird choirs')
    await page.click('.settings button.close')
    await page.waitForSelector('.choir >> text=Hans · no server')
    await page.waitForSelector('.choir .fp >> text=K7QM-2XPA')
    if (await page.locator('.choir >> text=Invite a member').count()) throw new Error('server invite shown for a folder choir')
    await shot('85-conductor-folder-choir')
    await page.click('.choir button.close')
    // Send works without a server.
    await page.click('[role=tab] >> text=Vårkonsert')
    await menu('publish')
    await page.waitForSelector('text=Sent to Kammarkören (version 1)')
    // The member side.
    await setEdition('choir')
    await page.click('header button[aria-label="My choir"]')
    await page.click('.choir summary:has-text("Join through a shared folder")')
    await page.locator('.choir details label:has-text("Shared folder") input').fill('~/Dropbox/Fel')
    await page.locator('.choir details label:has-text("Name") input').fill('Bo')
    await page.locator('.choir details button:has-text("Join")').click()
    await page.waitForSelector('.choir [role=status] >> text=is this the choir')
    await page.locator('.choir details label:has-text("Shared folder") input').fill('~/Dropbox/Kören')
    await page.locator('.choir details button:has-text("Join")').click()
    await page.waitForSelector('.choir [role=status] >> text=You joined Kammarkören. Check code: K7QM-2XPA')
    await page.waitForSelector('.choir .member >> text=K7QM-2XPA')
    await shot('86-member-folder-join')
    await page.click('.choir button.close')
    // cond_01 starts from a fresh ConductorBird.
    await page.evaluate(() => {
      delete window.__store.conductor
      delete window.__store.published
      window.__store.memberships = window.__store.memberships.filter((m) => m.server)
      const v = window.__store.setlists.find((s) => s.name === 'Vårkonsert')
      delete v.origin
    })
  })

  await step('cond_19 the library folder has its own Settings pane, apart from the choirs\' shared folders, and the two cannot overlap', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [
        { choir_id: 'ch1', name: 'Kammarkören', folder: null, local: false },
        { choir_id: 'ch2', name: 'Gamla kören', folder: '/Users/h/Dropbox/Gamla', local: false },
        { choir_id: 'local-1', name: 'Mappkören', folder: '/Users/h/Dropbox/Mappkören', local: true },
      ] }
      window.__emit('open-settings', null)
    })
    await page.waitForSelector('.settings h3 >> text=General')
    try {
      // General no longer holds any folder.
      for (const w of ['Sync between devices', 'Choose folder', 'transfer code']) {
        if (await page.locator('.settings .pane >> text=' + w).count()) throw new Error('General still shows ' + w)
      }
      // Library on your computers: only the private library folder.
      await page.click('.settings nav button:has-text("Library on your computers")')
      await page.waitForSelector('.settings h3 >> text=Library on your computers')
      await page.waitForSelector('.settings .pane >> text=Members never see this folder')
      if (await page.locator('.settings .pane >> text=/Kammarkören|Mappkören|transfer/').count()) throw new Error('choir things in the library pane')
      // Choosing a choir's folder for the library is refused in words.
      await page.evaluate(() => { window.__store.pickSyncOverlap = 'Mappkören' })
      await page.click('.settings .pane button:has-text("Choose folder")')
      await page.waitForSelector('.settings [role=status] >> text=This folder is the shared folder of Mappkören')
      await page.evaluate(() => { window.__store.pickSyncOverlap = null })
      // Search finds it by "icloud".
      await page.fill('.settings input[type=search]', 'icloud')
      if ((await page.locator('.settings nav li').count()) !== 1) throw new Error('search for icloud')
      await page.fill('.settings input[type=search]', '')
      // Choirs: ChoirBird choirs (no folder field) apart from folder choirs.
      await page.click('.settings nav button:has-text("Choirs")')
      await page.waitForSelector('.settings h4 >> text=Choirs through ChoirBird')
      await page.waitForSelector('.settings h4 >> text=Folder choirs (without an account)')
      if (await page.locator('.settings .server-choirs input').count()) throw new Error('folder field on a ChoirBird choir')
      if (!(await page.locator('.settings .folder-choirs input[aria-label="Shared folder for Mappkören"]').count())) throw new Error('no folder field on the folder choir')
      if (await page.locator('.settings .folder-choirs >> text=Kammarkören').count()) throw new Error('ChoirBird choir among the folder choirs')
      // COND-20: a ChoirBird choir never shows a folder, not even an old one;
      // the app keeps its files itself.
      if (await page.locator('.settings .server-choirs >> text=/Dropbox|Gamla$|folder/i').count()) throw new Error('a folder shown on a ChoirBird choir')
      if (await page.locator('.settings .server-choirs button:has-text("Stop")').count()) throw new Error('a stop-folder button')
      await page.waitForSelector('.settings .pane >> text=The app keeps the files itself, so there is no folder to choose.')
      // The transfer code for folder choirs lives with them.
      await page.waitForSelector('.settings .pane button:has-text("Copy transfer code")')
      // A new folder choir in the library folder is refused in words.
      await page.evaluate(() => { window.__store.libraryFolderPath = '/Users/h/OneDrive/Noter' })
      await page.fill('.settings input[aria-label="Name of the folder choir"]', 'Ny kör')
      await page.fill('.settings input[aria-label="Folder of the folder choir"]', '/Users/h/OneDrive/Noter/Kör')
      await page.click('.settings button:has-text("Create the choir")')
      await page.waitForSelector('.settings [role=status] >> text=This folder is your library folder')
      await shot('88-settings-choirs-apart')
    } finally {
      await page.evaluate(() => {
        window.__store.libraryFolderPath = null
        window.__store.pickSyncOverlap = null
        delete window.__store.conductor
      })
      if (await page.locator('.settings button.close').count()) await page.click('.settings button.close')
    }
  })

  await step('cond_01 cond_09 cond_10 cond_12 cond_13 cond_14 cond_15 ConductorBird connects in Settings with a free trial, subscribes through Stripe, sets a 3-minute code with QR, writes rehearsal notes, invites a member and publishes the set', async () => {
    await setEdition('conductor')
    // COND-12: Settings (Cmd+,) is a sidebar of panes; search filters them.
    // On a Mac the app menu's "Settings…" (Cmd+,) emits open-settings.
    await page.evaluate(() => window.__emit('open-settings', null))
    await page.waitForSelector('.settings h3 >> text=General')
    await page.fill('.settings input[type=search]', 'plan')
    if ((await page.locator('.settings nav li').count()) !== 1) throw new Error('search did not filter the panes')
    await page.fill('.settings input[type=search]', '')
    await page.click('.settings nav button:has-text("Account and plan")')
    await page.waitForSelector('.settings >> text=Sign in with your email')
    // COND-16: the registration code stays for tests and CI, folded away.
    await page.click('.settings summary:has-text("Test connection")')
    await page.fill('.settings input[autocomplete="url"]', 'https://ch.example')
    await page.fill('.settings input[type=password]', 'nope')
    await page.fill('.settings input[autocomplete="name"]', 'Hans')
    await page.click('.settings details .actions button:has-text("Connect")')
    await page.waitForSelector('.settings [role=status] >> text=wrong registration code')
    if (await page.locator('.settings button:has-text("Buy conductor plan")').count()) throw new Error('test purchase still shown')
    // COND-16 + COND-14: sign in by email with the mailed 6-digit code; a
    // new email gets a 90-day trial once the code worked.
    await page.fill('.settings input[autocomplete="email"]', 'hans@example.org')
    await page.click('.settings .actions button:has-text("Send sign-in link")')
    await page.waitForSelector('.settings [role=status] >> text=We mailed a link and a 6-digit code to hans@example.org')
    const mail = await page.evaluate(() => window.__store.signinMails.at(-1))
    if (mail.server !== 'https://ch.example' || mail.lang !== 'en') throw new Error('sign-in mail ' + JSON.stringify(mail))
    await page.fill('.settings input[autocomplete="one-time-code"]', '000000')
    await page.click('.settings .actions button:has-text("Sign in")')
    await page.waitForSelector('.settings [role=status] >> text=Wrong or old code')
    await page.fill('.settings input[autocomplete="one-time-code"]', '123456')
    await page.click('.settings .actions button:has-text("Sign in")')
    await page.waitForSelector('.settings [role=status] >> text=Signed in as hans@example.org')
    await page.waitForSelector('.settings .group >> text=https://ch.example')
    await page.waitForSelector('.settings .plan >> text=/Free trial: (89|90) days left/')
    // COND-15: subscribe buttons with euro prices open a fresh Stripe Checkout in the browser.
    await page.click('.settings .plan button:has-text("Subscribe monthly €9.95")')
    await page.waitForSelector('.settings [role=status] >> text=The checkout opened in your browser')
    const opened = await page.evaluate(() => window.__store.openedUrl)
    if (!opened.startsWith('https://checkout.stripe.com/c/pay/cs_test_monthly')) throw new Error('checkout url ' + opened)
    const asked = await page.evaluate(() => window.__store.checkouts[0])
    if (asked.period !== 'monthly' || asked.email !== 'hans@example.org') throw new Error('checkout asked ' + JSON.stringify(asked))
    await page.evaluate(() => (window.__store.stripeNotConfigured = true))
    await page.click('.settings .plan button:has-text("Subscribe yearly €95")')
    await page.waitForSelector('.settings [role=status] >> text=Subscriptions are not open yet')
    // The webhook made it a yearly subscription; Refresh shows it.
    await page.evaluate(() => {
      const s = window.__store
      Object.assign(s, { planSource: 'stripe', planPeriod: 'yearly', planStatus: 'active', planManage: true })
      s.planExpires = Math.floor(Date.now() / 1000) + 365 * 86400
    })
    await page.click('.settings .plan button:has-text("Refresh")')
    await page.waitForSelector('.settings .plan >> text=Yearly plan')
    await page.waitForSelector('.settings .plan >> text=Renews')
    if (await page.locator('.settings .plan button:has-text("Subscribe")').count()) throw new Error('subscribe shown while subscribed')
    await page.click('.settings .plan button:has-text("Manage subscription")')
    await page.waitForFunction(() => window.__store.openedUrl === 'https://billing.stripe.com/p/session/test_1')
    await page.waitForSelector('.settings [role=status] >> text=Your subscription opened in your browser')
    await shot('87-settings-account')
    // COND-15: cancelled at period end shows the end date; past due warns.
    await page.evaluate(() => Object.assign(window.__store, { planCancelAtEnd: true }))
    await page.click('.settings .plan button:has-text("Refresh")')
    await page.waitForSelector('.settings .plan >> text=Cancelled. Runs until')
    await page.evaluate(() => Object.assign(window.__store, { planCancelAtEnd: false, planStatus: 'past_due' }))
    await page.click('.settings .plan button:has-text("Refresh")')
    await page.waitForSelector('.settings .plan [role=alert] >> text=The payment did not go through')
    // COND-09: the test renewal shows only when the server allows simulation.
    await page.evaluate(() => Object.assign(window.__store, { planSource: 'simulated', planPeriod: null, planStatus: null, planManage: false }))
    await page.click('.settings .plan button:has-text("Refresh")')
    await page.waitForSelector('.settings .plan >> text=Your conductor plan runs until')
    await page.click('.settings .plan button:has-text("Renew for a year")')
    await page.waitForSelector('.settings [role=status] >> text=Renewed. The plan runs until')
    await page.evaluate(() => (window.__store.planSimulation = false))
    await page.click('.settings .plan button:has-text("Refresh")')
    await page.waitForSelector('.settings [role=status] >> text=The plan is up to date')
    if (await page.locator('.settings .plan button:has-text("Renew for a year")').count()) throw new Error('test renewal shown without simulation')
    // A server choir, made in Settings > Choirs.
    await page.click('.settings nav button:has-text("Choirs")')
    await page.fill('.settings input[aria-label="New choir"]', 'Kammarkören')
    await page.click('.settings .actions button:has-text("New choir")')
    await page.waitForSelector('.settings .group >> text=Kammarkören')
    // COND-13: a choir can be deleted (after a confirmation).
    await page.fill('.settings input[aria-label="New choir"]', 'Prov')
    await page.click('.settings .actions button:has-text("New choir")')
    await page.waitForSelector('.settings .group >> text=Prov')
    await page.click('.settings button[aria-label="Delete the choir Prov"]')
    await page.click('.dlg button.primary')
    await page.waitForSelector('.settings [role=status] >> text=Prov is deleted.')
    if (await page.locator('.settings .group b:text-is("Prov")').count()) throw new Error('choir not deleted')
    // COND-10/11: the code interval and the QR code switch.
    await page.click('.settings nav button:has-text("Rehearsal code")')
    await page.click('.settings [role=radio]:has-text("3 min")')
    await page.waitForFunction(() => window.__store.conductorSettings?.code_step === 180)
    if ((await page.getAttribute('.settings [role=radio]:has-text("3 min")', 'aria-checked')) !== 'true') throw new Error('3 min not checked')
    if (!(await page.isChecked('.settings input[role=switch]'))) throw new Error('QR join should be on by default')
    await shot('88-settings-code')
    await page.click('.settings button.close')
    await menu('choir')
    await page.waitForSelector('.choir >> text=Hans at https://ch.example')
    await page.waitForFunction(() => document.querySelector('.choir select[aria-label="Choir"]')?.selectedOptions[0]?.textContent === 'Kammarkören')
    if (await page.locator('.choir [role=note]').count()) throw new Error('server-choir hint still shown')
    // COND-05/10/11: the rehearsal code with its QR code, every 3 minutes.
    await page.click('.choir button:has-text("Show the code")')
    await page.waitForSelector('.choir .bigcode')
    if (!(await page.locator('.choir .bigcode').innerText()).replace(/\s/g, '').includes('482913')) throw new Error('code')
    await page.waitForSelector('.choir >> text=New code every 3 min.')
    await page.waitForSelector('.choir .qrimg svg')
    await shot('82-rehearsal-code')
    // Full screen for the room; Escape closes it.
    await page.click('.choir button:has-text("Show on screen")')
    await page.waitForSelector('.present .pqr svg')
    await page.waitForSelector('.present .huge')
    await shot('89-rehearsal-present')
    await page.keyboard.press('Escape')
    await page.waitForSelector('.present', { state: 'detached' })
    // Invite with a suggested password; the email opens with the link only.
    await page.locator('.choir > .grid label:has-text("Name") input').fill('Anna')
    await page.locator('.choir label:has-text("Part") input').fill('Alt 1')
    await page.locator('.choir .grid input[type=email]').fill('anna@example.org')
    await page.click('.choir button:has-text("Suggest")')
    await page.click('.choir button:has-text("Make invitation")')
    await page.waitForSelector('.choir .made >> text=viola-lark-motet-42')
    await page.waitForSelector('.choir .made >> text=KQ7M-2XPA')
    await page.click('.choir button:has-text("Open the email")')
    await page.waitForFunction(() => window.__store.mailOpened === 'mailto:anna@example.org')
    await page.waitForSelector('.choir >> text=Pending invitations')
    await shot('83-conductor-invite')
    await page.click('.choir button.close')
    // COND-01: a rehearsal note on Vårkonsert, then publish.
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.click('.rehearsal button:has-text("Note")')
    await page.fill('.rehearsal input[type=date]', '2026-12-01')
    await page.locator('.rehearsal label:has-text("Title") input').fill('Genomdrag')
    await page.fill('.rehearsal textarea', 'Alla: andas före **t. 9**.')
    await page.locator('.rehearsal label:has-text("For parts") input').fill('Alt 1, Tenor 1')
    await page.click('.rehearsal button:has-text("Save")')
    await page.waitForSelector('.rehearsal .notes strong >> text=Genomdrag')
    const saved = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert').rehearsal)
    if (saved.length !== 1 || saved[0].date !== '2026-12-01' || JSON.stringify(saved[0].parts) !== '["Alt 1","Tenor 1"]') throw new Error('note ' + JSON.stringify(saved))
    // COND-14: an ended plan refuses publishing with a clear message.
    await page.evaluate(() => (window.__store.planEndedServer = true))
    await menu('publish')
    await page.waitForSelector('text=Your conductor plan has ended, so you cannot send setlists')
    await page.evaluate(() => (window.__store.planEndedServer = false))
    await menu('publish')
    await page.waitForSelector('text=Sent to Kammarkören (version 1)')
    await page.waitForSelector('.origin >> text=From Hans, Kammarkören')
    await shot('84-conductor-published')
    await setEdition('choir')
    await page.click('[role=tab] >> text=All scores')
  })

  await step('cond_16 sign in by code, sign out, switch account', async () => {
    await setEdition('conductor')
    // Another Mac of the account, and a folder choir that must survive sign-out.
    await page.evaluate(() => {
      const s = window.__store
      const imac = { device_id: 'd-imac', name: 'iMac', email: 'hans@example.org', created: '1', last_seen: '1', current: false }
      s.otherDevices = [imac]
      s.devices = [...s.devices, imac]
      s.conductor.choirs.push({ choir_id: 'local-9', name: 'Mappkören', folder: '/tmp/mapp', local: true })
    })
    await page.evaluate(() => window.__emit('open-settings', null))
    await page.click('.settings nav button:has-text("Account and plan")')
    await page.waitForSelector('.settings .group >> text=hans@example.org')
    await page.waitForSelector('.settings .devices >> text=this Mac')
    // Devices: the owner signs the other Mac out.
    await page.click('.settings button[aria-label="Sign out iMac"]')
    await page.click('.dlg button.primary')
    await page.waitForSelector('.settings [role=status] >> text=iMac is signed out.')
    if (await page.locator('.settings .devices >> text=iMac').count()) throw new Error('iMac still listed')
    // Score admins: 3 seats (this Mac and two admins); a third admin is refused.
    for (const email of ['anna@example.org', 'bo@example.org']) {
      await page.fill('#admin-email', email)
      await page.click('.settings .admins button:has-text("Add")')
      await page.waitForSelector(`.settings [role=status] >> text=${email} can now sign in with their own link`)
    }
    await page.waitForSelector('.settings .admins >> text=3 of 3 seats in use')
    await page.fill('#admin-email', 'cilla@example.org')
    await page.click('.settings .admins button:has-text("Add")')
    await page.waitForSelector('.settings [role=status] >> text=All seats are in use')
    await page.click('.settings button[aria-label="Remove bo@example.org"]')
    await page.click('.dlg button.primary')
    await page.waitForSelector('.settings [role=status] >> text=bo@example.org is removed.')
    await page.waitForSelector('.settings .admins >> text=2 of 3 seats in use')
    await shot('90-settings-account-seats')
    // Sign out: server choirs leave this Mac, the folder choir stays.
    await page.click('.settings .subbtns button:text-is("Sign out")')
    await page.click('.dlg button.primary')
    await page.waitForSelector('.settings [role=status] >> text=Signed out.')
    await page.waitForSelector('.settings >> text=Sign in with your email')
    await page.click('.settings nav button:has-text("Choirs")')
    await page.waitForSelector('.settings .group >> text=Mappkören')
    if (await page.locator('.settings .group b:text-is("Kammarkören")').count()) throw new Error('server choir kept after sign-out')
    // The link from the mail (conductorbird://signin) signs in a score admin.
    await page.evaluate(() => (window.__store.signinToken = { token: 'tok_abcdefghijklmnopqrstuvwxyz', email: 'anna@example.org' }))
    await page.evaluate(() => window.__emit('choir-link', 'conductorbird://signin?server=https%3A%2F%2Fch.example&t=tok_abcdefghijklmnopqrstuvwxyz'))
    await page.waitForSelector('.settings [role=status] >> text=Signed in as anna@example.org')
    await page.waitForSelector('.settings >> text=Score admin on the account hans@example.org')
    await page.waitForSelector('.settings >> text=Only the account owner adds and removes score admins')
    if (await page.locator('#admin-email').count()) throw new Error('admin may not add admins')
    // Switch account: sign out, then back in as the owner with the code.
    await page.click('.settings .subbtns button:has-text("Switch account")')
    await page.click('.dlg button.primary')
    await page.waitForSelector('.settings [role=status] >> text=Signed out.')
    await page.fill('.settings input[autocomplete="email"]', 'hans@example.org')
    await page.click('.settings .actions button:has-text("Send sign-in link")')
    await page.fill('.settings input[autocomplete="one-time-code"]', '123456')
    await page.click('.settings .actions button:has-text("Sign in")')
    await page.waitForSelector('.settings [role=status] >> text=Signed in as hans@example.org')
    await page.click('.settings nav button:has-text("Choirs")')
    await page.waitForSelector('.settings .group b:text-is("Kammarkören")')
    await page.waitForSelector('.settings .group >> text=Mappkören')
    await page.click('.settings button.close')
    await setEdition('choir')
  })

  await step('cond_23 the choir is in the Conductor menu, not buttons: members, the member register, sending, the rehearsal code, managing choirs', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Kammarkören', folder: null, local: false }] }
      window.__store.roster = { members: [{ member_id: 'm1', name: 'Bo Ström', part: 'B2', device_name: 'iPad', joined: '2026-11-30', revoked: false }], invites: [] }
      window.__store.register = []
      if (!window.__store.setlists.some((s) => s.id === 'reg23')) window.__store.setlists.push({ id: 'reg23', name: 'Registerprov', items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }] })
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    // No choir button in the window, and none on a setlist's conductor row.
    if (await page.locator('header button.choirpill').count()) throw new Error('ConductorBird still has a Choir button')
    await page.click('[role=tab] >> text=Registerprov')
    await page.waitForSelector('.condrow')
    for (const a of ['publish', 'choir']) if (await page.locator(`.condrow button[data-action="${a}"]`).count()) throw new Error('row still has ' + a)
    // Conductor > Member Register…
    await menu('members')
    const reg = page.locator('.register[role=dialog]')
    await reg.waitFor()
    await reg.locator('text=The register is empty').waitFor()
    if (!/never sent to the server/.test(await reg.innerText())) throw new Error('no privacy note')
    await reg.locator('button:has-text("+ Add person")').click()
    const form = reg.locator('form')
    await form.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Type a name.').waitFor()
    await form.locator('label:has-text("Name") input').fill('Anna Ek')
    await form.locator('label:has-text("Part") input').fill('Sopran 1')
    await form.locator('label:has-text("Phone") input').fill('070-111 22 33')
    await form.locator('label:has-text("Email") input').fill('anna@example.se')
    await form.locator('label:has-text("City") input').fill('Lund')
    await form.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Anna Ek saved.').waitFor()
    await reg.locator('tr.group >> text=S1 · 1').waitFor()
    // Import from Excel: new people in, those already there left out.
    await page.evaluate(() => (window.__store.importRegister = [{ name: 'Bo Ström', part: 'B2', email: 'bo@example.se' }, { name: 'Cecilia Ås', part: 'A2' }]))
    await reg.locator('button:has-text("Import from Excel")').click()
    await reg.locator('[role=status] >> text=2 added. 1 were already there. Columns not read: Skostorlek.').waitFor()
    // Counted per part; a part shows only its singers; Bo has the app.
    for (const c of ['All parts · 3', 'S1: 1', 'A2: 1', 'B2: 1']) await reg.locator(`.parts button:has-text("${c}")`).waitFor()
    await reg.locator('.parts button:has-text("B2: 1")').click()
    if ((await reg.locator('tbody button.name').allInnerTexts()).join() !== 'Bo Ström') throw new Error('part filter')
    if (!(await reg.locator('tbody tr:has-text("Bo Ström") .app').count())) throw new Error('Bo is not shown as having the app')
    await reg.locator('.parts button:has-text("All parts")').click()
    await reg.locator('input[type=search]').fill('lund')
    if ((await reg.locator('tbody button.name').allInnerTexts()).join() !== 'Anna Ek') throw new Error('search')
    await reg.locator('input[type=search]').fill('')
    // Email those shown: everyone with an address, in Bcc.
    await reg.locator('button:has-text("Email those shown (3)")').click()
    const mail = await page.evaluate(() => window.__store.mailOpened)
    if (!/^mailto:\?bcc=/.test(mail) || !mail.includes('anna%40example.se') || !mail.includes('bo%40example.se')) throw new Error('mail ' + mail)
    await reg.locator('button:has-text("Export")').click()
    await reg.locator('[role=status] >> text=Saved: /Users/h/Members.csv').waitFor()
    // On leave: gone from the active list, there under All.
    await reg.locator('button.name >> text=Cecilia Ås').click()
    await form.locator('label:has-text("Status") select').selectOption('leave')
    await form.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Cecilia Ås saved.').waitFor()
    if (await reg.locator('button.name >> text=Cecilia Ås').count()) throw new Error('on leave still among the active')
    await reg.locator('label:has-text("Show") select').selectOption({ label: 'All' })
    await reg.locator('button.name >> text=Cecilia Ås').waitFor()
    await shot('91-member-register')
    // Delete asks first.
    await reg.locator('button.name >> text=Bo Ström').click()
    await form.locator('button.danger').click()
    await page.click('.dlg button.primary')
    await reg.locator('[role=status] >> text=Bo Ström removed.').waitFor()
    if ((await page.evaluate(() => window.__store.register.map((p) => p.name))).includes('Bo Ström')) throw new Error('not deleted')
    // Escape closes the form, then the register.
    await page.keyboard.press('Escape')
    await reg.waitFor({ state: 'detached' })
    // Conductor > Show Rehearsal Code: straight to the big code.
    await menu('code')
    await page.waitForSelector('.present[role=dialog]')
    await page.click('.present button.close')
    await page.click('.choir button.close')
    // Conductor > Manage Choirs…: Settings at Choirs.
    await menu('choirs')
    await page.waitForSelector('.settings nav button[aria-current=page]:has-text("Choirs")')
    await page.click('.settings button.close')
    // ChoirBird keeps its Choir button (members join there).
    await setEdition('choir')
    await page.waitForSelector('header button.choirpill')
    await page.evaluate(() => {
      window.__store.register = []
      window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'reg23')
    })
  })

  await step('nfr_10 the member register says what went wrong in the UI language, not the backend\'s English', async () => {
    await page.evaluate(() => localStorage.setItem('cantor.lang', 'sv'))
    try {
      await setEdition('conductor')
      await page.evaluate(() => {
        window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Kammarkören', folder: null, local: false }] }
        window.__store.importError = 'register: no name column'
      })
      await menu('members')
      const reg = page.locator('.register[role=dialog]')
      await reg.waitFor()
      await reg.locator('button:has-text("Importera från Excel")').click()
      await reg.locator('[role=status] >> text=Filen har ingen kolumn med namn.').waitFor()
      if (/register:|no name column/.test(await reg.innerText())) throw new Error('backend English shown')
      await page.evaluate(() => (window.__store.importError = 'register: something new'))
      await reg.locator('button:has-text("Importera från Excel")').click()
      await reg.locator('[role=status] >> text=Det gick inte. (something new)').waitFor()
    } finally {
      await page.evaluate(() => {
        localStorage.setItem('cantor.lang', 'en')
        delete window.__store.importError
      })
      await setEdition('choir')
    }
  })

  await step('cond_23 groups besides the voice parts: a Groups view where the conductor creates, edits and removes groups and their roles, and puts people in them; members are edited and deleted from the list', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Sune', folder: null, local: false }] }
      window.__store.roster = { members: [], invites: [] }
      const base = { choir: 'ch1', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', groups: [], updated: 1 }
      window.__store.register = [
        { ...base, id: '00000000000000a1', name: 'Anna Ek', part: 'S1', email: 'anna@example.se' },
        { ...base, id: '00000000000000b2', name: 'Bo Ström', part: 'B2', email: 'bo@example.se' },
        { ...base, id: '00000000000000c3', name: 'Cia Ås', part: 'A2', email: 'cia@example.se' },
      ]
      window.__store.groups = []
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    // Conductor > Groups and Roles…: the register at its Groups view.
    await menu('groups')
    const reg = page.locator('.register[role=dialog]')
    await reg.waitFor()
    if ((await reg.locator('.views button[aria-pressed=true]').innerText()).indexOf('Groups') !== 0) throw new Error('not at the Groups view')
    const gv = reg.locator('.rgroups')
    await gv.locator('text=No groups yet').waitFor()
    // Create: the usual groups, and one of the conductor's own.
    await gv.locator('button:has-text("Add the usual groups")').click()
    await reg.locator('[role=status] >> text=3 groups added.').waitFor()
    // Once there are groups, the usual ones are made in Conductor Settings › Choirs.
    if (await gv.locator('button:has-text("Add the usual groups")').count()) throw new Error('usual groups still offered')
    await gv.locator('button:has-text("+ New group")').click()
    const ged = gv.locator('form.gedit')
    await ged.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Type a name for the group.').waitFor()
    await ged.locator('input').fill('Music council')
    await ged.locator('textarea').fill('Leader\nDeputy\nleader\n')
    await ged.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Music council saved.').waitFor()
    const mc = await page.evaluate(() => window.__store.groups.find((g) => g.name === 'Music council'))
    if (mc.roles.join() !== 'Leader,Deputy' || mc.choir !== 'ch1') throw new Error('music council ' + JSON.stringify(mc))
    // Update: the board's roles; every role starts vacant.
    await gv.locator('button[aria-label="Edit the group Board"]').click()
    await ged.locator('textarea').fill('Chairman\nSecretary\nTreasurer\nWebmaster')
    await ged.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Board saved.').waitFor()
    const board = gv.locator('article:has(h4:has-text("Board"))')
    if ((await board.locator('li.vacant .role').allInnerTexts()).join() !== 'Chairman,Secretary,Treasurer,Webmaster') throw new Error('vacant roles')
    // People into groups from the group's card.
    const addTo = async (card, name, role) => {
      await card.locator('form.addrow select').first().selectOption({ label: name })
      await card.locator('form.addrow select').nth(1).selectOption({ label: role })
      await card.locator('form.addrow button[type=submit]').click()
    }
    await addTo(board, 'Anna Ek (S1)', 'Chairman')
    await reg.locator('[role=status] >> text=Anna Ek: Chairman in Board.').waitFor()
    // "Vacant" fills that role: the Add row is set to it.
    await board.locator('button[aria-label="Vacant: fill Secretary in Board"]').click()
    if ((await board.locator('form.addrow select').nth(1).inputValue()) !== 'Secretary') throw new Error('fill did not pick the role')
    await board.locator('form.addrow select').first().selectOption({ label: 'Bo Ström (B2)' })
    await board.locator('form.addrow button[type=submit]').click()
    await reg.locator('[role=status] >> text=Bo Ström: Secretary in Board.').waitFor()
    await addTo(gv.locator('article:has(h4:has-text("Party committee"))'), 'Anna Ek (S1)', 'Member')
    await reg.locator('[role=status] >> text=Anna Ek: Member in Party committee.').waitFor()
    await board.locator('h4 >> text=2 people').waitFor()
    if ((await board.locator('li:not(.vacant) .who').allInnerTexts()).join() !== 'Anna Ek,Bo Ström') throw new Error('seats in role order')
    if ((await board.locator('li.vacant .role').allInnerTexts()).join() !== 'Treasurer,Webmaster') throw new Error('vacant after adding')
    await shot('94-register-groups-view')
    // Another role, then out of the group.
    await board.locator('select[aria-label="Role of Bo Ström in Board"]').selectOption('Treasurer')
    await reg.locator('[role=status] >> text=Bo Ström: Treasurer in Board.').waitFor()
    await board.locator('button[aria-label="Take Bo Ström out of Board"]').click()
    await reg.locator('[role=status] >> text=Bo Ström is no longer in Board.').waitFor()
    // Email the board: only those in it.
    await board.locator('button[aria-label="Email the group Board"]').click()
    const mail = await page.evaluate(() => window.__store.mailOpened)
    if (!mail.includes('anna%40') || mail.includes('bo%40') || mail.includes('cia%40')) throw new Error('board mail ' + mail)
    // A name opens the person in a card of their own, with their roles.
    await board.locator('button.name >> text=Anna Ek').click()
    const form = reg.locator('form.form')
    if ((await form.locator('fieldset.grps label:has-text("Board") select').inputValue()) !== 'Chairman') throw new Error('form role')
    // A narrow window (iPad upright): the card fills the register.
    await form.locator('button:has-text("Cancel")').click()
    // A wide window: the card in two columns, details beside the groups;
    // cards are their own, several open, each moved on its own.
    const vp = page.viewportSize()
    await page.setViewportSize({ width: 1366, height: 1024 })
    await board.locator('button.name >> text=Anna Ek').click()
    const [c1, c2] = await Promise.all(['.col1', '.col2'].map((c) => reg.locator('.pcard ' + c).boundingBox()))
    if (!(c2.x > c1.x + c1.width - 1)) throw new Error('card is not in two columns')
    await reg.locator('.views button:has-text("Members")').click()
    await reg.locator('tbody button.name >> text=Cia Ås').dispatchEvent('click')
    if ((await reg.locator('.pcard').count()) !== 2) throw new Error('not two cards open')
    const cia = reg.locator('.pcard:has(h3:has-text("Cia Ås"))')
    const before = await cia.boundingBox()
    // Mouse: drag the title bar.
    const b = await cia.locator('.titlebar h3').boundingBox()
    await page.mouse.move(b.x + 20, b.y + b.height / 2)
    await page.mouse.down()
    await page.mouse.move(b.x - 120, b.y + 60, { steps: 6 })
    await page.mouse.up()
    const dragged = await cia.boundingBox()
    if (!(dragged.x < before.x - 100 && dragged.y > before.y + 40)) throw new Error('drag did not move the card ' + JSON.stringify([before, dragged]))
    // The card is on top and free of the register: it goes past its edge.
    const rb = await reg.boundingBox()
    const t0 = await cia.locator('.titlebar h3').boundingBox()
    await page.mouse.move(t0.x + 20, t0.y + t0.height / 2)
    await page.mouse.down()
    await page.mouse.move(t0.x + 20 - (dragged.x - rb.x) - 60, t0.y + t0.height / 2 + 200, { steps: 6 })
    await page.mouse.up()
    const out = await cia.boundingBox()
    if (!(out.x < rb.x - 40)) throw new Error('card is held inside the register ' + JSON.stringify([rb, out]))
    // Back where it was (relative moves below are measured from here).
    await page.mouse.move(t0.x + 20 - (dragged.x - rb.x) - 60, t0.y + t0.height / 2 + 200)
    await page.mouse.down()
    await page.mouse.move(t0.x + 20, t0.y + t0.height / 2, { steps: 6 })
    await page.mouse.up()
    // Keyboard: the move handle and the arrow keys.
    await cia.locator('button.grip').focus()
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('ArrowRight')
    const keyed = await cia.boundingBox()
    if (Math.round(keyed.x - dragged.x) !== 32) throw new Error('arrows moved ' + (keyed.x - dragged.x))
    // Touching the card behind brings it to the front.
    const annaCard = reg.locator('.pcard:has(h3:has-text("Anna Ek"))')
    await annaCard.locator('.titlebar h3').click()
    if (Number(await annaCard.evaluate((e) => e.style.zIndex)) <= Number(await cia.evaluate((e) => e.style.zIndex))) throw new Error('not brought to the front')
    await shot('95-register-person-cards')
    // Escape closes the card in front, one at a time, then the register stays.
    await page.keyboard.press('Escape')
    await annaCard.waitFor({ state: 'detached' })
    await page.keyboard.press('Escape')
    await cia.waitFor({ state: 'detached' })
    await reg.waitFor()
    await page.setViewportSize(vp)
    // Members view: each row has Edit and Delete.
    await reg.locator('.views button:has-text("Members")').click()
    await reg.locator('button[aria-label="Edit Cia Ås"] >> nth=1').click()
    await form.locator('label:has-text("City") input').fill('Ystad')
    await form.locator('button[type=submit]').click()
    await reg.locator('[role=status] >> text=Cia Ås saved.').waitFor()
    await reg.locator('button[aria-label="Delete Cia Ås"]').click()
    await page.click('.dlg button.primary')
    await reg.locator('[role=status] >> text=Cia Ås removed.').waitFor()
    if ((await page.evaluate(() => window.__store.register.map((p) => p.name))).includes('Cia Ås')) throw new Error('not deleted')
    // The board as a filter: its people by role.
    await reg.locator('.groups button:has-text("Board · 1")').click()
    if ((await reg.locator('tr.group th').allInnerTexts()).join('|') !== 'Chairman · 1') throw new Error('board filter')
    // Delete a group: asks, and takes its people out (they stay).
    await reg.locator('.views button:has-text("Groups")').click()
    await gv.locator('button[aria-label="Delete the group Party committee"]').click()
    await page.locator('.dlg >> text=The person in it stays in the register').waitFor()
    await page.click('.dlg button.primary')
    await reg.locator('[role=status] >> text=Party committee removed.').waitFor()
    const anna = await page.evaluate(() => window.__store.register.find((p) => p.name === 'Anna Ek'))
    if (anna.groups.length !== 1) throw new Error('anna still in the committee')
    await page.keyboard.press('Escape')
    await reg.waitFor({ state: 'detached' })
    // Conductor Settings › Choirs: Create the usual groups, for each choir.
    await menu('choirs')
    await page.click('.settings button[aria-label="Create the usual groups for Sune …"]')
    await page.click('.dlg button.primary')
    await page.locator('.settings >> text=groups created for Sune').waitFor()
    if (!(await page.evaluate(() => window.__store.groups.some((g) => g.name === 'Party committee')))) throw new Error('settings did not create the usual groups')
    await page.click('.settings button.close')
    await page.evaluate(() => {
      window.__store.register = []
      window.__store.groups = []
    })
  })

  await step('cond_23 a person opens in a window of their own, free of the main window, so two people can be side by side; impossible dates are refused', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Sune', folder: null, local: false }] }
      window.__store.roster = { members: [], invites: [] }
      const base = { choir: 'ch1', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', updated: 1 }
      window.__store.register = [
        { ...base, id: '00000000000000a1', name: 'Anna Ek', part: 'S1', groups: [{ group: '00000000000000g1', role: 'Chairman' }] },
        { ...base, id: '00000000000000b2', name: 'Bo Ström', part: 'B2', groups: [] },
      ]
      window.__store.groups = [{ id: '00000000000000g1', choir: 'ch1', name: 'Board', roles: ['Chairman', 'Secretary'], updated: 1 }]
      window.__store.personWindows = []
      window.__store.personWindowClosed = 0
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await menu('members')
    const reg = page.locator('.register[role=dialog]')
    await reg.locator('button.name >> text=Anna Ek').click()
    await reg.locator('button.name >> text=Bo Ström').click()
    await reg.locator('button:has-text("+ Add person")').click()
    const wins = await page.evaluate(() => window.__store.personWindows)
    if (JSON.stringify(wins.map((w) => [w.id, w.choir, w.title])) !== JSON.stringify([['00000000000000a1', 'ch1', 'Anna Ek'], ['00000000000000b2', 'ch1', 'Bo Ström'], ['', 'ch1', 'New person']])) throw new Error('windows ' + JSON.stringify(wins))
    if (await reg.locator('.pcard').count()) throw new Error('a card opened in the main window too')
    // The person window: the app at ?person=<id>, the whole window is the person.
    const url = new URL(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
    url.search = '?person=00000000000000a1'
    await page.goto(url.href)
    const win = page.locator('main.pwin')
    await win.locator('form.form').waitFor()
    if ((await win.locator('label:has-text("Name") input').inputValue()) !== 'Anna Ek') throw new Error('not Anna')
    if ((await win.locator('fieldset.grps label:has-text("Board") select').inputValue()) !== 'Chairman') throw new Error('role')
    if (await win.locator('button.grip').count()) throw new Error('a move handle in a window')
    if ((await page.evaluate(() => window.__store.personWindowTitle)) !== 'Anna Ek') throw new Error('window title')
    await shot('96-person-window')
    // Dates must be possible: on the calendar, not ahead, not before birth.
    const bday = win.locator('label:has-text("Birthday") input')
    const since = win.locator('label:has-text("Member since") input')
    await bday.fill('31.2.1980')
    await since.click()
    await win.locator('p.bad >> text=Birthday: not a date').waitFor()
    if ((await bday.getAttribute('aria-invalid')) !== 'true') throw new Error('birthday not marked invalid')
    await win.locator('button[type=submit]').click()
    if ((await page.evaluate(() => window.__store.personWindowClosed)) !== 0) throw new Error('saved with an impossible birthday')
    if ((await page.evaluate(() => document.activeElement?.closest('label')?.textContent ?? '')).indexOf('Birthday') < 0) throw new Error('focus not on the birthday')
    // Written the Swedish way: stored one way when leaving the field.
    await bday.fill('17.5.1980')
    await since.click()
    if ((await bday.inputValue()) !== '1980-05-17') throw new Error('birthday not rewritten: ' + (await bday.inputValue()))
    if (await win.locator('p.bad').count()) throw new Error('still a date problem')
    await since.fill('2099')
    await bday.click()
    await win.locator('p.bad >> text=Member since: that date has not come yet.').waitFor()
    await since.fill('1975')
    await bday.click()
    await win.locator('p.bad >> text=Member since: that is before the birthday.').waitFor()
    await shot('97-person-window-date-check')
    await since.fill('2019')
    await bday.click()
    await win.locator('label:has-text("City") input').fill('Malmö')
    await win.locator('button[type=submit]').click()
    await page.waitForFunction(() => window.__store.personWindowClosed === 1)
    const annaSaved = await page.evaluate(() => window.__store.register.find((p) => p.id === '00000000000000a1'))
    if (annaSaved.city !== 'Malmö' || annaSaved.birthday !== '1980-05-17' || annaSaved.since !== '2019') throw new Error('not saved ' + JSON.stringify(annaSaved))
    // A new person's window starts in the choir it was opened from.
    url.search = '?person=new&choir=ch1'
    await page.goto(url.href)
    await win.locator('button[type=submit]').click()
    await win.locator('[role=status] >> text=Type a name.').waitFor()
    await win.locator('label:has-text("Name") input').fill('Dan Ny')
    await win.locator('button[type=submit]').click()
    await page.waitForFunction(() => window.__store.personWindowClosed === 2)
    const dan = await page.evaluate(() => window.__store.register.find((p) => p.name === 'Dan Ny'))
    if (!dan || dan.choir !== 'ch1') throw new Error('new person ' + JSON.stringify(dan))
    // Escape closes the window.
    url.search = '?person=00000000000000b2'
    await page.goto(url.href)
    await win.locator('form.form').waitFor()
    await page.keyboard.press('Escape')
    await page.waitForFunction(() => window.__store.personWindowClosed === 3)
    await page.evaluate(() => {
      delete window.__store.personWindows
      window.__store.register = []
      window.__store.groups = []
    })
    url.search = ''
    await page.goto(url.href)
    await page.waitForSelector('.splash', { state: 'detached' })
  })

  await step('cond_23 the register: an Excel template, the choir\'s app members in one click, and setlists under the choir they belong to', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Sune', folder: null, local: false }] }
      window.__store.roster = { members: [
        { member_id: 'm1', name: 'Testare Ett', part: 'S1', device_name: 'iPhone', joined: '2026-12-01', revoked: false },
        { member_id: 'm2', name: 'Testare Två', part: 'B2', device_name: 'Galaxy S10', joined: '2026-12-02', revoked: false },
        { member_id: 'm3', name: 'Borta', part: 'T1', device_name: 'iPad', joined: '2026-12-02', revoked: true },
        { member_id: 'm4', name: 'Testare Tre', part: '', device_name: 'Mac', joined: '2026-12-03', revoked: false },
      ], invites: [] }
      window.__store.register = []
      const it = { kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }
      window.__store.setlists.push({ id: 'g1', name: 'Sunes julkonsert', items: [it], origin: { choir_id: 'ch1', choir_name: 'Sune', conductor_name: 'Hans', set_id: 'g1', version: 2 } })
      window.__store.setlists.push({ id: 'g2', name: 'Sunes utkast', items: [it] })
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await menu('members')
    const reg = page.locator('.register[role=dialog]')
    await reg.waitFor()
    // The template, to fill in in Excel.
    await reg.locator('button:has-text("Excel template")').click()
    await reg.locator('[role=status] >> text=Template saved: /Users/h/Member template.xlsx').waitFor()
    // Those who joined in ChoirBird (not the removed one), in one click, once.
    await reg.locator('button:has-text("Add the 3 who have the app")').click()
    await reg.locator('[role=status] >> text=3 added from the app.').waitFor()
    // Someone with no part: a chip of their own, not pressed until chosen.
    const nopart = reg.locator('.parts button:has-text("No part: 1")')
    if ((await nopart.getAttribute('aria-pressed')) !== 'false') throw new Error('"No part" looks chosen')
    await nopart.click()
    if ((await reg.locator('tbody button.name').allInnerTexts()).join() !== 'Testare Tre') throw new Error('no-part filter')
    await reg.locator('.parts button:has-text("All parts")').click()
    for (const n of ['Testare Ett', 'Testare Två']) await reg.locator(`tbody tr:has-text("${n}") .app`).waitFor()
    await reg.locator('tr.group >> text=B2 · 1').waitFor()
    if (await reg.locator('button:has-text("who have the app")').count()) throw new Error('the app button stays after adding everyone')
    await page.keyboard.press('Escape')
    await reg.waitFor({ state: 'detached' })
    // Setlists under a heading for their choir, those of no choir last.
    const heads = await page.locator('.tablist .sethead').allInnerTexts()
    const low = heads.map((h) => h.toLowerCase())
    if (!low.includes('sune') || low.at(-1) !== 'not sent to a choir') throw new Error('headings: ' + heads.join('|'))
    const order = await page.locator('.tablist [role=tab]').allInnerTexts()
    if (order.indexOf('Sunes julkonsert') > order.indexOf('Sunes utkast')) throw new Error('choir group not first: ' + order.join(','))
    await page.click('[role=tab] >> text=Sunes julkonsert')
    await page.locator('.choirhead >> text=Sune').waitFor()
    await page.waitForTimeout(600)
    await shot('92-setlist-choir-heading')
    await page.click('[role=tab] >> text=Sunes utkast')
    if (await page.locator('.choirhead').count()) throw new Error('a setlist of no choir shows a choir')
    // The lists layout has the same headings.
    await page.click('.layoutsel button:has-text("Lists")')
    await page.locator('.rows .rowhead h3 >> text=Sune').waitFor()
    await page.click('.layoutsel button:has-text("Standard")')
    await page.evaluate(() => {
      window.__store.register = []
      window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'g1' && s.id !== 'g2')
    })
    await setEdition('choir')
  })

  await step('cond_21 a published setlist: its rename reaches the choir, and deleting it asks whether to remove it from the singers', async () => {
    await setEdition('conductor')
    await page.evaluate(() => {
      const it = (score) => ({ kind: 'score', score, start_page: null, note: '' })
      window.__store.setlists.push({ id: 'pub', name: 'Adventskonsert', items: [it('1:Lacrymosa')] })
      window.__store.setlists.push({ id: 'pub2', name: 'Luciakonsert', items: [it('1:Lacrymosa')] })
      window.__store.published = { ...(window.__store.published ?? {}), pub: 1, pub2: 1 }
      window.__store.changesSent = []
    })
    await page.reload()
    await page.click('[role=tab] >> text=Adventskonsert')
    await page.click('.libbar button:has-text("Rename")')
    await page.fill('.dlg input', 'Advent 2026')
    await page.click('.dlg button.primary')
    await page.waitForSelector('h2.setname >> text=Advent 2026')
    await page.waitForFunction(() => window.__store.changesSent.some((c) => c.op === 'rename' && c.oldName === 'Adventskonsert' && c.name === 'Advent 2026'))
    // Delete asks first (setting "Ask"); "Only here" keeps it with the choir.
    await page.click('.libbar button:has-text("Delete")')
    await page.waitForSelector('.dlg >> text=was sent to the choir')
    await shot('92-cond21-delete-ask')
    await page.click('.dlg button:has-text("Only here")')
    await page.waitForFunction(() => !window.__store.setlists.some((s) => s.id === 'pub'))
    if (await page.evaluate(() => window.__store.changesSent.some((c) => c.op === 'delete'))) throw new Error('kept setlist was removed from the choir')
    // "Remove from the choir too" sends the signed delete first.
    await page.click('[role=tab] >> text=Luciakonsert')
    await page.click('.libbar button:has-text("Delete")')
    await page.click('.dlg button:has-text("Remove from the choir too")')
    await page.waitForFunction(() => !window.__store.setlists.some((s) => s.id === 'pub2'))
    if (!(await page.evaluate(() => window.__store.changesSent.some((c) => c.op === 'delete' && c.setlist === 'pub2')))) throw new Error('delete not sent to the choir')
    // The setting decides without asking.
    await page.evaluate(() => {
      window.__store.setlists.push({ id: 'pub3', name: 'Vårsoaré', items: [] })
      window.__store.published = { ...window.__store.published, pub3: 1 }
    })
    await page.evaluate(() => window.__emit('open-settings', null))
    await page.waitForSelector('.settings h3 >> text=General')
    await page.click('.settings [role=radiogroup][aria-labelledby=ondel-l] button:has-text("Remove from the choir")')
    await page.waitForSelector('.settings [role=status] >> text=Saved')
    await page.click('.settings button.close')
    await page.reload()
    await page.click('[role=tab] >> text=Vårsoaré')
    await page.click('.libbar button:has-text("Delete")')
    // No choir question, only the usual confirmation.
    await page.waitForSelector('.dlg >> text=Delete the setlist "Vårsoaré"? The scores stay.')
    await page.click('.dlg button.primary')
    await page.waitForFunction(() => !window.__store.setlists.some((s) => s.id === 'pub3'))
    if (!(await page.evaluate(() => window.__store.changesSent.some((c) => c.op === 'delete' && c.setlist === 'pub3')))) throw new Error('setting did not remove from the choir')
    await page.evaluate(() => (window.__store.conductorSettings = null))
    await setEdition('choir')
  })

  await step('cond_21 a member hears of the conductor\'s rename and delete at the next fetch', async () => {
    await page.evaluate(() => {
      const o = (id) => ({ choir_id: 'ch1', choir_name: 'Kammarkören', conductor_name: 'Hans', set_id: id, version: 1 })
      window.__store.setlists.push({ id: 'm1', name: 'Julkonsert', items: [], origin: o('s1') })
      window.__store.setlists.push({ id: 'm2', name: 'Påskkonsert', items: [], origin: o('s2') })
      window.__store.choirChanges = [{ op: 'rename', set_id: 's1', name: 'Julkonsert 2026' }, { op: 'delete', set_id: 's2' }]
    })
    await page.reload()
    await page.waitForSelector('.notice >> text=Renamed: Julkonsert → Julkonsert 2026. Removed by the conductor: Påskkonsert.')
    await page.waitForSelector('[role=tab] >> text=Julkonsert 2026')
    if (await page.locator('[role=tab] >> text=Påskkonsert').count()) throw new Error('removed setlist still shown')
  })

  await step('data_04 a set or file that does not fit says how much space is needed, in words', async () => {
    await page.evaluate(() => { window.__store.choirErrors = ['Luciakonsert: no-room:412:57', 'Vårkonsert: waiting for a device'] })
    await page.reload()
    // The quiet sync at start tells only of the space, not of devices offline.
    const want = 'Luciakonsert: There is not enough space on this device: 412 MB needed, 57 MB free. Free up some space and try again.'
    await page.waitForSelector('.notice >> text=' + want)
    if (await page.locator('.notice >> text=/no-room|waiting for a device/').count()) throw new Error('raw error shown')
    await page.click('[role=tab] >> text=All scores').catch(() => {})
    await page.evaluate(() => { window.__store.noRoom = 'no-room:1300:200' })
    try {
      await page.setInputFiles('input[type=file]', { name: 'Messias.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4 m') })
      await page.waitForSelector('.notice >> text=“Messias.pdf” was not imported. There is not enough space on this device: 1300 MB needed, 200 MB free.')
      if (await page.locator('.notice >> text=/damaged/').count()) throw new Error('blamed the file')
    } finally {
      await page.evaluate(() => { window.__store.noRoom = null })
    }
  })

  await step('cond_01 set_03 a ConductorBird note for one score shows at the member in that set when the score is opened', async () => {
    await setEdition('conductor')
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.click('.rehearsal button:has-text("Note")')
    await page.fill('.rehearsal input[type=date]', '2026-12-02')
    await page.locator('.rehearsal label:has-text("Title") input').fill('Bara detta stycke')
    await page.fill('.rehearsal textarea', 'Tenorer: piano i t. 5.')
    // The "For" picker: whole set or one score of the set; pick the last score.
    const pick = page.locator('.rehearsal label:has-text("For") select').first()
    const opts = await pick.locator('option').allTextContents()
    if (opts[0] !== 'Whole set' || opts.length < 3) throw new Error('picker ' + opts)
    await pick.selectOption({ index: opts.length - 1 })
    await page.click('.rehearsal button:has-text("Save")')
    await page.waitForSelector('.rehearsal .notes strong >> text=Bara detta stycke')
    const sl = await page.evaluate(() => window.__store.setlists.find((s) => s.name === 'Vårkonsert'))
    const target = sl.rehearsal.find((n) => n.title === 'Bara detta stycke').score
    const idx = sl.items.findIndex((it) => it.kind === 'score' && it.score === target)
    const other = sl.items.findIndex((it) => it.kind === 'score' && it.score !== target)
    if (idx < 0 || other < 0) throw new Error('note score ' + target)
    // The member (ChoirBird) opens that score from the received set.
    await setEdition('choir')
    await page.click('[role=tab] >> text=Vårkonsert')
    await page.locator('ol.setlist > li').nth(idx).locator('button.open').click()
    await page.waitForSelector('.inspanel .reh >> text=Bara detta stycke')
    await page.waitForSelector('.inspanel .reh >> text=Genomdrag')
    await shot('87-member-note-for-piece')
    // Another score of the same set: only the whole-set note.
    await page.click('.top button[aria-label="Library"]')
    await page.locator('ol.setlist > li').nth(other).locator('button.open').click()
    if (!(await page.locator('.inspanel').count())) await page.click('.top button[aria-label="Instructions"]')
    await page.waitForSelector('.inspanel .reh >> text=Genomdrag')
    if (await page.locator('.inspanel >> text=Bara detta stycke').count()) throw new Error('note shown on the wrong score')
    await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
  })

  await step('about licence: About states AGPL-3.0 and where the source is', async () => {
    await page.click('header button[aria-label="About ChoirBird"]')
    const txt = await page.locator('.about').innerText()
    if (!txt.includes('GNU Affero General Public License, version 3')) throw new Error('no AGPL notice')
    if (!txt.includes('app store')) throw new Error('no app store permission mentioned')
    if (!/Source code for this version:\s*https:\/\/github\.com\/\S+\/tree\/\S+/.test(txt)) throw new Error('no source link to the exact version')
    if (!/Version:\s*\S+/.test(txt)) throw new Error('no version shown')
    if (!txt.includes('THIRD_PARTY_NOTICES.md')) throw new Error('no third-party notices')
    // The mock build has on-device note reading: homr and its data are credited.
    if (!txt.includes('homr') || !txt.includes('AGPL-3.0') || !txt.includes('DeepScoresV2')) throw new Error('homr not credited')
    await page.click('.about button.primary')
  })

  await step('NFR-14 About shows the one version every build carries (tauri.conf.json, the TestFlight number)', async () => {
    await page.click('header button[aria-label="About ChoirBird"]')
    const txt = await page.locator('.about').innerText()
    const conf = JSON.parse(fs.readFileSync(path.join(process.env.CANTOR_REPO || path.join(__dirname, '../..'), 'app/src-tauri/tauri.conf.json'), 'utf8'))
    const m = /Version:\s*(\S+)/.exec(txt)
    if (!m || m[1] !== conf.version) throw new Error(`About shows ${m && m[1]}, tauri.conf.json says ${conf.version}`)
    await page.click('.about button.primary')
  })

  await step('data_03 back up and restore a received backup', async () => {
    await page.click('header button[aria-label="About ChoirBird"]')
    await page.click('.about button:has-text("Back up now")')
    await page.waitForSelector('.about [role=status]')
    if ((await page.evaluate(() => window.__store.backups)) !== 1) throw new Error('backup not made')
    await page.click('.about button.primary')
    // A backup arrives via Files/AirDrop: the library asks before restoring.
    await page.evaluate(() => {
      window.__store.pending = ['ChoirBird 2026-11-20.cantorbackup']
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForSelector('.pending')
    await shot('15-pending-backup')
    await page.click('.pending button:has-text("Restore")')
    await page.click('.dlg button.primary')
    await page.waitForTimeout(400)
    if ((await page.evaluate(() => window.__store.restored)) !== 'ChoirBird 2026-11-20.cantorbackup') throw new Error('not restored')
    if (await page.locator('.pending').count()) throw new Error('prompt still shown')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).locator('button.open').click()
    await page.waitForSelector('.top h2')
  })

  await step('data_01 offline: no request left the device', async () => {
    if (page.__external.length) throw new Error('external requests: ' + page.__external.slice(0, 5).join(', '))
  })

  await step('view_03 phone width shows at least 2 bars per system', async () => {
    // Engrave the same score in a phone-sized pane (390 px wide) with the
    // app's own engraver and count bars on each system (line) of page 1.
    const res = await page.evaluate(async (xml) => {
      const { engrave } = await import('/src/lib/engrave.ts')
      const e = await engrave(xml, 390, 760)
      const host = document.createElement('div')
      host.style.cssText = 'position:fixed;left:0;top:0;width:390px;height:760px'
      host.innerHTML = e.render(1)
      document.body.appendChild(host)
      const systems = [...host.querySelectorAll('g.system')].map((s) => s.querySelectorAll('g.measure').length)
      host.remove()
      return systems
    }, require('fs').readFileSync(
      // A hymn-like 4/4 SATB score: Lacrymosa's 12/8 piano bars are too dense
      // for two to a phone line, and that is correct engraving.
      path.join(process.env.CANTOR_REPO || path.join(__dirname, '../..'), 'fixtures/musicxml/satb_chorale_24.musicxml'),
      'utf8',
    ))
    if (!res.length) throw new Error('no systems engraved')
    const min = Math.min(...res)
    console.log('     bars per system at 390 px:', res.join(','))
    if (min < 2) throw new Error('a system has fewer than 2 bars: ' + res.join(','))
  })

  await step('view_01 engraving matches its golden snapshot', async () => {
    const fixture = require('fs').readFileSync(
      path.join(process.env.CANTOR_REPO || path.join(__dirname, '../..'), 'fixtures/musicxml/satb_chorale_24.musicxml'),
      'utf8',
    )
    // Golden = number of pages, systems and bars, and bar order, for a fixed
    // pane. A change in Verovio or the layout settings shows up here.
    const got = await page.evaluate(async (xml) => {
      const { engrave } = await import('/src/lib/engrave.ts')
      const e = await engrave(xml, 744, 1000)
      const host = document.createElement('div')
      const pages = []
      for (let p = 1; p <= e.pages; p++) {
        host.innerHTML = e.render(p)
        pages.push([...host.querySelectorAll('g.system')].map((s) => s.querySelectorAll('g.measure').length))
      }
      return { pages: e.pages, systems: pages, bars: e.measurePage.size }
    }, fixture)
    const fs = require('fs')
    // Golden lives in the repo (public fixture), next to the harness sources.
    const golden = path.join(process.env.CANTOR_REPO || __dirname, 'tools/ui_harness/golden-engraving.json')
    const want = fs.existsSync(golden) ? JSON.parse(fs.readFileSync(golden, 'utf8')) : null
    if (process.env.UPDATE_GOLDEN || !want) {
      fs.writeFileSync(golden, JSON.stringify(got, null, 1))
      console.log('     golden written', JSON.stringify(got))
      if (!want && !process.env.UPDATE_GOLDEN) throw new Error('no golden yet; written, rerun')
    } else if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`layout changed: ${JSON.stringify(got)} vs ${JSON.stringify(want)}`)
    // PNG snapshot of page 1, compared within tolerance (anti-aliasing and
    // font hinting differ slightly between machines).
    const { PNG } = require('pngjs')
    const pixelmatch = require('pixelmatch')
    const svg = await page.evaluate(async (xml) => {
      const { engrave } = await import('/src/lib/engrave.ts')
      return (await engrave(xml, 744, 1000)).render(1)
    }, fixture)
    const snap = await page.context().newPage()
    await snap.setViewportSize({ width: 744, height: 1000 })
    await snap.setContent(`<html><body style="margin:0;background:#fff">${svg}</body></html>`)
    const png = PNG.sync.read(await snap.screenshot({ clip: { x: 0, y: 0, width: 744, height: 1000 } }))
    await snap.close()
    const goldenPng = path.join(process.env.CANTOR_REPO || path.join(__dirname, '../..'), 'tools/ui_harness/golden-engraving.png')
    if (process.env.UPDATE_GOLDEN || !fs.existsSync(goldenPng)) {
      fs.writeFileSync(goldenPng, PNG.sync.write(png))
      if (!process.env.UPDATE_GOLDEN) throw new Error('no golden PNG yet; written, rerun')
      return
    }
    const ref = PNG.sync.read(fs.readFileSync(goldenPng))
    if (ref.width !== png.width || ref.height !== png.height) throw new Error(`snapshot size ${png.width}x${png.height} vs ${ref.width}x${ref.height}`)
    const diff = pixelmatch(ref.data, png.data, null, png.width, png.height, { threshold: 0.2 })
    const frac = diff / (png.width * png.height)
    console.log(`     snapshot diff ${(frac * 100).toFixed(3)}% of pixels`)
    if (frac > 0.005) throw new Error(`engraving differs from golden PNG in ${(frac * 100).toFixed(2)}% of pixels`)
  })

  await step('view_06 dark and sepia themes keep text contrast >= 4.5:1', async () => {
    try {
    for (const skin of ['dark', 'sepia']) {
      await page.evaluate((s) => {
        localStorage.setItem('cantor.skin', s)
      }, skin)
      await page.reload()
      await page.waitForSelector('ul.scores > li')
      await page.addScriptTag({ path: require.resolve('axe-core/axe.min.js') })
      const v = await page.evaluate(async () => (await window.axe.run(document, { runOnly: ['color-contrast'] })).violations.flatMap((x) => x.nodes.map((n) => n.target.join(' ') + ' ' + n.any.map((a) => a.message).join('|'))))
      if (v.length) throw new Error(`${skin}: ${v.length} contrast violations: ${v.join('; ')}`)
    }
    } finally {
      // Later steps expect the system skin, also after a failure here.
      await page.evaluate(() => localStorage.setItem('cantor.skin', 'system'))
      await page.reload()
      await page.waitForSelector('ul.scores > li')
    }
  })

  await step('play_12 lock screen shows title and position (now playing updated from status)', async () => {
    // The lock-screen card is set natively from the status poll; here we
    // check the app polls status while playing so the card stays current.
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).locator('button.open').click()
    await page.waitForSelector('.transport .play')
    const n0 = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'status').length)
    await page.click('.transport .play')
    await page.waitForTimeout(1200)
    const n1 = await page.evaluate(() => window.__calls.filter((c) => c[0] === 'status').length)
    await page.click('.transport .play')
    if (n1 - n0 < 5) throw new Error('status not polled while playing: ' + (n1 - n0))
    await page.click('.top button[aria-label="Library"]')
  })

  await step('lib_06 correct a misread note on the notation', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Skannad' }).locator('button.open').click()
    await page.waitForSelector('.top h2 >> text=Scanned')
    if (await page.locator('.seg button:has-text("Notation")').count()) await page.click('.seg button:has-text("Notation")')
    await page.waitForSelector('.score svg g.note', { timeout: 20000 })
    await page.click('.top button:has-text("Correct notes")')
    // Tap the second note of the page.
    const note = page.locator('.score svg g.note').nth(1)
    const id = await note.getAttribute('data-id')
    const bb = await note.boundingBox()
    await page.mouse.click(bb.x + bb.width / 2, bb.y + bb.height / 2)
    await page.waitForSelector('.annbar >> text=Note selected')
    await page.click('.annbar button[aria-label="Up"]')
    await page.waitForTimeout(1500)
    const c = await page.evaluate(() => window.__store.corrections)
    const m = id.match(/^cn-(\d+)-(\d+)-(\d+)$/)
    if (!c?.length || c[0].file !== '1:Scanned' || c[0].edit !== 'up' || c[0].part !== +m[1] || c[0].measure !== +m[2] || c[0].note !== +m[3])
      throw new Error('correction not sent for the tapped note: ' + JSON.stringify(c) + ' ' + id)
    await shot('16-correct')
    // Bundled scores cannot be corrected: the button is not offered.
    await page.click('.top button[aria-label="Library"]')
    await page.locator('ul.scores > li', { hasText: 'Christmas Day' }).locator('button.open').click()
    await page.waitForSelector('.score svg g.note', { timeout: 20000 })
    if (await page.locator('.top button:has-text("Correct notes")').count()) throw new Error('offered on a bundled score')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('cond_22 ConductorBird: conductor row and menu, edit notes beside the PDF with keys, undo, bar check, lib_10 bars to check, keymap setting', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await setEdition('conductor')
    const tab0 = await page.evaluate(() => localStorage.getItem('cantor.tab'))
    // Editing turns the piece to its notation; later steps expect the PDF.
    const set0 = await page.evaluate(() => JSON.stringify(window.__store.settings['1:Lacrymosa'] ?? null))
    try {
    await page.evaluate(() => {
      window.__store.corrections = []
      const s = (window.__store.settings['1:Lacrymosa'] ??= { my_part: null, strips: [], tempo_percent: 100, view: 'pdf', choir: 'auto', presets: [], transpose: 0, hidden_parts: [] })
      // Earlier steps transposed this score; notes are edited untransposed.
      s.transpose = 0
      // A part hidden for reading still shows while the conductor edits.
      s.hidden_parts = [0]
      window.__store.barIssues = [{ part: 0, measure: 1, number: '2', voice: '1', staff: 1, have: 3, want: 4 }]
      window.__store.barDoubts = [{ measure: 2, number: '3', parts: [1], staves: [1] }, { measure: 3, number: '4', parts: [0, 1], staves: [0, 1] }]
      window.__store.conductorSettings = { code_step: 30, qr_join: true, on_delete: 'ask', keymap: 'musescore' }
    })
    await page.reload()
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await page.waitForSelector('.top h2')
    // The conductor's tools are a visible row in the reader, and in the menu bar.
    await page.waitForSelector('.condrow button[data-action="edit-notes"]')
    for (const a of ['staves', 'instructions']) if (!(await page.locator(`.condrow button[data-action="${a}"]`).count())) throw new Error('row lacks ' + a)
    await page.waitForFunction(() => (window.__store.menu ?? []).includes('edit-notes'))
    await page.click('.condrow button[data-action="edit-notes"]')
    // The original PDF beside the notes being edited; the first note selected.
    await page.waitForSelector('.editbar')
    await page.waitForSelector('.score.pdf.side')
    await page.waitForSelector('.score.editing svg g.note', { timeout: 20000 })
    await page.waitForSelector('.editbar .status >> text=Bar 1')
    const mac = await page.evaluate(() => /Mac/.test(navigator.platform))
    const mod = mac ? 'Meta' : 'Control'
    const last = () => page.evaluate(() => (window.__store.corrections ?? []).at(-1) ?? null)
    // MuseScore keys: Mod+→ next bar (bar 3 has the soprano's first notes),
    // → next note, 4 = eighth, ↑ a semitone (a "set" pitch).
    await page.keyboard.press(`${mod}+ArrowRight`)
    await page.keyboard.press(`${mod}+ArrowRight`)
    await page.waitForSelector('.editbar .status >> text=Bar 3')
    await page.keyboard.press('ArrowRight')
    // An edit must not redraw the screen: the PDF beside and the notation
    // pane stay the same elements, and no "Opening" overlay shows.
    await page.waitForSelector('.score.pdf.side canvas')
    await page.evaluate(() => {
      for (const s of ['.score.pdf.side', '.score.pdf.side canvas', '.score.editing']) document.querySelector(s).__keep = 1
      window.__flash = 0
      window.__flashObs = new MutationObserver(() => {
        if (document.querySelector('.loading')) window.__flash++
      })
      window.__flashObs.observe(document.body, { childList: true, subtree: true })
    })
    await page.keyboard.press('4')
    await page.waitForFunction(() => (window.__store.corrections ?? []).length === 1)
    const c1 = await last()
    if (c1.edit !== 'dur:eighth:0' || c1.file !== '1:Lacrymosa') throw new Error('duration edit ' + JSON.stringify(c1))
    // The score reloads after an edit; the same note stays selected.
    await page.waitForSelector('.score.editing g.picked', { timeout: 10000 }).catch(async () => {
      throw new Error('selection lost after the edit')
    })
    const kept = await page.evaluate(() => {
      window.__flashObs.disconnect()
      return { pdf: document.querySelector('.score.pdf.side')?.__keep, page: document.querySelector('.score.pdf.side canvas')?.__keep, notes: document.querySelector('.score.editing')?.__keep, flash: window.__flash }
    })
    if (!kept.pdf || !kept.page || !kept.notes || kept.flash) throw new Error('the edit redrew the screen ' + JSON.stringify(kept))
    // The edit reopened the piece; its instructions must not cover the editor.
    if (await page.locator('.inspanel').count()) throw new Error('instructions panel opened over the editor')
    await page.keyboard.press('ArrowUp')
    await page.waitForFunction(() => (window.__store.corrections ?? []).length === 2)
    if (!/^set:[A-G]:-?\d:\d$/.test((await last()).edit)) throw new Error('semitone edit ' + JSON.stringify(await last()))
    if (c1.measure !== (await last()).measure || c1.note !== (await last()).note) throw new Error('second edit hit another note')
    // Undo takes the last one back.
    await page.keyboard.press(`${mod}+z`)
    await page.waitForFunction(() => (window.__store.corrections ?? []).length === 1)
    await page.waitForSelector('.editbar .status >> text=Undone')
    // Phase 3: insert after, add to the chord, remove, lyrics, time signature.
    const n0 = (await last()).note
    await page.keyboard.press(`${mod}+Shift+c`)
    await page.waitForFunction(() => /^ins:C:-?\d:\d:\w+:\d$/.test((window.__store.corrections ?? []).at(-1)?.edit ?? ''))
    // The new note is selected: the one after the old chord.
    await page.waitForFunction((n) => document.querySelector('.score.editing g.picked')?.getAttribute('data-id')?.endsWith(`-${n + 1}`), n0)
    await page.keyboard.press(`${mod}+ArrowLeft`)
    await page.keyboard.press(`${mod}+ArrowRight`)
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('Shift+e')
    await page.waitForFunction(() => /^chord:E:-?\d:\d$/.test((window.__store.corrections ?? []).at(-1)?.edit ?? ''))
    await page.keyboard.press(`${mod}+Backspace`)
    await page.waitForFunction(() => (window.__store.corrections ?? []).at(-1)?.edit === 'del')
    await page.click('.editbar button:has-text("Lyrics")')
    await page.waitForSelector('.lyricin input')
    await page.keyboard.type('La-')
    await page.waitForFunction(() => (window.__store.lyrics ?? []).length === 1)
    await page.keyboard.type('cry ')
    await page.waitForFunction(() => (window.__store.lyrics ?? []).length === 2)
    const ly = await page.evaluate(() => window.__store.lyrics.map((l) => [l.text, l.syllabic, l.verse]))
    if (JSON.stringify(ly) !== JSON.stringify([['La', 'begin', 1], ['cry', 'end', 1]])) throw new Error('lyrics ' + JSON.stringify(ly))
    await page.keyboard.press('Escape')
    await page.waitForSelector('.lyricin', { state: 'detached' })
    await page.click('.editbar button:has-text("Time")')
    await page.fill('.dlg input', '3/4')
    await page.click('.dlg button.primary')
    await page.waitForFunction(() => (window.__store.corrections ?? []).at(-1)?.edit === 'time:3:4')
    await shot('cond-22-phase3')
    // The bar check: one bar does not add up; the chip goes there.
    await page.click('.editbar .barchip')
    await page.waitForSelector('.editbar .status >> text=Bar 2')
    // LIB-10: bars the note reading was unsure of: the chip steps through
    // them, "Checked" takes the mark off and goes on.
    const doubted = () => page.locator('.score.editing g.staff.bardoubt').count()
    // Only the staves in doubt: one in bar 3, two in bar 4.
    if ((await doubted()) !== 3) throw new Error('bars marked for checking: ' + (await doubted()))
    await page.click('.editbar .doubtchip')
    await page.waitForSelector('.editbar .status >> text=/unsure of bar 3 \\(/')
    await page.waitForFunction(() => document.querySelector('.score.editing g.picked')?.getAttribute('data-id')?.split('-')[2] === '2')
    // Both marks are really seen: thick coral lines on screen, one dashed.
    for (const [cls, dash] of [['g.measure.barbad > g.staff', false], ['g.staff.bardoubt', true]]) {
      const l = await page.evaluate((cls) => {
        const p = document.querySelector(`.score.editing ${cls} > path`)
        if (!p) return null
        const s = getComputedStyle(p)
        return { width: parseFloat(s.strokeWidth) * p.getScreenCTM().a, colour: s.stroke, dash: s.strokeDasharray !== 'none', html: p.outerHTML.slice(0, 200) }
      }, cls)
      if (!l || l.width < 1.2 || l.width > 4 || l.colour !== 'rgb(184, 62, 38)' || l.dash !== dash) throw new Error(`mark ${cls}: ` + JSON.stringify(l))
    }
    await shot('lib-10-bars-to-check')
    await page.click('.editbar button:has-text("Checked")')
    await page.waitForSelector('.editbar .status >> text=/unsure of bar 4 \\(/')
    if ((await page.locator('.doubtchip').innerText()) !== 'One bar to check' || (await doubted()) !== 2) throw new Error('mark still there')
    await page.click('.editbar button:has-text("Checked")')
    await page.waitForSelector('.editbar .status >> text=/last one/')
    if ((await page.locator('.doubtchip').count()) || (await doubted())) throw new Error('chip or mark left')
    // The keys, as a cheat sheet.
    await page.click('.editbar button:has-text("Keys")')
    await page.waitForSelector('.keyshelp >> text=Next note')
    await shot('cond-22-edit-notes')
    await page.click('.editbar button:has-text("Keys")')
    // NFR-08: the scan scrolls from the keyboard; the notes are not changed.
    const pane = page.locator('.score.pdf.side .pdfhost')
    const edits0 = await page.evaluate(() => window.__store.corrections.length)
    await pane.focus()
    const room = await pane.evaluate((el) => el.scrollHeight - el.clientHeight)
    const top0 = await pane.evaluate((el) => (el.scrollTop = 0))
    await page.keyboard.press('ArrowDown')
    if (room > 1 && (await pane.evaluate((el) => el.scrollTop)) <= top0) throw new Error('scan did not scroll')
    if ((await page.evaluate(() => window.__store.corrections.length)) !== edits0) throw new Error('scrolling the scan edited a note')
    // The divider: drag it until the scan is gone; it stays to bring it back.
    const sp = page.locator('.splitter[role=separator]')
    if ((await sp.getAttribute('aria-valuenow')) !== '50') throw new Error('split not 50/50: ' + (await sp.getAttribute('aria-valuenow')))
    const pdfW0 = (await page.locator('.score.pdf.side').boundingBox()).width
    const sb = await sp.boundingBox()
    await page.mouse.move(sb.x + sb.width / 2, sb.y + sb.height / 2)
    await page.mouse.down()
    await page.mouse.move(sb.x - pdfW0 / 2, sb.y + sb.height / 2, { steps: 4 })
    // The panes follow the pointer while dragging, not only on release.
    await page.waitForFunction((w) => {
      const r = document.querySelector('.score.pdf.side')?.getBoundingClientRect()
      return r && r.width < w * 0.75 && r.width > w * 0.25
    }, pdfW0)
    await page.mouse.move(sb.x - pdfW0 - 200, sb.y + sb.height / 2, { steps: 4 })
    await page.mouse.up()
    await page.waitForSelector('.score.pdf.side.gone', { state: 'attached' })
    if (await page.locator('.score.pdf.side').isVisible()) throw new Error('scan still shown')
    const sb2 = await sp.boundingBox()
    if (!sb2 || sb2.width < 8 || !(await sp.isVisible())) throw new Error('divider gone with the scan')
    if ((await sp.getAttribute('aria-valuenow')) !== '0' || (await sp.getAttribute('aria-valuetext')) !== 'Scan hidden') throw new Error('divider value ' + (await sp.getAttribute('aria-valuetext')))
    if ((await page.evaluate(() => localStorage.getItem('choirbird.splitPdf'))) !== '0') throw new Error('split not remembered')
    await shot('cond-22-scan-hidden')
    // Keys on the divider resize; they do not move the selected note.
    const st0 = await page.locator('.editbar .status').innerText()
    await sp.focus()
    await page.keyboard.press('ArrowRight')
    if ((await sp.getAttribute('aria-valuenow')) !== '10') throw new Error('arrow on divider: ' + (await sp.getAttribute('aria-valuenow')))
    await page.waitForSelector('.score.pdf.side:not(.gone)')
    if ((await page.locator('.editbar .status').innerText()) !== st0) throw new Error('divider keys moved the selection')
    // Enter (and a double click) hides the scan and brings it back.
    await page.keyboard.press('Enter')
    await page.waitForSelector('.score.pdf.side.gone', { state: 'attached' })
    await page.keyboard.press('Enter')
    if ((await sp.getAttribute('aria-valuenow')) !== '10') throw new Error('Enter did not bring the scan back')
    await page.keyboard.press('End')
    if ((await sp.getAttribute('aria-valuenow')) !== '85') throw new Error('End: ' + (await sp.getAttribute('aria-valuenow')))
    await sp.dblclick()
    await page.waitForSelector('.score.pdf.side.gone', { state: 'attached' })
    await sp.dblclick()
    await page.waitForSelector('.score.pdf.side:not(.gone)')
    await page.evaluate(() => localStorage.setItem('choirbird.splitPdf', '0.5'))
    // Another keymap (Finale): ↑ is a step in the key.
    await page.keyboard.press('Escape')
    await page.waitForSelector('.editbar', { state: 'detached' })
    await page.evaluate(() => (window.__store.conductorSettings.keymap = 'finale'))
    await page.click('.condrow button[data-action="edit-notes"]')
    await page.waitForSelector('.editbar .status >> text=Bar 1')
    // The first note is a rest: a letter gives it a pitch first.
    await page.keyboard.press('c')
    await page.waitForFunction(() => /^set:C:0:4$/.test((window.__store.corrections ?? []).at(-1)?.edit ?? ''))
    // Two bars on (bar 3 has the soprano's first notes), then ↑ = a step.
    await page.keyboard.press(`${mod}+ArrowRight`)
    await page.keyboard.press(`${mod}+ArrowRight`)
    await page.waitForSelector('.editbar .status >> text=Bar 3')
    await page.keyboard.press('ArrowUp')
    await page.waitForFunction(() => (window.__store.corrections ?? []).at(-1)?.edit === 'step:1')
    await page.keyboard.press('Escape')
    // The setlist page: the row sends, writes instructions and notes, and says when notes changed.
    await page.click('.top button[aria-label="Library"]')
    await page.evaluate(() => {
      const it = (score) => ({ kind: 'score', score, start_page: null, note: '' })
      window.__store.setlists.push({ id: 'c22', name: 'Rättad', items: [it('1:Lacrymosa')], origin: { choir_id: 'ch1', choir_name: 'Kören', conductor_name: 'Hans', set_id: 'c22', version: 3 } })
      window.__store.notesChanged = { c22: ['1:Lacrymosa'] }
    })
    await page.reload()
    await page.click('[role=tab] >> text=Rättad')
    await page.waitForSelector('.condrow >> text=Notes were corrected since the setlist was sent')
    await page.click('.condrow button[data-action="instructions"]')
    await page.waitForSelector('.setins textarea')
    await page.click('.setins button:has-text("Cancel")')
    await page.click('.condrow button[data-action="rehearsal"]')
    await page.waitForSelector('.rehearsal input, .rehearsal textarea')
    if (!(await page.evaluate(() => window.__store.menu.includes('publish')))) throw new Error('menu: publish not enabled on a setlist')
    } finally {
      await page.evaluate(() => {
        window.__store.setlists = window.__store.setlists.filter((s) => s.id !== 'c22')
        window.__store.barIssues = []
      })
      // The library remembers its tab; the "Rättad" setlist is gone again.
      await page.evaluate((t) => (t == null ? localStorage.removeItem('cantor.tab') : localStorage.setItem('cantor.tab', t)), tab0)
      await page.evaluate((s) => {
        const v = JSON.parse(s)
        if (v) window.__store.settings['1:Lacrymosa'] = v
        else delete window.__store.settings['1:Lacrymosa']
      }, set0)
      await setEdition('choir')
    }
  })

  await step('perf_04 backing track turns the pages of a PDF-only score', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    // Attach a recording through the ••• menu.
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.setInputFiles('.popover.more .track input[type=file]', { name: 'take1.m4a', mimeType: 'audio/mp4', buffer: Buffer.from('....ftypM4A ') })
    await page.waitForSelector('.transport .play')
    // Mark two turns through the panel (the button marks "next page at the
    // current time"), then move them to known times.
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track')
    await page.click('.popover.more .track button:has-text("Turn to page")')
    await page.waitForTimeout(200)
    const saved = await page.evaluate(() => window.__store.track.markers)
    if (saved.length !== 1 || saved[0][1] !== 2) throw new Error('marker not saved: ' + JSON.stringify(saved))
    await shot('17-track-panel')
    await page.evaluate(() => {
      window.__store.track.markers = [[0.5, 2], [1.0, 3]]
      window.__store.track.fired = new Set()
    })
    await page.click('.top button[aria-haspopup="dialog"]')
    const p0 = await page.locator('.pageno').textContent()
    await page.click('.transport .play')
    await page.waitForFunction(() => /^3/.test(document.querySelector('.pageno')?.textContent ?? ''), null, { timeout: 5000 })
    await page.click('.transport .play')
    const p1 = await page.locator('.pageno').textContent()
    if (!/^1/.test(p0) || !/^3/.test(p1)) throw new Error(`pages ${p0} -> ${p1}`)
    // The recording shows as a mixer channel.
    await page.click('.top button:has-text("Mixer")')
    await page.waitForSelector('.strip >> text=Backing track')
    await page.click('.top button:has-text("Hide mixer")')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 the score follows a recording: bars are marked by tapping along, and the marks can be removed', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track')
    // Marking starts the recording from the beginning.
    if (await page.locator('.popover.more .track details.adv:not([open])').count()) await page.click('.popover.more .track details.adv summary')
    await page.click('.popover.more .track button:has-text("Follow the recording")')
    await page.waitForSelector('.trackfloat button.tap:has-text("Bar 1 starts now")')
    await page.waitForTimeout(400)
    await page.click('.trackfloat button.tap')
    await page.waitForSelector('.trackfloat button.tap:has-text("Bar 2 starts now")')
    // Skip to bar 3.
    await page.fill('.trackfloat input[type=number]', '3')
    await page.locator('.trackfloat input[type=number]').dispatchEvent('change')
    await page.waitForSelector('.trackfloat button.tap:has-text("Bar 3 starts now")')
    await page.waitForTimeout(500)
    await page.click('.trackfloat button.tap')
    await page.waitForSelector('.trackfloat >> text=2 bars marked')
    await shot('17b-track-taps')
    await page.click('.trackfloat button:has-text("Done")')
    await page.waitForFunction(() => (window.__store.track?.anchors ?? []).length === 2)
    const marks = await page.evaluate(() => window.__store.track.anchors)
    if (marks[0][0] !== 0 || marks[1][0] !== 2 || !(marks[1][1] > marks[0][1])) throw new Error('marks: ' + JSON.stringify(marks))
    // The score was opened again and says it follows the recording.
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track >> text=The score follows the recording (2 bars marked).')
    if (await page.locator('.popover.more .track label:has-text("Start in the recording")').count()) throw new Error('the offset field shows although the marks set it')
    await page.click('.popover.more .track button:has-text("Remove the marks")')
    await page.waitForFunction(() => (window.__store.track?.anchors ?? []).length === 0)
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track label:has-text("Start in the recording")')
    await page.click('.top button[aria-haspopup="dialog"]')
    if (await page.locator('.transport .play[aria-label="Pause"]').count()) await page.click('.transport .play')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 one tap says where the music starts in the recording, and the parts are moved earlier or later by ear', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track')
    const T = '.popover.more .track '
    // The panel floats over the music: it must not let the notes show
    // through its text (it once did, on the Mac).
    const paper = await page.evaluate(() => {
      const s = getComputedStyle(document.querySelector('.popover.more'))
      return { bg: s.backgroundColor, blur: s.backdropFilter || s.webkitBackdropFilter }
    })
    if (/rgba\(.*,\s*0?\.\d+\)/.test(paper.bg) || paper.bg === 'transparent') throw new Error('the More panel is see-through: ' + paper.bg)
    // Marking bars is not the first thing offered any more.
    if (await page.locator(T + 'button:has-text("Follow the recording")').isVisible()) throw new Error('bar marking is not tucked away')
    const before = await page.evaluate(() => window.__store.track.offset_sec)
    // The recording plays alone from its beginning.
    await page.click(T + 'button:has-text("Set where the music starts")')
    await page.waitForSelector('.trackfloat ' + 'button.tap:has-text("The music starts now")')
    await page.waitForFunction(() => window.__store.partsSilent === true && window.__store.track.offset_sec === 0)
    await page.waitForSelector('.transport .play[aria-label="Pause"]')
    // Cancel puts everything back.
    await page.click('.trackfloat ' + 'button:has-text("Cancel")')
    await page.waitForFunction((b) => window.__store.partsSilent === false && window.__store.track.offset_sec === b, before)
    await page.waitForSelector('.transport .play[aria-label="Play"]')
    // Again, and tap when the music starts.
    await page.click(T + 'button:has-text("Set where the music starts")')
    await page.waitForSelector('.trackfloat ' + 'button.tap')
    await page.waitForTimeout(700)
    await shot('17e-track-start-listen')
    await page.click('.trackfloat ' + 'button.tap')
    // The parts are back, the start is saved, and both play from the start.
    await page.waitForSelector('.trackfloat ' + 'button:has-text("Parts earlier")')
    await page.waitForFunction(() => window.__store.partsSilent === false && window.__store.track.offset_sec > 0)
    const set = await page.evaluate(() => window.__store.track.offset_sec)
    await page.waitForSelector('.trackfloat ' + `strong:has-text("The music starts ${set.toFixed(2)} s into the recording")`)
    await page.waitForSelector('.transport .play[aria-label="Pause"]')
    // Parts later: the recording is 0.05 s further on at the start of the score.
    await page.click('.trackfloat ' + 'button:has-text("Parts later")')
    await page.waitForFunction((s) => Math.abs(window.__store.track.offset_sec - (s + 0.05)) < 1e-9, set)
    await page.click('.trackfloat ' + 'button:has-text("Parts earlier")')
    await page.click('.trackfloat ' + 'button:has-text("Parts earlier")')
    await page.waitForFunction((s) => Math.abs(window.__store.track.offset_sec - (s - 0.05)) < 1e-9, set)
    await shot('17f-track-start-check')
    await page.click('.trackfloat ' + 'button:has-text("Done")')
    await page.waitForSelector('.transport .play[aria-label="Play"]')
    // The first sound of a file can be found instead of tapped.
    await page.click(T + 'button:has-text("Set where the music starts")')
    await page.click('.trackfloat ' + 'button:has-text("Find the first sound automatically")')
    await page.waitForFunction(() => window.__store.track.offset_sec === 1.7 && window.__store.partsSilent === false)
    await page.waitForSelector('.trackfloat ' + 'strong:has-text("The music starts 1.70 s into the recording")')
    await page.click('.trackfloat ' + 'button:has-text("Done")')
    // The recording keeps a slightly different tempo: the parts drift. A
    // check later in the song, moved by ear, gives the recording's tempo.
    await page.click(T + 'button:has-text("Check later in the song")')
    await page.waitForSelector('.transport .play[aria-label="Pause"]')
    await page.waitForSelector('.trackfloat ' + 'button:has-text("Play from here again")')
    // Cancel changes nothing.
    await page.click('.trackfloat ' + 'button:has-text("Parts later")')
    await page.click('.trackfloat ' + 'button:has-text("Cancel")')
    await page.waitForFunction(() => window.__store.track.offset_sec === 1.7 && !window.__store.track.anchors.length)
    await page.click(T + 'button:has-text("Check later in the song")')
    await page.click('.trackfloat ' + 'button:has-text("Parts later")')
    await page.click('.trackfloat ' + 'button:has-text("Parts later")')
    await page.waitForFunction(() => Math.abs(window.__store.track.offset_sec - 1.8) < 1e-9)
    // These controls float over the score and the menu steps aside, so the
    // notes can be watched; the panel can be moved, by dragging and by keys.
    if (await page.locator('.popover.more').isVisible()) throw new Error('the menu still covers the score during the check')
    const grip = page.locator('.trackfloat .grip')
    const was = await page.locator('.trackfloat').boundingBox()
    const g = await grip.boundingBox()
    await page.mouse.move(g.x + g.width / 2, g.y + g.height / 2)
    await page.mouse.down()
    await page.mouse.move(g.x + g.width / 2 - 200, g.y + g.height / 2 - 150, { steps: 5 })
    await page.mouse.up()
    const moved = await page.locator('.trackfloat').boundingBox()
    if (Math.abs(moved.x - (was.x - 200)) > 2 || Math.abs(moved.y - (was.y - 150)) > 2) throw new Error(`the panel did not follow the drag: ${JSON.stringify([was, moved])}`)
    await grip.focus()
    await page.keyboard.press('ArrowLeft')
    const keyed = await page.locator('.trackfloat').boundingBox()
    if (Math.abs(keyed.x - (moved.x - 24)) > 2) throw new Error('the arrow keys do not move the panel')
    // It cannot be dragged off the screen.
    const g2 = await grip.boundingBox()
    await page.mouse.move(g2.x + 10, g2.y + 10)
    await page.mouse.down()
    await page.mouse.move(-500, -500, { steps: 3 })
    await page.mouse.up()
    const edge = await page.locator('.trackfloat').boundingBox()
    if (edge.x < -1 || edge.y < -1) throw new Error('the panel left the screen: ' + JSON.stringify(edge))
    if ((await page.locator('.trackfloat').getAttribute('aria-label')) !== 'Do they match here?') throw new Error('the panel has no name')
    // The tempo this gives is shown while the parts are moved (matching by
    // ear can land a whole beat off; a round number is a good sign).
    const lateBar = await page.evaluate(() => Math.floor(window.__boxes.length * 0.75))
    const live = ((120 * lateBar * 2) / (lateBar * 2 + 0.1)).toFixed(1)
    await page.waitForSelector('.trackfloat ' + `strong:has-text("The tempo of the recording becomes ${live} beats a minute")`)
    await shot('17h-track-later-check')
    await page.click('.trackfloat ' + 'button:has-text("Done")')
    // Two points: the start as it was, and the later bar 0.1 s further on.
    await page.waitForFunction(() => {
      const { anchors: a, offset_sec } = window.__store.track
      return a.length === 2 && a[0][0] === 0 && Math.abs(a[0][1] - 1.7) < 1e-9 && a[1][0] >= 4 && Math.abs(a[1][1] - (a[1][0] * 2 + 1.8)) < 1e-9 && Math.abs(offset_sec - 1.7) < 1e-9
    })
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T + '>> text=The score follows the tempo of the recording.')
    if (await page.locator(T + 'details.adv[open]').count()) throw new Error('bar marking opens for a fitted tempo')
    // The tempo of the recording can be typed instead: the start stays.
    const tempo = page.locator(T + 'label.row input[type=number][min="20"]')
    if ((await tempo.inputValue()) !== live) throw new Error('tempo shown: ' + (await tempo.inputValue()))
    await tempo.fill('115')
    await tempo.press('Tab')
    await page.waitForFunction((k) => {
      const a = window.__store.track.anchors
      return a.length === 2 && Math.abs(a[0][1] - 1.7) < 1e-9 && a[1][0] === k && Math.abs(a[1][1] - (1.7 + (k * 2 * 120) / 115)) < 1e-9
    }, lateBar)
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForFunction((sel) => document.querySelector(sel)?.value === '115.0', T + 'label.row input[type=number][step="0.1"][min="20"]')
    await page.click(T + 'button:has-text("Use the tempo in the score again")')
    await page.waitForFunction(() => !window.__store.track.anchors.length && Math.abs(window.__store.track.offset_sec - 1.7) < 1e-9)
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T + 'button:has-text("Set where the music starts")')
    // Closing the panel while the recording plays alone brings the parts back.
    await page.click(T + 'button:has-text("Set where the music starts")')
    await page.waitForFunction(() => window.__store.partsSilent === true)
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForFunction(() => window.__store.partsSilent === false && window.__store.track.offset_sec === 1.7)
    if (await page.locator('.transport .play[aria-label="Pause"]').count()) await page.click('.transport .play')
    // Back to no start, for the steps after this one.
    await page.evaluate(() => (window.__store.track.offset_sec = 0))
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 the later bars are found by listening after one tap, and a recording without a beat says so', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track')
    if (await page.locator('.popover.more .track details.adv:not([open])').count()) await page.click('.popover.more .track details.adv summary')
    await page.click('.popover.more .track button:has-text("Follow the recording")')
    await page.waitForSelector('.trackfloat button.tap:has-text("Bar 1 starts now")')
    // Nothing to listen from before a bar is marked.
    const auto = page.locator('.trackfloat button:has-text("Find the rest of the bars automatically")')
    if (!(await auto.isDisabled())) throw new Error('listening is offered before any bar is marked')
    await page.waitForTimeout(400)
    await page.click('.trackfloat button.tap')
    await page.waitForSelector('.trackfloat >> text=1 bars marked')
    // No beat: it says so and the tapping goes on.
    await page.evaluate(() => (window.__store.noBeat = true))
    await auto.click()
    await page.waitForSelector('.trackfloat [role=alert] >> text=No clear beat was heard')
    if ((await page.evaluate(() => (window.__store.track?.anchors ?? []).length)) !== 0) throw new Error('marks were saved without a beat')
    await page.waitForSelector('.trackfloat button.tap')
    await shot('17c-track-no-beat')
    // A beat: the bars from the tapped one on are saved.
    await page.evaluate(() => (window.__store.noBeat = false))
    await auto.click()
    await page.waitForFunction(() => (window.__store.track?.anchors ?? []).length === 8)
    const found = await page.evaluate(() => window.__store.track.anchors)
    if (found[0][0] !== 0 || found[7][0] !== 7 || Math.abs(found[7][1] - found[0][1] - 14) > 1e-6) throw new Error('found: ' + JSON.stringify(found))
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector('.popover.more .track >> text=The score follows the recording (8 bars marked).')
    await shot('17d-track-found')
    await page.click('.popover.more .track button:has-text("Remove the marks")')
    await page.waitForFunction(() => (window.__store.track?.anchors ?? []).length === 0)
    if (await page.locator('.popover.more').count()) await page.click('.top button[aria-haspopup="dialog"]')
    if (await page.locator('.transport .play[aria-label="Pause"]').count()) await page.click('.transport .play')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 a song from Apple Music can be the recording on iPhone and iPad: chosen, bars marked, removed; not offered elsewhere', async () => {
    const openMine = async () => {
      if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
      await page.click('[role=tab] >> text=All scores')
      await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
      await page.waitForSelector('.pdfhost canvas')
      await page.click('.top button[aria-haspopup="dialog"]')
      await page.waitForSelector('.popover.more .track')
    }
    const more = async () => {
      if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
      await page.waitForSelector('.popover.more .track')
    }
    // Without a recording, and not on an Apple device: only a file is offered.
    await page.evaluate(() => {
      window.__store.track = null
      window.__store.appleMusic = false
    })
    await openMine()
    await page.waitForSelector('.popover.more .track button:has-text("Add recording")')
    if (await page.locator('.popover.more .track button:has-text("Apple Music")').count()) throw new Error('Apple Music offered where it cannot play')
    await page.click('.top button[aria-haspopup="dialog"]')
    // The singer has said no to the music library: the panel says what to do.
    await page.evaluate(() => (window.__store.appleMusic = 'denied'))
    await openMine()
    await page.click('.popover.more .track button:has-text("Choose a song from Apple Music")')
    await page.waitForSelector('.popover.more .track [role=alert] >> text=Allow Media & Apple Music')
    // Allowed: the song is chosen and shown with what it needs.
    await page.evaluate(() => (window.__store.appleMusic = true))
    await page.click('.popover.more .track button:has-text("Choose a song from Apple Music")')
    await page.waitForFunction(() => window.__store.track?.apple?.store_id === '1440818588')
    await more()
    await page.waitForSelector('.popover.more .track >> text=Apple Music: Uptown Funk – Mark Ronson')
    await page.waitForSelector('.popover.more .track >> text=not through the mixer')
    // No page turns on a song the app cannot hear, and no file buttons.
    if (await page.locator('.popover.more .track button:has-text("Turn to page")').count()) throw new Error('turn markers offered for an Apple Music song')
    if (await page.locator('.popover.more .track button:has-text("Replace recording")').count()) throw new Error('file buttons shown for an Apple Music song')
    // Bars are marked the same way as for a file.
    if (await page.locator('.popover.more .track details.adv:not([open])').count()) await page.click('.popover.more .track details.adv summary')
    await page.click('.popover.more .track button:has-text("Follow the recording")')
    await page.waitForSelector('.trackfloat button.tap:has-text("Bar 1 starts now")')
    await page.waitForTimeout(400)
    await page.click('.trackfloat button.tap')
    await page.waitForSelector('.trackfloat >> text=1 bars marked')
    await shot('17c-apple-music')
    await page.click('.trackfloat button:has-text("Done")')
    await page.waitForFunction(() => (window.__store.track?.anchors ?? []).length === 1)
    await more()
    await page.waitForSelector('.popover.more .track >> text=The score follows the recording (1 bars marked).')
    // Removing the song leaves the score without a recording.
    await page.click('.popover.more .track button:has-text("Remove the song")')
    await page.waitForFunction(() => window.__store.track === null)
    await more()
    await page.waitForSelector('.popover.more .track button:has-text("Add recording")')
    await page.click('.top button[aria-haspopup="dialog"]')
    if (await page.locator('.transport .play[aria-label="Pause"]').count()) await page.click('.transport .play')
    await page.evaluate(() => (window.__store.appleMusic = false))
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 a song the conductor chose comes with the set as an offer: not used until the singer says yes, and no is no', async () => {
    const T = '.popover.more .track '
    const song = { store_id: '1440818588', title: 'Uptown Funk', artist: 'Mark Ronson', album: 'Uptown Special', duration_sec: 270 }
    const reopen = async () => {
      if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
      await page.click('[role=tab] >> text=All scores')
      await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
      await page.waitForSelector('.pdfhost canvas')
      // The menu may still be open from before.
      if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
      await page.waitForSelector(T)
    }
    await page.evaluate((s) => {
      window.__store.track = null
      window.__store.appleMusic = 'denied'
      window.__store.offeredSong = s
    }, song)
    await reopen()
    await page.waitForSelector(T + '>> text=The conductor has chosen a song from Apple Music: Uptown Funk – Mark Ronson')
    // Not in use yet: nothing plays from Apple Music, and a file can still be added.
    if (await page.evaluate(() => !!window.__store.track)) throw new Error('an offered song is already in use')
    await page.waitForSelector(T + 'button:has-text("Add recording")')
    await shot('17i-apple-music-offer')
    // Yes, but the singer does not allow Apple Music: it says so and stays an offer.
    await page.click(T + 'button:has-text("Use the song")')
    await page.waitForSelector(T + '[role=alert] >> text=The app may not use Apple Music')
    await page.evaluate(() => (window.__store.appleMusic = true))
    await page.click(T + 'button:has-text("Use the song")')
    await page.waitForFunction(() => window.__store.track?.apple?.store_id === '1440818588' && window.__store.track.offset_sec === 0.35)
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T + '>> text=Apple Music: Uptown Funk – Mark Ronson')
    if (await page.locator(T + 'button:has-text("Use the song")').count()) throw new Error('the offer stays after yes')
    // No thanks: the offer goes and nothing is set.
    await page.evaluate((s) => {
      window.__store.track = null
      window.__store.offeredSong = s
    }, song)
    await reopen()
    await page.click(T + 'button:has-text("No thanks")')
    await page.waitForFunction(() => !window.__store.offeredSong && !window.__store.track)
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T + 'button:has-text("Add recording")')
    if (await page.locator(T + 'button:has-text("Use the song")').count()) throw new Error('the offer stays after no')
    await page.evaluate(() => (window.__store.appleMusic = false))
    await page.click('.top button[aria-label="Library"]')
  })

  await step('perf_04 on the Mac a song from Apple Music is found by searching: not set up, nothing found, chosen, another chosen', async () => {
    const T = '.popover.more .track '
    await page.evaluate(() => {
      window.__store.track = null
      window.__store.appleMusic = 'search'
      window.__store.appleSetUp = false
    })
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('[role=tab] >> text=All scores')
    await page.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T)
    // No system picker: a search field opens instead.
    await page.click(T + 'button:has-text("Choose a song from Apple Music")')
    const field = page.locator(T + 'input[type=search]')
    await field.waitFor()
    const go = page.locator(T + 'form.search button[type=submit]')
    if (!(await go.isDisabled())) throw new Error('search offered without a word')
    // MusicKit is not turned on for the app: it says so.
    await field.fill('uptown')
    await go.click()
    await page.waitForSelector(T + '[role=alert] >> text=Apple Music is not turned on for this app yet')
    await page.evaluate(() => (window.__store.appleSetUp = true))
    // Nothing found.
    await field.fill('nothing here')
    await field.press('Enter')
    await page.waitForSelector(T + '>> text=No songs were found.')
    // Found: title, artist, album and length, to tell recordings apart.
    await field.fill('uptown funk')
    await field.press('Enter')
    await page.waitForSelector(T + 'ul.songs li >> nth=1')
    const first = await page.locator(T + 'ul.songs li button').first().innerText()
    if (!/Uptown Funk/.test(first) || !/Mark Ronson · Uptown Special · 4:30/.test(first)) throw new Error('song row: ' + first)
    await shot('17g-apple-music-search')
    // A Mac that cannot play the song says so, and keeps the list.
    await page.evaluate(() => (window.__store.appleCanPlay = false))
    await page.locator(T + 'ul.songs li button').first().click()
    await page.waitForSelector(T + '[role=alert] >> text=This Mac could not play the song')
    if (await page.evaluate(() => !!window.__store.track)) throw new Error('a song that cannot be played was saved')
    await page.evaluate(() => (window.__store.appleCanPlay = true))
    await page.locator(T + 'ul.songs li button').first().click()
    await page.waitForFunction(() => window.__store.track?.apple?.store_id === '1440818588' && window.__store.track.apple.album === 'Uptown Special')
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.waitForSelector(T + '>> text=Apple Music: Uptown Funk – Mark Ronson')
    if (await page.locator(T + 'input[type=search]').count()) throw new Error('the search stays open after a song is chosen')
    // Another song replaces it.
    await page.click(T + 'button:has-text("Choose another song")')
    await page.locator(T + 'input[type=search]').fill('uptown')
    await page.locator(T + 'input[type=search]').press('Enter')
    await page.locator(T + 'ul.songs li button').nth(1).click()
    await page.waitForFunction(() => window.__store.track?.apple?.store_id === '1440818999')
    if (!(await page.locator('.popover.more').count())) await page.click('.top button[aria-haspopup="dialog"]')
    await page.click(T + 'button:has-text("Remove the song")')
    await page.waitForFunction(() => window.__store.track === null)
    if (await page.locator('.popover.more').count()) await page.click('.top button[aria-haspopup="dialog"]')
    await page.evaluate(() => (window.__store.appleMusic = false))
    await page.click('.top button[aria-label="Library"]')
  })

  await step('data_02 choose a sync folder and sync', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    const before = await page.evaluate(() => window.__store.syncs ?? 0)
    if (before < 1) throw new Error('library did not sync on launch')
    await page.click('header button[aria-label="About ChoirBird"]')
    await page.click('.about button:has-text("Choose folder")')
    await page.waitForSelector('.about >> text=Syncing with the folder')
    await page.waitForSelector('.about >> text=Synced: 2 changes sent, 1 received')
    await shot('18-sync')
    await page.click('.about button:has-text("Stop syncing")')
    await page.waitForSelector('.about button:has-text("Choose folder")')
    await page.click('.about button.primary')
  })

  await step('nfr_10 swedish', async () => {
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.click('header button[aria-label="About ChoirBird"]')
    await page.selectOption('.about select', 'sv')
    await page.waitForSelector('text=Licenser')
    await shot('10-about-sv')
    await page.click('.about button.primary')
    await page.waitForSelector('text=Alla noter')
    await shot('11-library-sv')
  })

  // Phase P first run. Swedish is on after the nfr_10 step above.
  await step('lib_01 Getting started: how to add scores and the demo; the demo is never in the score list', async () => {
    if (await page.locator('.top button[aria-label="Bibliotek"]').count()) await page.click('.top button[aria-label="Bibliotek"]')
    // Dismissed (the default in these tests): no card, no demo anywhere.
    if (await page.locator('.welcome').count()) throw new Error('Getting started shown after "do not show again"')
    if (await page.locator('ul.scores > li', { hasText: '(demo)' }).count()) throw new Error('demo listed among scores')
    await page.evaluate(() => {
      window.__store.hints = ['tour']
      for (const f of ['1:Mine', '1:Scanned']) window.__removeScore(f, true)
    })
    await page.reload()
    await page.waitForSelector('.welcome .trycard')
    const txt = await page.locator('.welcome').innerText()
    for (const w of ['Importera', 'AirDrop', 'Filer', 'Lacrymosa']) if (!txt.includes(w)) throw new Error('welcome lacks ' + w)
    if (await page.locator('ul.scores > li', { hasText: '(demo)' }).count()) throw new Error('demo listed among scores')
    await shot('40-first-run-sv')
  })

  await step('lib_01 intro hint comes back until "do not show again" is ticked, then stays away', async () => {
    await page.evaluate(() => { window.__store.hints = ['tour'] })
    await page.reload()
    await page.waitForSelector('.welcome .trycard')
    await page.click('.welcome .trycard')
    await page.waitForSelector('.readerhint')
    const txt = await page.locator('.readerhint').innerText()
    if (!/takt/.test(txt) || !/mixer/i.test(txt)) throw new Error('hint text: ' + txt)
    await shot('41-reader-hint-sv')
    // OK without the box: the hint is shown again next time.
    await page.click('.readerhint button.primary')
    await page.waitForSelector('.readerhint', { state: 'detached' })
    if ((await page.evaluate(() => window.__store.hints)).includes('reader')) throw new Error('saved without the box ticked')
    await page.reload()
    await page.waitForSelector('.welcome .trycard')
    await page.click('.welcome .trycard')
    await page.waitForSelector('.readerhint')
    // Tick "do not show again": remembered in the store, never shown again.
    await page.check('.readerhint label:has-text("Visa inte igen") input')
    await page.click('.readerhint button.primary')
    await page.waitForSelector('.readerhint', { state: 'detached' })
    if (!(await page.evaluate(() => window.__store.hints)).includes('reader')) throw new Error('hint not saved in the store')
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    if (await page.locator('.welcome').count()) throw new Error('Getting started still shown')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.waitForTimeout(500)
    if (await page.locator('.readerhint').count()) throw new Error('hint shown again')
  })

  await step('lib_01 "do not show again" hides only Getting started; About brings it back', async () => {
    await page.evaluate(() => { window.__store.hints = ['tour'] })
    await page.reload()
    await page.waitForSelector('.welcome')
    const own = await page.locator('ul.scores > li').count()
    await page.check('.welcome label:has-text("Visa inte igen") input')
    await page.click('.welcome button:has-text("Stäng")')
    await page.waitForSelector('.welcome', { state: 'detached' })
    if ((await page.locator('ul.scores > li').count()) !== own) throw new Error('scores disappeared with Getting started')
    if (!(await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).count())) throw new Error('own Lacrymosa gone')
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    if (await page.locator('.welcome').count()) throw new Error('Getting started back after reload')
    // About > Show Getting started.
    await page.click('header button[aria-label="Om ChoirBird"]')
    await page.click('.about button:has-text("Visa Kom igång")')
    await page.click('.about button.primary')
    await page.waitForSelector('.welcome .trycard')
    if ((await page.evaluate(() => window.__store.hints)).includes('reader')) throw new Error('hint not cleared')
  })

  await step('lib_01 hint has no animation with reduced motion', async () => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.evaluate(() => { window.__store.hints = ['tour'] })
    await page.reload()
    await page.waitForSelector('.welcome .trycard')
    await page.click('.welcome .trycard')
    await page.waitForSelector('.readerhint')
    const anim = await page.locator('.readerhint').evaluate((e) => getComputedStyle(e).animationName)
    if (anim !== 'none') throw new Error('animation: ' + anim)
    await page.click('.readerhint button.primary')
    await page.emulateMedia({ reducedMotion: 'no-preference' })
  })

  await step('and_04 on Android a picked file is sent as base64 JSON (Tauri there passes no raw bytes)', async () => {
    const ctx5 = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 1, hasTouch: true })
    const p5 = await ctx5.newPage()
    // Before mock.js: the first navigator.userAgent override wins (mock.js
    // sets its own for the score URL branch; an Android UA takes that too).
    await p5.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Linux; Android 12; SM-G973F) Harness' })
    })
    await require('./mock.js').setup(p5, DIR)
    try {
      await p5.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p5.waitForSelector('.splash', { state: 'detached' })
      await p5.click('[role=tab] >> text=All scores').catch(() => {})
      await p5.setInputFiles('input[type=file]', { name: 'Hymn.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4 hymn') })
      await p5.waitForFunction(() => window.__calls.some((c) => c[0] === 'import_bytes'))
      const body = await p5.evaluate(() => window.__calls.find((c) => c[0] === 'import_bytes')[1])
      if (!body || typeof body.data !== 'string') throw new Error('body is not {data}: ' + JSON.stringify(body).slice(0, 80))
      if (Buffer.from(body.data, 'base64').toString() !== '%PDF-1.4 hymn') throw new Error('base64 does not round-trip')
      // iOS and desktop still send raw bytes (checked by the main page's user agent).
      const raw = await page.evaluate(async () => {
        const { api } = await import('/src/lib/api.ts')
        window.__calls.length = 0
        await api.importFile(new File([new Uint8Array([37, 80, 68, 70])], 'x.pdf'))
        const a = window.__calls.find((c) => c[0] === 'import_bytes')[1]
        return a instanceof Uint8Array
      })
      if (!raw) throw new Error('non-Android import no longer sends raw bytes')
    } finally {
      await ctx5.close()
    }
  })

  await step('and_05 Android shows Android words, never iPhone, AirDrop, iCloud or the Files app', async () => {
    const ctx6 = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 1, hasTouch: true })
    const p6 = await ctx6.newPage()
    await p6.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Linux; Android 12; SM-G973F) Harness' })
    })
    await require('./mock.js').setup(p6, DIR)
    const apple = /iPhone|iPad|AirDrop|iCloud|Files app|appen Filer|På min|On My|Files ›|Filer ›/
    try {
      for (const lang of ['en', 'sv']) {
        await p6.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
        await p6.evaluate((l) => {
          localStorage.setItem('cantor.lang', l)
          window.__store.hints = ['tour']
        }, lang)
        await p6.reload()
        await p6.waitForSelector('.splash', { state: 'detached' })
        await p6.waitForSelector('.welcome')
        const welcome = await p6.locator('.welcome').innerText()
        if (apple.test(welcome)) throw new Error(`${lang} Getting started: ${welcome.match(apple)[0]}`)
        if (!/Android|Google|Dela|Share|Nedladdningar|Downloads/.test(welcome)) throw new Error(`${lang} Getting started has no Android way: ${welcome}`)
        // About: sync and backup hints.
        await p6.click('header button:has-text("About"), header button:has-text("Om")')
        await p6.waitForSelector('.about, [role=dialog]')
        const about = await p6.locator('.about, [role=dialog]').first().innerText()
        if (apple.test(about)) throw new Error(`${lang} About: ${about.match(apple)[0]}`)
      }
      // The Apple wording is unchanged on iOS (main page: non-Android UA).
      const ios = await page.evaluate(async () => {
        const { t } = await import('/src/lib/i18n.svelte.ts')
        return t('first.share')
      })
      if (!/AirDrop/.test(ios)) throw new Error('iOS lost AirDrop: ' + ios)
      // Android's picker filters by MIME type and greys out .mxl,
      // .musicxml and .cantorbackup (no MIME it knows): no filter there.
      await p6.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p6.waitForSelector('.splash', { state: 'detached' })
      const acc = await p6.evaluate(() => [...document.querySelectorAll('input[type=file]')].map((i) => i.getAttribute('accept')))
      if (!acc.length || acc.some((a) => a)) throw new Error('Android file inputs still filter: ' + JSON.stringify(acc))
      // (The main page may be in the reader here, with no file input: ask the helper.)
      const iosAcc = await page.evaluate(async () => (await import('/src/lib/i18n.svelte.ts')).pickerAccept('.mxl,.pdf'))
      if (!iosAcc || !iosAcc.includes('.mxl')) throw new Error('iOS lost its file filter: ' + iosAcc)
      // Practice-track export: M4A needs Apple's encoder, so Android
      // exports WAV and does not offer M4A.
      const fmts = await p6.evaluate(async () => {
        const { exportFormats } = await import('/src/lib/i18n.svelte.ts')
        return exportFormats()
      })
      if (JSON.stringify(fmts) !== '["wav"]') throw new Error('Android export formats: ' + JSON.stringify(fmts))
      const iosFmts = await page.evaluate(async () => (await import('/src/lib/i18n.svelte.ts')).exportFormats())
      if (JSON.stringify(iosFmts) !== '["m4a","wav"]') throw new Error('iOS export formats: ' + JSON.stringify(iosFmts))
    } finally {
      await ctx6.close()
    }
  })

  await step('cond_18 Windows and Mac say Click, never AirDrop or the Files app, in Getting started', async () => {
    const ctx7 = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, hasTouch: false })
    const p7 = await ctx7.newPage()
    await p7.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0 Harness' })
    })
    await require('./mock.js').setup(p7, DIR)
    const apple = /iPhone|iPad|AirDrop|iCloud|Files app|appen Filer|På min|On My|Tap |Tryck /
    try {
      for (const [lang, word] of [['en', 'Click Import'], ['sv', 'Klicka på Importera']]) {
        await p7.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
        await p7.evaluate((l) => {
          localStorage.setItem('cantor.lang', l)
          window.__store.hints = ['tour']
        }, lang)
        await p7.reload()
        await p7.waitForSelector('.splash', { state: 'detached' })
        await p7.waitForSelector('.welcome')
        const welcome = await p7.locator('.welcome').innerText()
        if (apple.test(welcome)) throw new Error(`${lang} Getting started: ${welcome.match(apple)[0]}`)
        if (!welcome.includes(word)) throw new Error(`${lang} Getting started lacks "${word}": ${welcome}`)
        if ((await p7.locator('.welcome ul.how > li').count()) !== 1) throw new Error('empty list items left in Getting started')
      }
      // iPad keeps its words (main page: Macintosh with touch).
      const ios = await page.evaluate(async () => (await import('/src/lib/i18n.svelte.ts')).t('first.import'))
      if (!/^Tap|^Tryck/.test(ios)) throw new Error('iPad lost Tap: ' + ios)
    } finally {
      await ctx7.close()
    }
  })

  await step('cond_19 after leaked keys were replaced the library says so once, with what was done', async () => {
    await page.evaluate(() => {
      localStorage.setItem('cantor.lang', 'en')
      window.__store.exposure = {
        paths: ['.conductor/conductor.json', 'p2p/p2p.key'],
        p2p_reset: true,
        key_replaced: true,
        choirs_done: ['srv1', 'srv2'],
        folder_choirs: ['Kören'],
      }
    })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    const dlg = page.locator('.dlg[role="dialog"]')
    await dlg.waitFor()
    const text = await dlg.innerText()
    for (const want of ['were replaced', '.conductor, p2p', 'signing key is new', '2 choirs', 'Kören']) {
      if (!text.includes(want)) throw new Error(`report lacks "${want}": ${text}`)
    }
    await dlg.getByRole('button', { name: 'OK' }).click()
    await dlg.waitFor({ state: 'detached' })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    await page.waitForTimeout(400)
    if (await page.locator('.dlg[role="dialog"]').count()) throw new Error('the report showed twice')
  })

  await step('cond_18 on Windows the Conductor menu shortcuts work from the page: Ctrl+Shift+M opens the register, F1 the help', async () => {
    const ctx8 = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, hasTouch: false })
    const p8 = await ctx8.newPage()
    await p8.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0 Harness' })
      sessionStorage.setItem('__edition', 'conductor')
    })
    await require('./mock.js').setup(p8, DIR)
    try {
      await p8.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p8.evaluate(() => {
        localStorage.setItem('cantor.lang', 'en')
        window.__store.hints = ['tour']
        window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [{ choir_id: 'ch1', name: 'Kammarkören', folder: null, local: false }] }
        window.__store.register = []
      })
      await p8.reload()
      await p8.waitForSelector('.splash', { state: 'detached' })
      await p8.waitForFunction(() => (window.__store.menu ?? []).includes('members'))
      await p8.locator('body').click({ position: { x: 5, y: 5 } })
      await p8.keyboard.press('Control+Shift+M')
      await p8.locator('.register[role=dialog]').waitFor()
      await p8.locator('.register button:has-text("Close")').first().click()
      await p8.locator('.register[role=dialog]').waitFor({ state: 'detached' })
      // Typing in a field: the shortcut still works, plain letters do not.
      await p8.fill('input[type=search], input[placeholder^="Search"]', 'm')
      if (await p8.locator('.register[role=dialog]').count()) throw new Error('a letter opened the register')
      await p8.keyboard.press('F1')
      await p8.waitForFunction(() => (window.__store.emitted ?? []).includes('open-help'))
      await p8.locator('[role=dialog]:has-text("Help")').first().waitFor()
    } finally {
      await ctx8.close()
    }
  })

  await step('and_07 Android reminds to keep a backup outside the app, and hides folder sync it cannot do', async () => {
    const ctx7 = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 1, hasTouch: true })
    const p7 = await ctx7.newPage()
    await p7.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Linux; Android 14; XQ-CT54) Harness' })
    })
    await require('./mock.js').setup(p7, DIR)
    // Library view in English (a fresh start may open the demo score).
    const ready = async () => {
      await p7.waitForSelector('.splash', { state: 'detached' })
      await p7.evaluate(async () => (await import('/src/lib/i18n.svelte.ts')).setLang('en'))
      if (await p7.locator('main.reader').count())
        await p7.click('.top button[aria-label="Library"], .top button[aria-label="Bibliotek"]')
    }
    try {
      await p7.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p7.evaluate(() => {
        localStorage.setItem('cantor.lang', 'en')
        localStorage.removeItem('choirbird.backupNudge')
      })
      await p7.reload()
      await ready()
      const box = p7.locator('section.nudge')
      await box.waitFor()
      if (!/only in ChoirBird on this device/.test(await box.innerText())) throw new Error('reminder text: ' + (await box.innerText()))
      // Cancelling the save screen keeps the reminder.
      await p7.evaluate(() => (window.__store.cancelSave = true))
      await box.locator('button:has-text("Back up now")').click()
      await p7.waitForTimeout(200)
      if (!(await box.isVisible())) throw new Error('reminder gone after a cancelled save')
      // A saved backup hides it.
      await p7.evaluate(() => (window.__store.cancelSave = false))
      await box.locator('button:has-text("Back up now")').click()
      await box.waitFor({ state: 'detached' })
      if ((await p7.evaluate(() => window.__store.backups)) !== 1) throw new Error('no backup made')
      // Still hidden after a restart.
      await p7.reload()
      await ready()
      await p7.waitForTimeout(300)
      if (await p7.locator('section.nudge').count()) throw new Error('reminder back right after a backup')
      // "Later" hides it for a week.
      await p7.evaluate(() => localStorage.removeItem('choirbird.backupNudge'))
      await p7.reload()
      await ready()
      await p7.waitForSelector('section.nudge')
      await p7.click('section.nudge button:has-text("Later")')
      await p7.waitForSelector('section.nudge', { state: 'detached' })
      const until = await p7.evaluate(() => JSON.parse(localStorage.getItem('choirbird.backupNudge')).snoozed - Date.now())
      if (until < 6.9 * 86400000 || until > 7.1 * 86400000) throw new Error('snoozed for ' + until)
      // About has backup but no folder sync on Android.
      await p7.click('header button:has-text("About")')
      await p7.waitForSelector('.about, [role=dialog]')
      const about = await p7.locator('.about, [role=dialog]').first().innerText()
      if (/Sync between devices/.test(about)) throw new Error('About offers folder sync on Android')
      if (!/Backup/.test(about)) throw new Error('About lost backup')
      // The choir dialog offers no folder way on Android (sets come from the server).
      await p7.reload()
      await ready()
      await p7.click('button.choirpill')
      await p7.waitForSelector('.choir[role=dialog]')
      if (await p7.locator('.choir summary:has-text("Join through a shared folder")').count()) throw new Error('folder join shown on Android')
      // The pure rule: no own scores, no reminder; new scores a month after a backup, reminder.
      const rule = await p7.evaluate(async () => {
        const n = await import('/src/lib/backupNudge.ts')
        const day = 86400000
        return [
          n.shouldNudge({}, 0, 0),
          n.shouldNudge({}, 1, 0),
          n.shouldNudge({ backedUp: 0, scores: 3 }, 3, 40 * day),
          n.shouldNudge({ backedUp: 0, scores: 3 }, 4, 40 * day),
          n.shouldNudge({ backedUp: 0, scores: 3 }, 4, 10 * day),
        ]
      })
      if (JSON.stringify(rule) !== '[false,true,false,true,false]') throw new Error('rule: ' + JSON.stringify(rule))
    } finally {
      await ctx7.close()
    }
  })

  await step('help_02 the introduction runs once on first start in five steps, points at the controls, and starts again from Help', async () => {
    await setEdition('choir')
    await page.evaluate(() => { window.__store.hints = ['reader']; localStorage.setItem('cantor.lang', 'en') })
    await page.reload()
    await page.waitForSelector('.splash', { state: 'detached' })
    if (await page.locator('main.reader').count()) await page.click('.top button[aria-label="Library"]')
    const card = page.locator('.tour [role=dialog]')
    await card.waitFor()
    try {
      const expect = [
        ['Step 1 of 5', '1. Add your music', 'import'],
        ['Step 2 of 5', '2. Open and play', 'scores'],
        ['Step 3 of 5', '3. Setlists', 'setlists'],
        ['Step 4 of 5', '4. Your choir', 'choir'],
        ['Step 5 of 5', '5. All your devices, and help', 'help'],
      ]
      for (const [k, [count, title, target]] of expect.entries()) {
        await page.waitForSelector('.tour .count >> text=' + count)
        if ((await card.locator('h2').innerText()) !== title) throw new Error('title ' + (await card.locator('h2').innerText()))
        // The spotlight sits on the control it is about (once its 0.25 s
        // move has finished).
        const hit = await page.waitForFunction((tg) => {
          const hole = document.querySelector('.tour .hole')
          const el = [...document.querySelectorAll(`[data-tour="${tg}"]`)].find((e) => e.getBoundingClientRect().width > 0)
          if (!hole || !el) return false
          const a = hole.getBoundingClientRect(), b = el.getBoundingClientRect()
          return a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
        }, target, { timeout: 2000 }).then(() => 'ok', () => page.evaluate((tg) => {
          const hole = document.querySelector('.tour .hole')
          const el = [...document.querySelectorAll(`[data-tour="${tg}"]`)].find((e) => e.getBoundingClientRect().width > 0)
          if (!hole || !el) return 'no ' + (hole ? 'target' : 'spotlight')
          return JSON.stringify([hole.getBoundingClientRect(), el.getBoundingClientRect()])
        }, target))
        if (hit !== 'ok') throw new Error(`step ${k + 1} spotlight: ${hit}`)
        // Focus stays in the card; the keyboard drives it.
        if (!(await page.evaluate(() => !!document.activeElement?.closest('.tour')))) throw new Error('focus left the card')
        if (k === 1) {
          await page.keyboard.press('ArrowLeft')
          await page.waitForSelector('.tour .count >> text=Step 1 of 5')
          await page.keyboard.press('ArrowRight')
          await page.waitForSelector('.tour .count >> text=Step 2 of 5')
        }
        if (k < 4) await card.locator('button.primary:has-text("Next")').click()
      }
      await shot('89-tour-last-step')
      await card.locator('button.primary:has-text("Done")').click()
      await card.waitFor({ state: 'detached' })
      if (!(await page.evaluate(() => window.__store.hints)).includes('tour')) throw new Error('not marked as seen')
      // Not again after a reload.
      await page.reload()
      await page.waitForSelector('.splash', { state: 'detached' })
      if (await page.locator('main.reader').count()) await page.click('.top button[aria-label="Library"]')
      await page.waitForTimeout(400)
      if (await page.locator('.tour').count()) throw new Error('shown again after Done')
      // Help > Show the introduction starts it again; Escape ends it.
      await page.click('header button[aria-label="Help"]')
      await page.click('.help nav button:has-text("Show the introduction")')
      await page.waitForSelector('.tour .count >> text=Step 1 of 5')
      if (await page.locator('.help').count()) throw new Error('help still open under the introduction')
      await page.keyboard.press('Escape')
      await page.waitForSelector('.tour', { state: 'detached' })
    } finally {
      await page.evaluate(() => { if (!window.__store.hints.includes('tour')) window.__store.hints.push('tour') })
      if (await page.locator('.tour').count()) await page.keyboard.press('Escape')
    }
  })

  await step('help_02 on an iPhone with many scores the introduction spotlights one score and its card stays readable beside it', async () => {
    const cx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, hasTouch: true })
    const p = await cx.newPage()
    await p.addInitScript(() => Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Harness' }))
    await require('./mock.js').setup(p, DIR)
    try {
      await p.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p.evaluate(() => {
        localStorage.setItem('cantor.lang', 'en')
        for (let i = 0; i < 40; i++) window.__addScore({ file: '1:many' + i, title: 'Score ' + i, playable: false, pdf: true, user: true })
        window.__store.hints = ['reader']
      })
      await p.reload()
      await p.waitForSelector('.splash', { state: 'detached' })
      await p.waitForSelector('.tour .count >> text=Step 1 of 5')
      await p.locator('.tour button.primary:has-text("Next")').click()
      await p.waitForSelector('.tour .count >> text=Step 2 of 5')
      await p.waitForTimeout(400)
      const r = await p.evaluate(() => {
        const hole = document.querySelector('.tour .hole')?.getBoundingClientRect()
        const card = document.querySelector('.tour [role=dialog]').getBoundingClientRect()
        const overlap = hole && !(card.bottom <= hole.top || card.top >= hole.bottom || card.right <= hole.left || card.left >= hole.right)
        const cs = getComputedStyle(document.querySelector('.tour [role=dialog]'))
        const bg = cs.backgroundColor.match(/[\d.]+/g).map(Number)
        const solid = (bg.length < 4 || bg[3] === 1) && (cs.backdropFilter === 'none' || !cs.backdropFilter)
        return { holeH: hole?.height ?? 0, vh: innerHeight, overlap, solid, bg: cs.backgroundColor, inView: card.top >= 0 && card.bottom <= innerHeight }
      })
      await p.screenshot({ path: path.join(out, '89b-tour-iphone-many-scores.png') })
      if (!r.holeH || r.holeH > r.vh / 3) throw new Error('spotlight covers too much: ' + JSON.stringify(r))
      if (r.overlap) throw new Error('card over the spotlight: ' + JSON.stringify(r))
      if (!r.solid) throw new Error('card is see-through: ' + JSON.stringify(r))
      if (!r.inView) throw new Error('card off screen: ' + JSON.stringify(r))
    } finally {
      await cx.close()
    }
  })

  await step('help_01 Help lists the topics for this device and edition, searches, and explains syncing your own library honestly per platform', async () => {
    await setEdition('choir')
    await page.click('header button[aria-label="Help"]')
    const help = page.locator('.help[role=dialog]')
    await help.waitFor()
    try {
      const topics = await help.locator('nav li button').allInnerTexts()
      for (const want of ['Getting started', 'Adding scores', 'Your library on all your devices', 'Backup and a new device', 'Joining your choir', 'When something does not work']) {
        if (!topics.includes(want)) throw new Error('missing topic ' + want + ': ' + topics)
      }
      if (topics.some((x) => /Choirs and members|Correcting notes/.test(x))) throw new Error('conductor topics in ChoirBird')
      // Search narrows the list.
      await help.locator('input[type=search]').fill('dropbox')
      const hits = await help.locator('nav li button').allInnerTexts()
      if (!hits.includes('Your library on all your devices') || hits.length >= topics.length) throw new Error('search: ' + hits)
      await help.locator('input[type=search]').fill('xyzzy')
      await help.locator('nav >> text=Nothing found').waitFor()
      await help.locator('input[type=search]').fill('')
      await help.locator('nav li button:has-text("Your library on all your devices")').click()
      await help.locator('article h3 >> text=Your library on all your devices').waitFor()
      await shot('90-help-sync')
      await page.keyboard.press('Escape')
      await help.waitFor({ state: 'detached' })
      // ConductorBird: its own topics too.
      await setEdition('conductor')
      await page.click('header button[aria-label="Help"]')
      await help.waitFor()
      const ct = await help.locator('nav li button').allInnerTexts()
      for (const want of ['Choirs and members', 'Sending setlists to the choir', 'Correcting notes', 'Folder choirs (without an account)', 'Several computers']) {
        if (!ct.includes(want)) throw new Error('missing conductor topic ' + want)
      }
      await page.keyboard.press('Escape')
    } finally {
      if (await page.locator('.help').count()) await page.keyboard.press('Escape')
      await setEdition('choir')
    }
    // The sync topic on an iPad and on Android, in a fresh context each.
    for (const [ua, touch, want, not] of [
      ['Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) Harness', true, ['iCloud Drive', 'Make available offline', 'Google Drive only fetches files when they are opened'], ['cannot yet sync']],
      ['Mozilla/5.0 (Linux; Android 14; XQ-CT54) Harness', true, ['cannot yet sync with a folder', 'Back up now', 'Restore from file'], ['Make available offline']],
    ]) {
      const cx = await browser.newContext({ viewport: { width: 820, height: 1180 }, deviceScaleFactor: 1, hasTouch: touch })
      const p = await cx.newPage()
      await p.addInitScript((u) => Object.defineProperty(navigator, 'userAgent', { get: () => u }), ua)
      await require('./mock.js').setup(p, DIR)
      try {
        await p.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
        await p.evaluate(() => localStorage.setItem('cantor.lang', 'en'))
        await p.reload()
        await p.waitForSelector('.splash', { state: 'detached' })
        if (await p.locator('main.reader').count()) await p.click('.top button[aria-label="Library"]')
        await p.click('header button[aria-label="Help"]')
        await p.click('.help nav li button:has-text("Your library on all your devices")')
        const body = await p.locator('.help article').innerText()
        for (const w of want) if (!body.includes(w)) throw new Error(`${ua.slice(13, 20)} sync topic lacks "${w}"`)
        for (const w of not) if (body.includes(w)) throw new Error(`${ua.slice(13, 20)} sync topic says "${w}"`)
        // Swedish too.
        await p.evaluate(async () => (await import('/src/lib/i18n.svelte.ts')).setLang('sv'))
        await p.waitForSelector('.help article h3 >> text=Ditt bibliotek på alla dina enheter')
      } finally {
        await cx.close()
      }
    }
  })

  await step('help_03 the Mac Help Book is built from the same help text, in English and Swedish, with a search index', async () => {
    const repo = process.env.CANTOR_REPO || path.join(__dirname, '../..')
    const tmp = fs.mkdtempSync(path.join(require('os').tmpdir(), 'helpbook-'))
    const { build } = await import(require('url').pathToFileURL(path.join(repo, 'tools/helpbook.mjs')).href)
    const book = build(tmp)
    const res = path.join(book, 'Contents/Resources')
    const plist = fs.readFileSync(path.join(book, 'Contents/Info.plist'), 'utf8')
    for (const k of ['HPDBookAccessPath', 'HPDBookIndexPath', 'se.nikielhard.conductorbird.help', 'BNDL']) {
      if (!plist.includes(k)) throw new Error('Info.plist lacks ' + k)
    }
    const { helpTopics } = await import(require('url').pathToFileURL(path.join(repo, 'app/ui/src/lib/helpText.ts')).href)
    for (const [lang, title, topic] of [['en', 'ConductorBird Help', 'Choirs and members'], ['sv', 'Hjälp för ConductorBird', 'Körer och medlemmar']]) {
      const dir = path.join(res, lang + '.lproj')
      const index = fs.readFileSync(path.join(dir, 'index.html'), 'utf8')
      if (!index.includes(`name="AppleTitle" content="${title}"`)) throw new Error(lang + ': no AppleTitle')
      for (const tp of helpTopics(lang, { platform: 'mac', conductor: true })) {
        if (!index.includes(`href="${tp.id}.html"`)) throw new Error(lang + ': index does not link ' + tp.id)
        const html = fs.readFileSync(path.join(dir, tp.id + '.html'), 'utf8')
        if (!html.includes('<h1>' + tp.title.replace(/&/g, '&amp;') + '</h1>')) throw new Error(lang + ': ' + tp.id + ' title')
      }
      if (!index.includes(topic)) throw new Error(lang + ': missing ' + topic)
      if (fs.statSync(path.join(dir, 'ConductorBird.cshelpindex')).size < 100) throw new Error(lang + ': empty search index')
      // The Mac's sync text, not the iPad's or Android's.
      const sync = fs.readFileSync(path.join(dir, 'devices.html'), 'utf8')
      if (lang === 'en' && /cannot yet sync|Make available offline/.test(sync)) throw new Error('mobile sync text in the Mac book')
    }
    fs.rmSync(tmp, { recursive: true })
  })

  await step('and_06 Android insets from the activity reach the page as --sai-* and pad the screens', async () => {
    const ctx7 = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 1, hasTouch: true })
    const p7 = await ctx7.newPage()
    await p7.addInitScript(() => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Linux; Android 12; SM-G973F) Harness' })
      // What MainActivity.kt exposes: status bar 24 dp, gesture bar 48 dp.
      window.ChoirBirdInsets = { get: () => '{"top":24,"right":0,"bottom":48,"left":0}' }
    })
    await require('./mock.js').setup(p7, DIR)
    try {
      await p7.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p7.waitForSelector('.splash', { state: 'detached' })
      const read = () =>
        p7.evaluate(() => {
          const cs = getComputedStyle(document.documentElement)
          const lib = document.querySelector('.library')
          return {
            top: cs.getPropertyValue('--sai-top').trim(),
            bottom: cs.getPropertyValue('--sai-bottom').trim(),
            pad: lib ? getComputedStyle(lib).paddingTop : null,
            padB: lib ? getComputedStyle(lib).paddingBottom : null,
          }
        })
      let r = await read()
      if (r.top !== '24px' || r.bottom !== '48px') throw new Error('initial insets: ' + JSON.stringify(r))
      // .library: inset + 16px on a phone.
      if (r.pad !== '40px' || r.padB !== '72px') throw new Error('library padding: ' + JSON.stringify(r))
      // Rotation / cutout change pushed by the activity.
      await p7.evaluate(() => window.__choirbirdSetInsets({ top: 0, right: 30, bottom: 20, left: 0 }))
      r = await read()
      if (r.top !== '0px' || r.bottom !== '20px' || r.pad !== '16px') throw new Error('pushed insets: ' + JSON.stringify(r))
      // Garbage is ignored, not applied.
      await p7.evaluate(() => window.__choirbirdSetInsets({ top: -5, bottom: 'x' }))
      r = await read()
      if (r.top !== '0px' || r.bottom !== '20px') throw new Error('bad insets applied: ' + JSON.stringify(r))
      // Without the bridge (iOS, main page) the variables fall back to env().
      const ios = await page.evaluate(() => document.documentElement.style.getPropertyValue('--sai-top'))
      if (ios) throw new Error('iOS got inline insets: ' + ios)
    } finally {
      await ctx7.close()
    }
  })

  await step('and_02 the PDF opens on an older Android WebView (no Uint8Array.toHex/fromBase64)', async () => {
    // Android WebView 133 (the Android 16 emulator, many phones) lacks the
    // new Uint8Array hex/base64 helpers that the modern pdf.js build calls.
    const ctx4 = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, hasTouch: true })
    const p4 = await ctx4.newPage()
    await require('./mock.js').setup(p4, DIR)
    // The pdf.js worker has its own globals: strip the helpers there too.
    const strip = "for (const k of ['toHex','toBase64','setFromHex','setFromBase64']) delete Uint8Array.prototype[k]; for (const k of ['fromHex','fromBase64']) delete Uint8Array[k];\n"
    let workerSeen = 0
    await p4.route(/pdf\.worker.*\.mjs/, async (route) => {
      const r = await route.fetch()
      workerSeen++
      await route.fulfill({ response: r, body: strip + (await r.text()) })
    })
    await p4.addInitScript(() => {
      for (const k of ['toHex', 'toBase64', 'setFromHex', 'setFromBase64']) delete Uint8Array.prototype[k]
      for (const k of ['fromHex', 'fromBase64']) delete Uint8Array[k]
      window.__store.hints = ['reader', 'intro', 'start', 'tour']
    })
    const errs = []
    p4.on('pageerror', (e) => errs.push(e.message))
    await p4.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
    await p4.waitForSelector('ul.scores > li')
    await p4.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    try {
      await p4.waitForSelector('.pdfhost canvas', { timeout: 15000 })
    } catch {
      const msg = await p4.locator('.pdfhost .error').innerText().catch(() => '')
      throw new Error('PDF did not open: ' + (msg || errs.join('; ')))
    }
    if (!workerSeen) throw new Error('the pdf.js worker was not loaded through the test route')
    await ctx4.close()
  })

  await step('view_07 landscape: the PDF page fills the width, the system is whole', async () => {
    await page.setViewportSize({ width: 1133, height: 744 })
    await page.evaluate(() => localStorage.setItem('cantor.lang', 'en'))
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    const h = page.locator('.readerhint button.primary')
    if (await h.count()) await h.click()
    await page.waitForTimeout(800)
    const r = await page.evaluate(() => {
      const host = document.querySelector('.pdfhost').getBoundingClientRect()
      const c = document.querySelector('.pdfhost canvas').getBoundingClientRect()
      return { host: host.width, canvas: c.width, ch: c.height, hh: host.height }
    })
    if (r.canvas < r.host - 40) throw new Error(`page ${Math.round(r.canvas)} px in a ${Math.round(r.host)} px pane`)
    if (r.ch <= r.hh) throw new Error('page not taller than the pane: not zoomed to width')
    // Bar 1's system is fully visible when the score opens.
    const sys = await page.evaluate(() => {
      const b = window.__boxes[0]
      const host = document.querySelector('.pdfhost').getBoundingClientRect()
      const c = document.querySelector('.pdfhost canvas').getBoundingClientRect()
      return { top: c.top + b.y * c.height, bottom: c.top + (b.y + b.h) * c.height, vt: host.top, vb: host.bottom }
    })
    if (sys.top < sys.vt - 1 || sys.bottom > sys.vb + 1) throw new Error('system cut: ' + JSON.stringify(sys))
    await shot('50-landscape-width')
    // Following a bar lower on the page scrolls it into view.
    const last = await page.evaluate(() => window.__boxes.reduce((m, b, i) => (b.page === 1 ? i : m), 0))
    await page.evaluate((m) => window.__seekBar?.(m), last)
    await page.waitForTimeout(900)
    const seen = await page.evaluate((m) => {
      const b = window.__boxes[m]
      const host = document.querySelector('.pdfhost').getBoundingClientRect()
      const c = document.querySelector('.pdfhost canvas').getBoundingClientRect()
      const top = c.top + b.y * c.height, bottom = c.top + (b.y + b.h) * c.height
      return top >= host.top - 1 && bottom <= host.bottom + 1
    }, last)
    if (!seen) throw new Error('playing system scrolled out of view')
  })

  // VIEW-09: the checks, for one computer (`mod` is its command key).
  const zoomChecks = async (page, mod, name) => {
    const shot = async (n) => page.screenshot({ path: path.join(out, `${n}-${name}.png`) })
    const bar = page.locator('.zoombar')
    await bar.waitFor()
    const pct = () => bar.locator('.pct').innerText()
    const cw = () => page.evaluate(() => document.querySelector('.pdfhost canvas').getBoundingClientRect().width)
    const settle = async (was, grow) => {
      for (let i = 0; i < 40; i++) {
        await page.waitForTimeout(100)
        const w = await cw()
        if (grow ? w > was * 1.1 : w < was / 1.1) return w
      }
      throw new Error(`page did not ${grow ? 'grow' : 'shrink'} from ${Math.round(was)} px`)
    }
    if ((await pct()) !== '100%') throw new Error('starts at ' + (await pct()))
    const w0 = await cw()
    // The button.
    await bar.locator('button[aria-label="Zoom in"]').click()
    const w1 = await settle(w0, true)
    if ((await pct()) !== '125%') throw new Error('after one step ' + (await pct()))
    if (Math.abs(w1 / w0 - 1.25) > 0.03) throw new Error(`page ${w1 / w0} times as wide, not 1.25`)
    // A zoomed page scrolls sideways too, and nothing is cut off on the left.
    const sc = await page.evaluate(() => {
      const h = document.querySelector('.pdfhost')
      h.scrollLeft = 0
      const c = h.querySelector('canvas').getBoundingClientRect()
      return { sw: h.scrollWidth, cw: h.clientWidth, left: c.left - h.getBoundingClientRect().left }
    })
    if (sc.sw <= sc.cw) throw new Error('zoomed page does not scroll sideways')
    if (sc.left < -1) throw new Error('left edge of the zoomed page cannot be reached')
    await shot('50b-zoomed')
    // Space with a mouse drag moves the zoomed page, and plays nothing.
    const playing = () => page.evaluate(() => window.__store.playing === true || !!document.querySelector('footer button.play[aria-label="Pause"], .transport button[aria-label="Pause"]'))
    const at = () => page.evaluate(() => {
      const h = document.querySelector('.pdfhost')
      return { x: h.scrollLeft, y: h.scrollTop }
    })
    const pb = await page.locator('.pdfhost').boundingBox()
    const mx = pb.x + pb.width / 2
    const my = pb.y + pb.height / 2
    await page.evaluate(() => document.querySelector('.pdfhost').scrollTo(0, 0))
    const bar0 = await page.evaluate(() => window.__playingBar?.() ?? -1)
    await page.keyboard.down('Space')
    await page.mouse.move(mx, my)
    await page.mouse.down()
    await page.mouse.move(mx - 60, my - 80, { steps: 4 })
    await page.mouse.up()
    await page.keyboard.up('Space')
    await page.waitForTimeout(150)
    const moved = await at()
    if (Math.abs(moved.x - 60) > 3 || Math.abs(moved.y - 80) > 3) throw new Error('space drag moved the page to ' + JSON.stringify(moved))
    if (await playing()) throw new Error('a space drag started playback')
    if ((await page.evaluate(() => window.__playingBar?.() ?? -1)) !== bar0) throw new Error('a space drag moved the play position')
    // A plain Space still plays and pauses.
    await page.keyboard.press('Space')
    await page.waitForTimeout(200)
    if (!(await playing())) throw new Error('Space alone did not play')
    await page.keyboard.press('Space')
    await page.waitForTimeout(200)
    if (await playing()) throw new Error('Space alone did not pause')
    await page.evaluate(() => document.querySelector('.pdfhost').scrollTo(0, 0))
    // The keys.
    await page.keyboard.press(`${mod}+Equal`)
    const w2 = await settle(w1, true)
    await page.keyboard.press(`${mod}+Minus`)
    const w2b = await settle(w2, false)
    // The Mac's Cmd key does the same.
    await page.keyboard.press('Meta+Equal')
    await settle(w2b, true)
    await page.keyboard.press('Meta+Minus')
    await settle(w2, false)
    // Ctrl + wheel: what a trackpad pinch sends on Windows.
    const hb = await page.locator('.pdfhost').boundingBox()
    await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2)
    const w3 = await cw()
    await page.keyboard.down('Control')
    await page.mouse.wheel(0, -60)
    await page.keyboard.up('Control')
    await settle(w3, true)
    // Back to the fitted page.
    await page.keyboard.press(`${mod}+Digit0`)
    for (let i = 0; i < 40 && Math.abs((await cw()) - w0) > 2; i++) await page.waitForTimeout(100)
    if (Math.abs((await cw()) - w0) > 2) throw new Error(`reset gives ${await cw()} px, was ${w0}`)
    if ((await pct()) !== '100%') throw new Error('after reset ' + (await pct()))
    // The notation has its own zoom: bigger notes, laid out again.
    await page.locator('.top button[aria-pressed]', { hasText: 'Notation' }).first().click()
    await page.waitForSelector('.score svg g.note')
    // The pane settles (the first layout is redone once it has its size).
    await page.waitForTimeout(800)
    const nh = () => page.evaluate(() => document.querySelector('.score svg g.staff').getBoundingClientRect().height)
    const n0 = await nh()
    await bar.locator('button[aria-label="Zoom in"]').click()
    let n1 = n0
    for (let i = 0; i < 50 && n1 < n0 * 1.1; i++) {
      await page.waitForTimeout(100)
      n1 = await nh()
    }
    if (n1 < n0 * 1.1) throw new Error(`staff ${n1} px after zoom, was ${n0}`)
    // Still one whole page in the pane: no sideways overflow.
    const fits = await page.evaluate(() => {
      const s = document.querySelector('.score:not(.pdf)')
      return s.querySelector('svg').getBoundingClientRect().width <= s.getBoundingClientRect().width + 1
    })
    if (!fits) throw new Error('zoomed notation is wider than its pane')
    await shot('50c-zoomed-notation')
    await bar.locator('button.pct').click()
    for (let i = 0; i < 50 && Math.abs((await nh()) - n0) > 1; i++) await page.waitForTimeout(100)
    if (Math.abs((await nh()) - n0) > 1) throw new Error(`notation zoom did not reset: staff ${await nh()} px, was ${n0}, zoomed ${n1}`)
    await page.locator('.top button[aria-pressed]', { hasText: 'Original' }).first().click()
    await page.waitForSelector('.pdfhost canvas')
  }

  await step('view_09 on a computer the page zooms: buttons, Ctrl/Cmd with + - 0, Ctrl with the wheel (pinch); the notation too; not on an iPad', async () => {
    // An iPad pinches the page itself: no zoom buttons there.
    if (await page.locator('.zoombar').count()) throw new Error('zoom buttons on an iPad')
    // ConductorBird on Windows. (With a Mac's user agent the app asks for
    // the PDF over cantor://, which the harness cannot serve; the Mac's
    // Cmd key takes the same path as Ctrl and is tried here too.)
    const computers = [
      ['windows', 'Control', 'conductor', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0 Harness'],
    ]
    for (const [name, mod, edition, ua] of computers) {
      const cx = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, hasTouch: false })
      const p = await cx.newPage()
      await p.addInitScript(([u, e]) => {
        Object.defineProperty(navigator, 'userAgent', { get: () => u })
        sessionStorage.setItem('__edition', e)
      }, [ua, edition])
      await require('./mock.js').setup(p, DIR)
      try {
        await p.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
        await p.evaluate(() => {
          localStorage.setItem('cantor.lang', 'en')
          window.__store.hints = ['tour']
        })
        await p.reload()
        await p.waitForSelector('ul.scores > li')
        await p.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
        await p.waitForSelector('.pdfhost canvas')
        const h = p.locator('.readerhint button.primary')
        if (await h.count()) await h.click()
        await p.waitForTimeout(800)
        await zoomChecks(p, mod, name)
      } catch (e) {
        await p.screenshot({ path: path.join(out, `fail-view_09-${name}.png`) }).catch(() => {})
        throw new Error(`${name}: ${e.message}`)
      } finally {
        await cx.close()
      }
    }
  })

  await step('view_10 a page zooms to show 1, 2 or 3 systems; turning moves group by group; each page keeps its own choice for the score on this device', async () => {
    const cx = await browser.newContext({ viewport: { width: 1024, height: 1366 }, deviceScaleFactor: 1, hasTouch: true })
    const p = await cx.newPage()
    await require('./mock.js').setup(p, DIR)
    const open = async () => {
      await p.waitForSelector('ul.scores > li')
      await p.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
      await p.waitForSelector('.pdfhost canvas')
      const h = p.locator('.readerhint button.primary')
      if (await h.count()) await h.click()
      await p.waitForTimeout(600)
    }
    const more = async (fn) => {
      if (!(await p.locator('.popover.more').count())) await p.click('.top button:has-text("•••")')
      const r = await fn(p.locator('.popover.more select.focussel'))
      if (await p.locator('.popover.more').count()) await p.click('.top button:has-text("•••")')
      return r
    }
    const choose = (v) => more((s) => s.selectOption(v))
    const chosen = () => more((s) => s.inputValue())
    const focus = () => p.evaluate(() => document.querySelector('.pdfhost').dataset.focus ?? '')
    const pageNo = async () => (await p.locator('.pageno').innerText()).split('/')[0]
    /** Where group `g` of `n` systems sits in the pane, and the page's size. */
    const seen = (n, g, pg) => p.evaluate(async ([n, g, pg]) => {
      const f = await import('/src/lib/focus.ts')
      const r = f.groupRect(f.systemsOnPage(window.__boxes, pg), n, g)
      const host = document.querySelector('.pdfhost').getBoundingClientRect()
      const c = document.querySelector('.pdfhost canvas').getBoundingClientRect()
      const top = c.top + r.y * c.height, bottom = c.top + (r.y + r.h) * c.height
      const left = c.left + r.x * c.width, right = c.left + (r.x + r.w) * c.width
      return { inside: top >= host.top - 2 && bottom <= host.bottom + 2 && left >= host.left - 2 && right <= host.right + 2, fill: Math.max((bottom - top) / host.height, (right - left) / host.width), cw: c.width }
    }, [n, g, pg])
    const until = async (what, fn) => {
      for (let i = 0; i < 50; i++) {
        if (await fn()) return
        await p.waitForTimeout(100)
      }
      throw new Error(what)
    }
    try {
      await p.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
      await p.evaluate(() => {
        localStorage.setItem('cantor.lang', 'en')
        localStorage.removeItem('choirbird.pageZoom.1:Lacrymosa')
        window.__store.hints = ['tour']
      })
      await p.reload()
      // The rules, without the screen.
      const rules = await p.evaluate(async () => {
        const f = await import('/src/lib/focus.ts')
        const bx = [
          { page: 1, x: 0.1, y: 0.1, w: 0.4, h: 0.1 }, { page: 1, x: 0.5, y: 0.11, w: 0.4, h: 0.1 },
          { page: 1, x: 0.1, y: 0.3, w: 0.8, h: 0.1 }, { page: 1, x: 0.1, y: 0.5, w: 0.8, h: 0.1 },
          { page: 2, x: 0.1, y: 0.2, w: 0.8, h: 0.2 },
        ]
        const s = f.systemsOnPage(bx, 1)
        const bad = []
        if (s.length !== 3) bad.push('three systems on the page, found ' + s.length)
        if (Math.abs(s[0].w - 0.8) > 1e-9) bad.push('a system is as wide as its bars together')
        if (f.groupCount(s, 2) !== 2 || f.groupOf(2, 2) !== 1) bad.push('3 systems by 2 are 2 groups')
        if (f.systemOf(s, bx[3]) !== 2) bad.push('the bar at y 0.5 is in the third system')
        // One system 0.1 high on a 1000 px page in an 800 x 600 pane: the
        // width decides (0.8 * 1000 wide into 800 less air).
        const z1 = f.focusZoom(s, 1, 1000, 1400, 800, 600)
        if (Math.abs(z1 - 0.92) > 0.011) bad.push('zoom for one system ' + z1)
        if (!(f.focusZoom(s, 3, 1000, 1400, 800, 600) < z1)) bad.push('three systems need a smaller zoom than one')
        if (f.focusZoom([], 1, 1000, 1400, 800, 600) !== null) bad.push('no systems, no zoom')
        const z = { 1: { systems: 2 }, 3: { zoom: 1.5 } }
        if (f.zoomFor(z, 2)?.systems !== 2 || f.zoomFor(z, 4)?.zoom !== 1.5 || f.zoomFor({ 2: { systems: 1 } }, 1) !== null) bad.push('a choice holds from its page on')
        const back = f.parseZooms('{"1":{"systems":2},"2":{"systems":9},"x":{"zoom":2},"3":{"zoom":99},"4":7}')
        if (JSON.stringify(back) !== '{"1":{"systems":2},"3":{"zoom":4}}') bad.push('stored text read as ' + JSON.stringify(back))
        if (Object.keys(f.parseZooms('not json')).length) bad.push('broken text is not empty')
        return bad
      })
      if (rules.length) throw new Error(rules.join('; '))

      await open()
      const sysN = await p.evaluate(async () => (await import('/src/lib/focus.ts')).systemsOnPage(window.__boxes, 1).length)
      if (sysN < 2) throw new Error('the test score has only ' + sysN + ' systems on page 1')
      if ((await chosen()) !== '0' || (await focus())) throw new Error('a new score does not start with the whole page')
      const w0 = (await seen(1, 0, 1)).cw

      // One system: bigger, the first system whole and filling the pane.
      await choose('1')
      await until('no zoom to one system', async () => (await focus()) === `1/${sysN}`)
      await until('one system does not fill the pane', async () => {
        const s = await seen(1, 0, 1)
        // The page's widest system decides the zoom (here the second), so
        // the first fills a little less. In an upright pane a system is
        // nearly as wide as the page: the margins are what there is to win.
        return s.inside && s.fill > 0.8 && s.cw > w0 * 1.02
      })
      const w1 = (await seen(1, 0, 1)).cw
      await p.screenshot({ path: path.join(out, '50d-one-system.png') })
      // Turning shows the next system, on the same page.
      const b = await p.locator('.pdfhost').boundingBox()
      await p.mouse.click(b.x + b.width - 20, b.y + b.height / 2)
      await until('a turn did not move to the second system', async () => (await focus()) === `2/${sysN}` && (await seen(1, 1, 1)).inside)
      if ((await pageNo()) !== '1') throw new Error('a turn inside the page left the page')
      await p.mouse.click(b.x + 20, b.y + b.height / 2)
      await until('a turn back did not return to the first system', async () => (await focus()) === `1/${sysN}` && (await seen(1, 0, 1)).inside)

      // Two systems: never bigger than one, both whole.
      await choose('2')
      await until('no zoom to two systems', async () => (await focus()) === `1/${Math.ceil(sysN / 2)}`)
      await until('two systems are not both in view', async () => {
        const s = await seen(2, 0, 1)
        return s.inside && s.cw <= w1 + 1
      })
      await p.screenshot({ path: path.join(out, '50e-two-systems.png') })
      // Past the page's last group the next page comes, at its first group,
      // with the same choice.
      for (let i = 0; i < Math.ceil(sysN / 2); i++) {
        await p.mouse.click(b.x + b.width - 20, b.y + b.height / 2)
        await p.waitForTimeout(350)
      }
      await until('the last group did not lead to page 2', async () => (await pageNo()) === '2')
      await until('page 2 does not start at its first group', async () => (await focus()).startsWith('1/'))
      if ((await chosen()) !== '2') throw new Error('page 2 did not take over the choice of page 1: ' + (await chosen()))
      // Page 2 gets its own choice; page 1 keeps its own.
      await choose('3')
      await until('page 2 did not change to three systems', async () => (await chosen()) === '3' && (await seen(3, 0, 2)).inside)
      await p.mouse.click(b.x + 20, b.y + b.height / 2)
      await until('a turn back did not reach page 1', async () => (await pageNo()) === '1')
      await until('going back does not land on the last group of page 1', async () => (await focus()) === `${Math.ceil(sysN / 2)}/${Math.ceil(sysN / 2)}`)
      if ((await chosen()) !== '2') throw new Error('page 1 lost its choice: ' + (await chosen()))
      const stored = await p.evaluate(() => localStorage.getItem('choirbird.pageZoom.1:Lacrymosa'))
      if (stored !== '{"1":{"systems":2},"2":{"systems":3}}') throw new Error('stored ' + stored)

      // Closed and opened again: both pages as they were left.
      await p.reload()
      await open()
      await until('the choice of page 1 was not remembered', async () => (await focus()) === `1/${Math.ceil(sysN / 2)}` && (await seen(2, 0, 1)).inside)
      for (let i = 0; i < Math.ceil(sysN / 2); i++) {
        await p.mouse.click(b.x + b.width - 20, b.y + b.height / 2)
        await p.waitForTimeout(350)
      }
      await until('page 2 not reached after reopening', async () => (await pageNo()) === '2')
      if ((await chosen()) !== '3') throw new Error('the choice of page 2 was not remembered: ' + (await chosen()))

      // Landscape (the page fitted to the width): still whole systems.
      await p.setViewportSize({ width: 1366, height: 1024 })
      await until('three systems not whole in landscape', async () => (await focus()).startsWith('1/') && (await seen(3, 0, 2)).inside)

      // Following the music shows the group of the playing bar.
      const bar = await p.evaluate(async () => {
        const f = await import('/src/lib/focus.ts')
        const s = f.systemsOnPage(window.__boxes, 2)
        const i = window.__boxes.findIndex((b) => b.page === 2 && f.systemOf(s, b) === Math.min(3, s.length - 1))
        return { i, g: f.groupOf(Math.min(3, s.length - 1), 3) }
      })
      await p.evaluate((m) => window.__seekBar?.(m), bar.i)
      await until('the playing bar is not in view', async () => (await focus()).startsWith(`${bar.g + 1}/`) && (await seen(3, bar.g, 2)).inside)

      // Back to the whole page.
      await choose('0')
      await until('the whole page did not come back', async () => !(await focus()))
    } catch (e) {
      await p.screenshot({ path: path.join(out, 'fail-view_10.png') }).catch(() => {})
      throw e
    } finally {
      await cx.close()
    }
  })

  await step('perf_06 bar by bar: tapping right and left moves one bar', async () => {
    await page.click('.top button[aria-label="More"]')
    await page.check('label:has-text("Tap moves one bar") input')
    await page.click('.top button:has-text("•••")')
    // Nothing over the page: close the instructions panel and the mixer.
    const ins = page.locator('.top button[aria-label="Instructions"][aria-pressed="true"]')
    if (await ins.count()) await ins.click()
    const mix = page.locator('.top button[aria-label="Hide mixer"]')
    if (await mix.count()) await mix.click()
    await page.waitForTimeout(300)
    const pane = page.locator('.pdfhost')
    const b = await pane.boundingBox()
    const bar = () => page.evaluate(() => window.__playingBar?.() ?? -1)
    await page.evaluate(() => window.__seekBar?.(0))
    await page.waitForTimeout(300)
    for (let i = 0; i < 3; i++) {
      await page.mouse.click(b.x + b.width - 20, b.y + b.height / 2)
      await page.waitForTimeout(250)
    }
    if ((await bar()) !== 3) throw new Error('after 3 right taps bar ' + (await bar()))
    await page.mouse.click(b.x + 20, b.y + b.height / 2)
    await page.waitForTimeout(250)
    if ((await bar()) !== 2) throw new Error('after a left tap bar ' + (await bar()))
    await shot('51-bar-by-bar')
    await page.click('.top button:has-text("•••")')
    await page.uncheck('label:has-text("Tap moves one bar") input')
    await page.click('.top button:has-text("•••")')
  })

  await step('perf_05 drag turns a page like a book: the leading edge folds under the finger', async () => {
    await page.setViewportSize({ width: W, height: H })
    await page.waitForTimeout(600)
    const pane = page.locator('.pdfhost')
    const b = await pane.boundingBox()
    const pg = () => page.locator('.pageno').innerText()
    const before = await pg()
    const cy = b.y + b.height / 2
    // Halfway through a drag the page edge is folded back: the flap spans
    // from the finger to the fold, the lifted part is covered.
    await page.mouse.move(b.x + b.width * 0.9, cy)
    await page.mouse.down()
    for (let i = 1; i <= 8; i++) await page.mouse.move(b.x + b.width * (0.9 - 0.05 * i), cy)
    const mid = await page.evaluate(() => {
      const flap = document.querySelector('.pagefold .pf-flap')?.getBoundingClientRect()
      const cover = document.querySelector('.pagefold .pf-cover')?.getBoundingClientRect()
      const pane = document.querySelector('.pagefold').getBoundingClientRect()
      return flap && cover ? { fl: flap.left, fr: flap.right, cl: cover.left, cr: cover.right, pl: pane.left, pw: pane.width } : null
    })
    if (!mid) throw new Error('no fold while dragging')
    // The page edge started at the pane's right edge and moved with the
    // finger: 0.4 of the pdf pane's width to the left.
    const finger = mid.pl + mid.pw - b.width * 0.4
    // The cover is clipped by the fold layer: its visible right edge is the pane's.
    if (Math.abs(Math.min(mid.cr, mid.pl + mid.pw) - (mid.pl + mid.pw)) > 2) throw new Error('cover not anchored at the page edge')
    // As in a book, the lifted part shows the next page (not blank paper),
    // in the place it will have once turned.
    const under = await page.evaluate((want) => {
      const c = document.querySelector('.pagefold .pf-cover .pf-peek canvas')
      if (!c) return 'no page under the lifted part'
      const peek = c.closest('.pf-peek')
      if (peek.dataset.page !== String(want)) return 'under the fold is page ' + peek.dataset.page
      const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data
      let ink = 0
      for (let i = 0; i < d.length; i += 400) if (d[i] < 128) ink++
      if (ink < 20) return 'the page under the fold is blank'
      const real = document.querySelector('.sheet canvas').getBoundingClientRect()
      const r = c.getBoundingClientRect()
      const pane = document.querySelector('.pagefold').getBoundingClientRect()
      // Cover inner layer is translated back: the page sits where the real one is.
      if (Math.abs(r.width - real.width) > 2 || Math.abs(r.top - real.top) > 2) return `peek at ${JSON.stringify(r)}, page at ${JSON.stringify(real)}`
      void pane
      return ''
    }, Number(before.split('/')[0]) + 1)
    if (under) throw new Error(under)
    // Watch every frame of the finishing turn: the pane is never blank
    // (the full cover always carries the next page until the real one shows).
    await page.evaluate(() => {
      window.__blank = 0
      const watch = () => {
        const f = document.querySelector('.pagefold')
        if (f && !f.querySelector('.pf-peek canvas')) window.__blank++
        if (f || window.__blankWatch++ < 5) requestAnimationFrame(watch)
      }
      window.__blankWatch = 0
      requestAnimationFrame(watch)
    })
    if (Math.abs(mid.fl - finger) > 12) throw new Error(`flap does not start at the finger: ${JSON.stringify(mid)}`)
    if (Math.abs(mid.fr - mid.cl) > 2) throw new Error('flap and cover do not meet at the fold')
    await shot('52-page-fold')
    await page.mouse.up()
    await page.waitForTimeout(600)
    if ((await pg()) === before) throw new Error(`drag past a quarter did not turn (${before})`)
    if (await page.evaluate(() => window.__blank)) throw new Error('blank page frames during the turn: ' + (await page.evaluate(() => window.__blank)))
    if (await page.locator('.pagefold').count()) throw new Error('fold left behind')
    // Back: drag to the right.
    await page.mouse.move(b.x + b.width * 0.1, cy)
    await page.mouse.down()
    for (let i = 1; i <= 8; i++) await page.mouse.move(b.x + b.width * (0.1 + 0.07 * i), cy)
    await page.mouse.up()
    await page.waitForTimeout(600)
    if ((await pg()) !== before) throw new Error('drag right did not go back')
    // A short drag falls back without turning.
    await page.mouse.move(b.x + b.width * 0.8, cy)
    await page.mouse.down()
    for (let i = 1; i <= 4; i++) await page.mouse.move(b.x + b.width * (0.8 - 0.02 * i), cy)
    await page.waitForTimeout(200)
    await page.mouse.up()
    await page.waitForTimeout(600)
    if ((await pg()) !== before) throw new Error('a short drag turned the page')
    // No page before the first: a drag right on page 1 shows no fold and
    // nothing turns (and the same at the end).
    const dragFold = async (from, to) => {
      await page.mouse.move(b.x + b.width * from, cy)
      await page.mouse.down()
      for (let i = 1; i <= 8; i++) await page.mouse.move(b.x + b.width * (from + ((to - from) * i) / 8), cy)
      const fold = await page.locator('.pagefold .pf-flap').count()
      await page.mouse.up()
      await page.waitForTimeout(600)
      return fold
    }
    if (!/^1\//.test(await pg())) throw new Error('expected page 1, got ' + (await pg()))
    if (await dragFold(0.1, 0.7)) throw new Error('fold shown before the first page')
    if (!/^1\//.test(await pg())) throw new Error('turned before the first page: ' + (await pg()))
    // Go to the last page, then drag left: nothing to turn to.
    const n = Number((await pg()).split('/')[1])
    await page.evaluate((n) => window.__gotoPage?.(n), n)
    await page.waitForTimeout(500)
    if ((await pg()) !== `${n}/${n}`) throw new Error('not on the last page: ' + (await pg()))
    if (await dragFold(0.9, 0.3)) throw new Error('fold shown after the last page')
    if ((await pg()) !== `${n}/${n}`) throw new Error('moved past the last page: ' + (await pg()))
    await page.evaluate(() => window.__gotoPage?.(1))
    await page.waitForTimeout(500)
    // A vertical drag does nothing.
    await page.mouse.move(b.x + b.width / 2, b.y + 100)
    await page.mouse.down()
    for (let i = 1; i <= 6; i++) await page.mouse.move(b.x + b.width / 2 + 3 * i, b.y + 100 + 50 * i)
    await page.mouse.up()
    await page.waitForTimeout(400)
    if ((await pg()) !== before) throw new Error('vertical drag turned the page')
  })

  await step('view_08 iPhone library scrolls only vertically (no sideways wobble)', async () => {
    await page.setViewportSize({ width: 393, height: 852 })
    await page.waitForTimeout(400)
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.waitForSelector('ul.scores > li')
    const r = await page.evaluate(() => {
      const l = document.querySelector('.library')
      const cs = getComputedStyle(l)
      l.scrollLeft = 40
      return { ox: cs.overflowX, ta: cs.touchAction, left: l.scrollLeft, sw: l.scrollWidth, cw: l.clientWidth }
    })
    if (r.ox !== 'hidden' || !/pan-y/.test(r.ta) || r.left !== 0) throw new Error('library can move sideways: ' + JSON.stringify(r))
    await page.setViewportSize({ width: W, height: H })
  })

  await step('view_08 iPhone: no control covers the music; practice sheet; header hides while playing; landscape row and auto-hide setting', async () => {
    const overlap = () => page.evaluate(() => {
      // Every visible control vs. the music area (PDF host or notation).
      const m = (document.querySelector('.pdfhost') || document.querySelector('.score'))?.getBoundingClientRect()
      if (!m) return ['no music area']
      const hits = []
      for (const el of document.querySelectorAll('.top, .transport, .minibar, .mixer, .perfbar')) {
        const r = el.getBoundingClientRect()
        const vis = getComputedStyle(el).visibility !== 'hidden' && getComputedStyle(el).display !== 'none' && r.width > 0 && r.height > 0
        if (!vis) continue
        const ix = Math.min(r.right, m.right) - Math.max(r.left, m.left)
        const iy = Math.min(r.bottom, m.bottom) - Math.max(r.top, m.top)
        if (ix > 1 && iy > 1) hits.push(el.className.split(' ')[0] + ' ' + Math.round(iy) + 'px')
      }
      return hits
    })
    // Portrait iPhone 16.
    await page.setViewportSize({ width: 393, height: 852 })
    await page.evaluate(() => localStorage.setItem('cantor.lang', 'en'))
    await page.reload()
    await page.waitForSelector('ul.scores > li')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.waitForTimeout(800)
    const hint = page.locator('.readerhint button.primary')
    if (await hint.count()) await hint.click()
    if (await page.locator('.inspanel').count()) throw new Error('instructions opened over the music on a phone')
    let o = await overlap()
    if (o.length) throw new Error('portrait: controls over the music: ' + o.join(', '))
    const music = await page.locator('.pdfhost').boundingBox()
    if (music.height < 852 * 0.7) throw new Error('portrait: music only ' + Math.round(music.height) + ' px high')
    const canvas = await page.locator('.pdfhost canvas').boundingBox()
    if (canvas.width < music.width - 12) throw new Error('portrait: page not full width')
    if (!(await page.locator('.minibar').isVisible())) throw new Error('no mini player')
    // The header fits the phone: nothing cut off or scrolled sideways.
    const hdr = await page.evaluate(() => { const t = document.querySelector('.top'); return { sw: t.scrollWidth, cw: t.clientWidth } })
    if (hdr.sw > hdr.cw + 1) throw new Error('header overflows: ' + JSON.stringify(hdr))
    // ••• opens a panel that is on top and fully on screen.
    await page.click('.top button[aria-label="More"]')
    const more = await page.evaluate(() => {
      const p = document.querySelector('.popover.more')
      if (!p) return 'missing'
      const r = p.getBoundingClientRect()
      const hit = document.elementFromPoint(r.x + r.width / 2, r.y + Math.min(30, r.height / 2))
      return r.left >= 0 && r.right <= innerWidth && r.height > 100 && hit?.closest('.popover.more') ? 'ok' : JSON.stringify([r.x, r.y, r.width, r.height])
    })
    if (more !== 'ok') throw new Error('••• panel not usable: ' + more)
    // The page view switch is in ••• on a phone.
    await page.click('.popover.more .seg button:has-text("Notation")')
    await page.waitForSelector('.score svg g.measure', { timeout: 20000 })
    await page.click('.popover.more .seg button:has-text("Original")').catch(async () => {
      await page.click('.top button[aria-label="More"]')
      await page.click('.popover.more .seg button:has-text("Original")')
    })
    await page.waitForSelector('.pdfhost canvas')
    if (await page.locator('.popover.more').count()) await page.click('.top button[aria-label="More"]')
    await page.waitForTimeout(600)
    await shot('60-iphone-portrait')
    // The practice sheet has the rehearsal controls and the mixer.
    await page.click('.minibar button[aria-label="Practice controls"]')
    await page.waitForSelector('.practicesheet')
    await page.waitForTimeout(400)
    for (const w of ['Tempo', 'Loop', 'Click', 'Tenor 1', 'Practice', 'Performance'])
      if (!(await page.locator('.practicesheet').innerText()).includes(w)) throw new Error('sheet lacks ' + w)
    await shot('61-iphone-sheet')
    await page.click('.practicesheet button[aria-label="Close"]')
    await page.waitForSelector('.practicesheet', { state: 'detached' })
    // Playing hides the header; pausing shows it again.
    await page.click('.minibar button[aria-label="Play"]')
    await page.waitForTimeout(500)
    if (await page.locator('.top').isVisible()) throw new Error('header visible while playing')
    o = await overlap()
    if (o.length) throw new Error('playing: ' + o.join(', '))
    await page.click('.minibar button[aria-label="Pause"]')
    await page.waitForTimeout(300)
    if (!(await page.locator('.top').isVisible())) throw new Error('header not back after pause')
    // A PDF without notes: only the Practice/Performance toggle, nothing over the page.
    await page.click('.top button[aria-label="Library"]')
    // An imported .4sc: a PDF without notes or a recording.
    await page.evaluate(() => {
      window.__addScores([{ file: '1:Imported', title: 'Imported 4sc', playable: false, pdf: true, user: true }])
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForTimeout(500)
    const mine = page.locator('ul.scores > li', { hasText: 'Imported 4sc' }).first().locator('button.open')
    await mine.scrollIntoViewIfNeeded()
    await mine.click()
    await page.waitForSelector('.pdfhost canvas')
    await page.waitForTimeout(600)
    const mini = (await page.locator('.minibar').innerText()).trim().replace(/\s+/g, ' ')
    // LIB-10: plus "Read the notes" where the device can read them.
    if (mini !== 'Read the notes Practice Performance') throw new Error('PDF-only bar: ' + mini)
    if (await page.locator('.nomap').isVisible().catch(() => false)) throw new Error('no-map note over the music')
    o = await overlap()
    if (o.length) throw new Error('PDF-only: ' + o.join(', '))
    await page.click('.top button[aria-label="Library"]')
    await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.waitForTimeout(600)
    // Landscape: music only; a tap shows one row below the music.
    await page.setViewportSize({ width: 852, height: 393 })
    await page.waitForTimeout(800)
    if (await page.locator('.minibar').isVisible()) throw new Error('landscape: controls shown before a tap')
    if (await page.locator('.top').isVisible()) throw new Error('landscape: header shown before a tap')
    await shot('62-iphone-landscape')
    const lm = await page.locator('.pdfhost').boundingBox()
    await page.mouse.click(lm.x + lm.width / 2, lm.y + lm.height / 2)
    await page.waitForSelector('.minibar', { state: 'visible' })
    o = await overlap()
    if (o.length) throw new Error('landscape row over the music: ' + o.join(', '))
    await shot('63-iphone-landscape-row')
    // Auto-hide is a setting: "After 4 s" hides the row by itself.
    await page.evaluate(() => localStorage.setItem('choirbird.autohide', '4'))
    await page.mouse.click(lm.x + lm.width / 2, lm.y + lm.height / 2)
    await page.waitForTimeout(200)
    await page.mouse.click(lm.x + lm.width / 2, lm.y + lm.height / 2)
    await page.waitForSelector('.minibar', { state: 'visible' })
    await page.waitForSelector('.minibar', { state: 'hidden', timeout: 6000 })
    await page.evaluate(() => localStorage.removeItem('choirbird.autohide'))
    // The setting is in About on a phone.
    await page.setViewportSize({ width: 393, height: 852 })
    await page.waitForTimeout(400)
    await page.click('.top button[aria-label="Library"]')
    await page.click('header button[aria-label="About ChoirBird"]')
    if (!(await page.locator('.about select[aria-label="Hide controls in landscape"]').count())) throw new Error('auto-hide setting missing')
    await page.click('.about button.primary')
    await page.setViewportSize({ width: W, height: H })
  })

  await step('lib_10 a PDF-only score: "Read the notes" runs in the background, shows progress, and the piece plays when done', async () => {
    await page.setViewportSize({ width: W, height: H })
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.waitForSelector('ul.scores')
    await page.evaluate(() => {
      window.__addScores([{ file: '1:Imported', title: 'Imported 4sc', playable: false, pdf: true, user: true }])
      document.dispatchEvent(new Event('visibilitychange'))
    })
    await page.waitForTimeout(400)
    const it = page.locator('ul.scores > li', { hasText: 'Imported 4sc' }).first().locator('button.open')
    await it.scrollIntoViewIfNeeded()
    await it.click()
    await page.waitForSelector('.pdfhost canvas')
    await page.click('footer button.conv')
    const calls = await page.evaluate(() => window.__store.converts)
    if (!calls?.includes('1:Imported')) throw new Error('convert_score not called: ' + JSON.stringify(calls))
    // The wire shape of convert::JobEvent: kind in snake_case, page 1-based.
    await page.evaluate(() =>
      window.__emit('convert', { kind: 'progress', id: '1:Imported', title: 'Imported 4sc', page: 2, pages: 3, fraction: 0.4 }),
    )
    const prog = (await page.locator('footer .convprog').innerText()).trim()
    if (prog !== 'Reading the notes… page 2 of 3') throw new Error('progress: ' + prog)
    // Progress is not "done": no ready notice, no reopening of the piece.
    if (await page.locator('.convnote').count()) throw new Error('progress was taken for done')
    await shot('70-convert-progress')
    // Back in the library while it runs; the notice offers to open the piece.
    await page.click('.top button[aria-label="Library"]')
    await page.evaluate(() => {
      window.__staves = [{ clef: 'G', clef_octave: 0 }]
      window.__converted('1:Imported')
      window.__emit('convert', { kind: 'done', id: '1:Imported', title: 'Imported 4sc', measures: 12 })
    })
    await page.waitForSelector('.convnote')
    const note = (await page.locator('.convnote').innerText()).replace(/\s+/g, ' ')
    if (!note.includes('Imported 4sc is ready')) throw new Error('notice: ' + note)
    await shot('71-convert-done')
    await page.click('.convnote button.chip')
    await page.waitForSelector('footer.transport button.play')
    if (await page.locator('.convnote').count()) throw new Error('notice still shown after Open')
    // A failure says why, in plain words.
    await page.evaluate(() =>
      window.__emit('convert', { kind: 'failed', id: '1:Other', title: 'Other', error: 'no staves found' }),
    )
    const fail = (await page.locator('.convnote').innerText()).replace(/\s+/g, ' ')
    if (!fail.includes('Could not read the notes in Other: no staves found')) throw new Error('failure: ' + fail)
    await page.click('.convnote button[aria-label="Close"]')
    await page.click('.top button[aria-label="Library"]')
  })

  await step('lib_13 after reading, staves the clefs do not settle are asked: defaults that fit, or Custom per staff', async () => {
    await page.setViewportSize({ width: W, height: H })
    if (await page.locator('.top button[aria-label="Library"]').count()) await page.click('.top button[aria-label="Library"]')
    await page.waitForSelector('ul.scores')
    // Two treble staves (EP 69: song and guitar): not sure, so asked.
    await page.evaluate(() => {
      window.__addScores([{ file: '1:Epistel', title: 'Epistel 69', playable: false, pdf: true, user: true }])
      window.__staves = [{ clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: 0 }]
      window.__converted('1:Epistel')
      window.__emit('convert', { kind: 'done', id: '1:Epistel', title: 'Epistel 69', measures: 26 })
    })
    await page.waitForSelector('.stavesheet')
    const radios = await page.locator('.stavesheet [role="radio"]').allInnerTexts()
    for (const want of ['Song and guitar', 'Piano', 'Custom']) if (!radios.includes(want)) throw new Error('options: ' + radios)
    if (radios.includes('Song and piano')) throw new Error('three-staff default offered for two staves: ' + radios)
    if ((await page.locator('.stavesheet [role="radio"][aria-checked="true"]').innerText()) !== 'Song and guitar') throw new Error('guess not preselected')
    // Custom: one choice per staff, named by its clef.
    await page.click('.stavesheet [role="radio"]:has-text("Custom")')
    if ((await page.locator('.stavesheet select').count()) !== 2) throw new Error('custom rows')
    const row = (await page.locator('.stavesheet .rows li').first().innerText()).replace(/\s+/g, ' ')
    if (!row.includes('Staff 1 (treble clef)')) throw new Error('row: ' + row)
    await shot('72-staves-custom')
    await page.click('.stavesheet [role="radio"]:has-text("Song and guitar")')
    await page.click('.stavesheet button.primary')
    await page.waitForSelector('.stavesheet', { state: 'detached' })
    const saved = await page.evaluate(() => window.__store.staffLayouts['1:Epistel'])
    if (saved.preset !== 'song_guitar') throw new Error('preset: ' + JSON.stringify(saved))
    const r = saved.roles.map((x) => `${x.name}:${x.program}:${x.octave_down}`).join(' ')
    if (r !== 'Song:null:false Guitar:24:true') throw new Error('roles: ' + r)
    await page.click('.convnote button[aria-label="Close"]')
    // Four staves, three treble and a bass: SATB without asking; Change reopens.
    await page.evaluate(() => {
      window.__addScores([{ file: '1:Hymn', title: 'Hymn', playable: false, pdf: true, user: true }])
      window.__staves = [{ clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: -1 }, { clef: 'F', clef_octave: 0 }]
      window.__converted('1:Hymn')
      window.__emit('convert', { kind: 'done', id: '1:Hymn', title: 'Hymn', measures: 8 })
    })
    await page.waitForSelector('.convnote button.chip:has-text("Change")')
    if (await page.locator('.stavesheet').count()) throw new Error('asked although the clefs were clear')
    const note = (await page.locator('.convnote').innerText()).replace(/\s+/g, ' ')
    if (!note.includes('Read as Choir SATB, four staves.')) throw new Error('note: ' + note)
    const hy = await page.evaluate(() => window.__store.staffLayouts['1:Hymn'].roles.map((x) => `${x.name}:${x.octave_down}`).join(' '))
    if (hy !== 'Soprano:false Alto:false Tenor:true Bass:false') throw new Error('satb roles: ' + hy)
    await page.click('.convnote button.chip:has-text("Change")')
    await page.waitForSelector('.stavesheet')
    if ((await page.locator('.stavesheet [role="radio"][aria-checked="true"]').innerText()) !== 'Choir SATB, four staves') throw new Error('earlier choice not shown')
    await page.click('.stavesheet button:has-text("Cancel")')
    await page.click('.convnote button[aria-label="Close"]')
    // On the score: Staves… lives in the ••• menu, so the phone header
    // keeps its Mixer button.
    await page.setViewportSize({ width: 390, height: 844 })
    await page.evaluate(() => (window.__staves = [{ clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: 0 }]))
    await page.locator('ul.scores > li', { hasText: 'Epistel 69' }).first().locator('button.open').click()
    await page.waitForSelector('.top button[aria-label="Mixer"]')
    if (await page.locator('.top > button:has-text("Staves")').count()) throw new Error('Staves in the header')
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.staves')
    await page.waitForSelector('.stavesheet')
    if ((await page.locator('.stavesheet [role="radio"][aria-checked="true"]').innerText()) !== 'Song and guitar') throw new Error('saved choice not shown')
    await page.click('.stavesheet button:has-text("Cancel")')
    await page.setViewportSize({ width: W, height: H })
    await page.evaluate(() => (window.__staves = undefined))
  })

  await step('lib_14 select a bar, say what its system is, from here on or this system only; markers in Staves; reset; received is read-only', async () => {
    const store = () => page.evaluate(() => (window.__store.arrangements ?? {})['1:Epistel'] ?? [])
    const title = () => page.locator('.systemsheet h3').innerText()
    const checked = () => page.locator('.systemsheet .col [role="radio"][aria-checked="true"]').innerText()
    await page.evaluate(() => {
      window.__staves = [{ clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: 0 }]
      window.__systems = [0, 4, 8]
    })
    // The bar under the cursor is on system 2 (bars 5 to 8).
    await page.evaluate(() => window.__seekBar(5))
    await page.waitForTimeout(150)
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.system')
    await page.waitForSelector('.systemsheet')
    if ((await title()) !== 'System 2 is…') throw new Error('title: ' + (await title()))
    if ((await checked()) !== 'Song and guitar') throw new Error('guess not preselected: ' + (await checked()))
    if ((await page.locator('.systemsheet .scope [role="radio"][aria-checked="true"]').innerText()) !== 'Apply from here on') throw new Error('scope default')
    await shot('73-system-is')
    await page.click('.systemsheet .col [role="radio"]:has-text("Piano")')
    await page.click('.systemsheet button.primary')
    await page.waitForSelector('.systemsheet', { state: 'detached' })
    let a = await store()
    if (a.length !== 1 || a[0].system !== 1 || a[0].only || a[0].preset !== 'piano') throw new Error('saved: ' + JSON.stringify(a))
    // Staves lists the systems and marks where the arrangement changes.
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.staves:not(.system)')
    await page.waitForSelector('.stavesheet .systems')
    const rows = await page.locator('.stavesheet .systems li').allInnerTexts()
    if (rows.length !== 3) throw new Error('rows: ' + rows)
    if (!rows[1].includes('bar 5: Piano') || !rows[1].includes('changes here')) throw new Error('row 2: ' + rows[1])
    if (!rows[2].includes('Piano') || rows[2].includes('changes here')) throw new Error('carry forward: ' + rows[2])
    // System 3 only: back to song and guitar.
    await page.locator('.stavesheet .systems li button').nth(2).click()
    await page.waitForSelector('.systemsheet')
    if ((await title()) !== 'System 3 is…') throw new Error('title 3')
    if ((await checked()) !== 'Piano') throw new Error('carried choice not preselected')
    await page.click('.systemsheet .col [role="radio"]:has-text("Song and guitar")')
    await page.click('.systemsheet .scope [role="radio"]:has-text("Only this system")')
    await page.click('.systemsheet button.primary')
    await page.waitForSelector('.systemsheet', { state: 'detached' })
    a = await store()
    if (a.length !== 2 || !a[1].only || a[1].system !== 2) throw new Error('only: ' + JSON.stringify(a))
    // Automatic again for system 3; keyboard: Escape closes.
    await page.evaluate(() => window.__seekBar(9))
    await page.waitForTimeout(150)
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.system')
    await page.waitForSelector('.systemsheet')
    await page.click('.systemsheet button.reset')
    await page.waitForSelector('.systemsheet', { state: 'detached' })
    if ((await store()).length !== 1) throw new Error('reset one')
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.system')
    await page.waitForSelector('.systemsheet')
    await page.keyboard.press('Escape')
    await page.waitForSelector('.systemsheet', { state: 'detached' })
    // Reset all from Staves.
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.staves:not(.system)')
    await page.click('.stavesheet button.resetall')
    await page.waitForSelector('.stavesheet', { state: 'detached' })
    if ((await store()).length !== 0) throw new Error('reset all')
    // Received with a set: shown, not changed.
    await page.evaluate(() => (window.__arrangementReceived = true))
    await page.click('.top button[aria-label="More"]')
    await page.click('.popover.more button.system')
    await page.waitForSelector('.systemsheet')
    if (!(await page.locator('.systemsheet [role="note"]').innerText()).includes('Came with the set')) throw new Error('received note')
    if (await page.locator('.systemsheet button.primary').count()) throw new Error('received is editable')
    await page.click('.systemsheet button:has-text("Close")')
    await page.evaluate(() => {
      window.__staves = undefined
      window.__systems = undefined
      window.__arrangementReceived = undefined
    })
  })

  await step('nfr_03 the next PDF page is drawn ahead: a page turn renders nothing new', async () => {
    // A fresh page so the count starts at zero; pdf.js render calls are
    // counted on CanvasRenderingContext2D (every render draws into one).
    const ctx3 = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, hasTouch: true })
    const p3 = await ctx3.newPage()
    await require('./mock.js').setup(p3, DIR)
    await p3.addInitScript(() => {
      window.__store.hints = ['reader', 'intro', 'start', 'tour']
      window.__renders = 0
      // pdf.js begins each page render with save() + a white fill of the
      // whole canvas; count those transforms per canvas instead: a new
      // off-screen canvas gets its first 2d context once per render.
      const gc = HTMLCanvasElement.prototype.getContext
      HTMLCanvasElement.prototype.getContext = function (k, ...a) {
        if (k === '2d' && !this.__counted && !this.isConnected) {
          this.__counted = true
          window.__renders++
        }
        return gc.call(this, k, ...a)
      }
    })
    await p3.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
    await p3.waitForSelector('ul.scores > li')
    await p3.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await p3.waitForSelector('.sheet canvas')
    // Pages 1, 2 (ahead) and later 3 get drawn while idle.
    await p3.waitForFunction(() => window.__renders >= 3, null, { timeout: 15000 })
    await p3.waitForTimeout(800)
    // Counted inside the page, 50 ms after page 2 shows. Asked from here, a
    // busy machine answers late and also counts page 4, which the reader
    // rightly draws ahead (at least 360 ms) after the turn.
    const before = await p3.evaluate(() => {
      window.__turned = new Promise((done) => {
        const look = () => {
          if (/^2\s*\//.test(document.querySelector('.pageno')?.textContent ?? '')) setTimeout(() => done(window.__renders), 50)
          else requestAnimationFrame(look)
        }
        look()
      })
      return window.__renders
    })
    await p3.click('button.pageturn.right')
    const during = await p3.evaluate(() => window.__turned)
    if (during !== before) throw new Error(`turn rendered ${during - before} page(s) instead of using the drawn-ahead one`)
    // The page shown is page 2 (not a stale bitmap of page 1).
    const label = await p3.locator('.sheet canvas').first().getAttribute('aria-label')
    if (!/2/.test(label ?? '')) throw new Error('canvas label ' + label)
    await ctx3.close()
  })

  await step('nfr_03 device perf self-test runs end to end and reports every measurement', async () => {
    // Only when the backend asks for it (CHOIRBIRD_PERF_SELFTEST on a device):
    // a fresh page here, so the main flow above is not disturbed.
    const ctx2 = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, hasTouch: true })
    const p2 = await ctx2.newPage()
    await require('./mock.js').setup(p2, DIR)
    await p2.addInitScript(() => {
      window.__perfSelftest = true
      window.__store.hints = ['reader', 'intro', 'start', 'tour']
    })
    await p2.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
    await p2.waitForFunction(() => (window.__store.perf ?? []).some(([n]) => n === 'perf done'), null, { timeout: 60000 })
    const names = await p2.evaluate(() => window.__store.perf.map(([n]) => n))
    for (const want of ['perf launch to library', 'perf library scroll', 'perf open Lacrymosa to first page', 'perf open Lacrymosa', 'perf page turn tap x8', 'perf page turn swipe x4', 'perf mixer scroll', 'perf library back']) {
      if (!names.some((n) => n.startsWith(want))) throw new Error(`missing "${want}": ${JSON.stringify(names)}`)
    }
    if (names.some((n) => n.startsWith('perf error'))) throw new Error(JSON.stringify(names))
    // Without the request nothing runs (the main page above never logged it).
    const main = await page.evaluate(() => (window.__store.perf ?? []).map(([n]) => n))
    if (main.some((n) => n.startsWith('perf '))) throw new Error('perf run started without being asked: ' + main)
    await ctx2.close()
  })

  console.log(errors.length ? 'ERRORS:\n' + errors.join('\n') : 'no page errors')
  await browser.close()
  process.exit(failed || errors.length ? 1 : 0)
})()
