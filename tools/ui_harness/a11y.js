// NFR-08 accessibility audit: axe-core (WCAG 2.0/2.1/2.2 A and AA rules) on
// every screen of the real UI, in each skin (light, dark, sepia) and both
// languages, at iPad mini size. Also checks that every control has an
// accessible name, that keyboard focus is visible, that text still fits at
// 200% text size, and that reduced motion turns animations off.
// Exit code 1 when anything fails.
const { webkit } = require('playwright')
const fs = require('fs')
const path = require('path')
const DIR = __dirname
const AXE = fs.readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8')
const W = Number(process.env.W || 744)
const H = Number(process.env.H || 1133)

const SCREENS = [
  ['library', async () => {}],
  // LIB-11 layouts: setlists as rows, and the columns (landscape: three).
  ['library-lists', async (p) => {
    await p.locator('.layoutsel button').nth(1).click()
    await p.waitForSelector('.rows')
  }],
  ['library-columns', async (p) => {
    await p.setViewportSize({ width: H, height: W })
    await p.locator('.layoutsel button').nth(2).click()
    await p.waitForSelector('.pane.content')
    await p.locator('.pane.lists .rows > li button').first().click().catch(() => {})
  }],
  ['metadata', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.info').click()
    await p.waitForSelector('.metasheet')
  }],
  ['about', async (p) => {
    await p.click('header button.aboutpill')
    await p.waitForSelector('.about')
  }],
  ['setlist', async (p) => {
    await p.click('.tabs > button.chip')
    await p.waitForSelector('.dlg input')
    await p.fill('.dlg input', 'A11y')
    await p.click('.dlg button.primary')
    await p.waitForSelector('h2.setname')
  }],
  ['dialog', async (p) => {
    await p.click('.tabs > button.chip')
    await p.waitForSelector('.dlg')
  }],
  ['dialog-choice', async (p) => {
    // SET-01: deleting a setlist that owns a score asks which to delete.
    await p.evaluate(() => {
      window.__store.setlists.push({ id: 'a11y', name: 'A11y', items: [{ kind: 'score', score: '1:Christmas', start_page: null, note: '' }] })
    })
    await p.reload()
    await p.click('[role=tab] >> text=A11y')
    await p.locator('.libbar button.chip').last().click({ timeout: 5000 })
    await p.waitForSelector('.dlg .details', { timeout: 5000 })
  }],
  ['add-scores', async (p) => {
    // SET-01: the picker that adds scores from inside a setlist.
    await p.evaluate(() => {
      window.__store.setlists.push({ id: 'a11y', name: 'A11y', items: [{ kind: 'score', score: '1:Christmas', start_page: null, note: '' }] })
    })
    await p.reload()
    await p.click('[role=tab] >> text=A11y')
    await p.click('.libbar button.addscores', { timeout: 5000 })
    await p.waitForSelector('.addsheet', { timeout: 5000 })
    await p.locator('.addsheet .pick input').first().check()
  }],
  ['reader-pdf', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.waitForTimeout(1200)
  }],
  ['reader-more', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button[aria-haspopup="dialog"]')
    await p.waitForSelector('.popover.more')
  }],
  ['reader-mixer', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    const mix = p.locator('.top button:has(svg)').last()
    if (!(await p.locator('aside.mixer').count())) await mix.click()
    await p.waitForSelector('aside.mixer')
    await p.click('.transport .exportwrap button')
  }],
  // PLAY-09: what one part plays as, with a family open.
  ['reader-instrument', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    if (!(await p.locator('aside.mixer').count())) await p.locator('.top button:has(svg)').last().click()
    await p.locator('.strip button.inst').first().click()
    await p.locator('dialog.instpicker summary').first().click()
  }],
  ['reader-annotate', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button.annotate')
    await p.waitForSelector('.annbar')
    await p.locator('.annbar .seg button').nth(4).click()
  }],
  ['reader-notation', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.locator('.top .seg button').nth(1).click()
    await p.waitForSelector('.score svg g.measure', { timeout: 20000 })
  }],
  // LIB-14: "This system is..." over the reader.
  ['reader-system', async (p) => {
    await p.evaluate(() => (window.__systems = [0, 4]))
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button[aria-haspopup="dialog"]')
    await p.click('.popover.more button.system')
    await p.waitForSelector('.systemsheet')
    await p.locator('.systemsheet .col [role="radio"]').last().click()
  }],
  ['reader-pdfonly', async (p) => {
    await p.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await p.waitForSelector('.transport.silent')
  }],
  // PERF-04: the controls for lining the parts up with a recording float
  // over the score (here: does the start match?).
  ['reader-recording-check', async (p) => {
    await p.evaluate(() => (window.__store.track = { offset_sec: 1, markers: [], anchors: [], duration_sec: 30, fired: new Set() }))
    await p.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button[aria-haspopup="dialog"]')
    await p.locator('.popover.more .track .row button').nth(1).click()
    await p.waitForSelector('.trackfloat .nudge')
  }],
  // PERF-04: a song the conductor chose, offered to the singer.
  ['reader-recording-offer', async (p) => {
    await p.evaluate(() => {
      window.__store.track = null
      window.__store.appleMusic = true
      window.__store.offeredSong = { store_id: '1440818588', title: 'Uptown Funk', artist: 'Mark Ronson', album: '', duration_sec: 270 }
    })
    await p.locator('ul.scores > li', { hasText: 'Min egen' }).locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button[aria-haspopup="dialog"]')
    await p.waitForSelector('.popover.more .track .take')
  }],
  ['performance', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.modeswitch button:nth-child(2)')
    await p.waitForSelector('.perfexit')
  }],
  // SET-03/04: instructions panel (with hints and a practice track) and a
  // received setlist with its instructions.
  ['reader-instructions', async (p) => {
    await p.evaluate(() => {
      window.__store.instructions = { '1:Lacrymosa': { text: 'Andas före t. 3. **Piano** se [noter](https://example.org).', parts: [{ who: 'Bo', part: 'Tenor 1' }] } }
      window.__store.member = 'Bo'
      window.__store.practice = { '1:Lacrymosa': ['Tenor 1', 'Bas 1'] }
    })
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.inspanel .barref')
  }],
  ['reader-instructions-edit', async (p) => {
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.pdfhost canvas')
    await p.click('.top button[aria-pressed][aria-label]:has-text("ℹ")')
    await p.click('.inspanel button.chip:not([aria-label])')
    await p.waitForSelector('.inspanel textarea')
  }],
  ['setlist-received', async (p) => {
    await p.evaluate(() => {
      // COND-02: ChoirBird shows them for a set signed by the conductor.
      const origin = { choir_id: 'ch1', choir_name: 'Kören', conductor_name: 'Hans', set_id: 'rx', version: 1 }
      window.__store.setlists = [{ id: 'rx', name: 'Vår', origin, rehearsal: [{ id: 'n1', date: '2026-11-30', title: 'Genrep', text: 'Tenorer: t. 12', parts: ['Tenor 1'] }], instructions: 'Samling **17.30**.', items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: 'Börja i t. 9' }] }]
      window.__store.receivedSet = 'rx'
    })
    await p.reload()
    await p.waitForSelector('.setins')
  }],
  // COND: the choir dialog for a member and for the conductor.
  ['choir-member', async (p) => {
    await p.click('header button[aria-label="My choir"], header button[aria-label="Min kör"]')
    await p.waitForSelector('.choir input[placeholder="KQ7M-2XPA"]')
  }],
  ['choir-conductor', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', public_key: 'PK', choirs: [{ choir_id: 'ch1', name: 'Kören', folder: null }] }
      window.__store.roster = { members: [{ member_id: 'm1', name: 'Bo', part: 'Tenor 1', device_name: 'iPad', joined: '2026-11-30', revoked: false }], invites: [] }
    })
    await p.evaluate(() => window.__emit('conductor-action', 'choir'))
    await p.click('.choir button[aria-pressed]')
    await p.waitForSelector('.choir .bigcode')
  }],
  // COND-23: the member register (Conductor > Member Register…) with a person open.
  ['conductor-register', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', public_key: 'PK', choirs: [{ choir_id: 'ch1', name: 'Kören', folder: null }] }
      window.__store.roster = { members: [{ member_id: 'm1', name: 'Bo Ström', part: 'B2', device_name: 'iPad', joined: '2026-11-30', revoked: false }, { member_id: 'm2', name: 'Dan Ny', part: 'T1', device_name: 'iPhone', joined: '2026-12-01', revoked: false }], invites: [] }
      const base = { choir: 'ch1', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', updated: 1 }
      window.__store.register = [
        { ...base, id: '00000000000000a1', name: 'Anna Ek', part: 'S1', phone: '070-111 22 33', email: 'anna@example.se', city: 'Lund' },
        { ...base, id: '00000000000000b2', name: 'Bo Ström', part: 'B2', email: 'bo@example.se' },
        { ...base, id: '00000000000000c3', name: 'Cecilia Ås', part: 'A2', status: 'leave' },
      ]
      window.__store.groups = [{ id: '00000000000000g1', choir: 'ch1', name: 'Styrelse', roles: ['Ordförande', 'Sekreterare'], updated: 1 }]
      window.__store.register[0].groups = [{ group: '00000000000000g1', role: 'Ordförande' }]
      window.__emit('conductor-action', 'members')
    })
    await p.waitForSelector('.register tbody')
    // The table may redraw once the rosters arrive; click again if so.
    for (let i = 0; i < 3 && !(await p.locator('.register form fieldset.grps').count()); i++) {
      await p.click('.register button.name >> text=Anna Ek')
      await p.waitForSelector('.register form fieldset.grps', { timeout: 5000 }).catch(() => {})
    }
    await p.waitForSelector('.register form fieldset.grps')
  }],
  // COND-23: a person in a window of their own (the app at ?person=<id>).
  ['conductor-person-window', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', public_key: 'PK', choirs: [{ choir_id: 'ch1', name: 'Kören', folder: null }] }
      window.__store.register = [{ id: '00000000000000a1', choir: 'ch1', name: 'Anna Ek', part: 'S1', phone: '', email: 'anna@example.se', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', groups: [{ group: '00000000000000g1', role: 'Ordförande' }], updated: 1 }]
      window.__store.groups = [{ id: '00000000000000g1', choir: 'ch1', name: 'Styrelse', roles: ['Ordförande', 'Sekreterare'], updated: 1 }]
    })
    const url = new URL(p.url())
    url.search = '?person=00000000000000a1'
    await p.goto(url.href)
    await p.waitForSelector('main.pwin fieldset.grps')
  }],
  // COND-23: a person window showing date problems.
  ['conductor-person-window-dates', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', public_key: 'PK', choirs: [{ choir_id: 'ch1', name: 'Kören', folder: null }] }
      window.__store.register = [{ id: '00000000000000a1', choir: 'ch1', name: 'Anna Ek', part: 'S1', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', groups: [], updated: 1 }]
      window.__store.groups = []
    })
    const url = new URL(p.url())
    url.search = '?person=00000000000000a1'
    await p.goto(url.href)
    await p.waitForSelector('main.pwin form')
    await p.fill('main.pwin input[placeholder="1980-05-17"]', '31.2.1980')
    await p.fill('main.pwin input[placeholder="2019"]', '2099')
    await p.click('main.pwin button[type=submit]')
    await p.waitForSelector('main.pwin p.bad')
  }],
  // COND-23: the register's groups and roles (board, committees).
  ['conductor-register-groups', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', public_key: 'PK', choirs: [{ choir_id: 'ch1', name: 'Kören', folder: null }] }
      window.__store.register = [{ id: '00000000000000a1', choir: 'ch1', name: 'Anna Ek', part: 'S1', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', groups: [{ group: '00000000000000g1', role: 'Ordförande' }], updated: 1 }]
      window.__store.groups = [{ id: '00000000000000g1', choir: 'ch1', name: 'Styrelse', roles: ['Ordförande', 'Sekreterare'], updated: 1 }, { id: '00000000000000g2', choir: 'ch1', name: 'Festkommitté', roles: [], updated: 1 }]
      window.__emit('conductor-action', 'members')
    })
    await p.waitForSelector('.register tbody')
    await p.click('.register .views button:nth-child(2)')
    await p.waitForSelector('.register .rgroups article')
    await p.click('.register .rgroups article button')
    await p.waitForSelector('.register .rgroups form.gedit textarea')
  }],
  // COND-19: Settings › Choirs (ChoirBird and folder choirs) and the library pane.
  ['conductor-settings-choirs', async (p) => {
    await p.evaluate(() => {
      window.__store.conductor = { registered: true, server: 'https://ch.example', name: 'Hans', email: 'h@example.org', account_email: 'h@example.org', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [
        { choir_id: 'ch1', name: 'Kören', folder: '/Users/h/Dropbox/Gamla', local: false },
        { choir_id: 'local-1', name: 'Mappkören', folder: '/Users/h/Dropbox/Mappkören', local: true },
      ] }
      window.__emit('open-settings', null)
    })
    await p.click('.settings nav button:has-text("Choirs"), .settings nav button:has-text("Körer")')
    await p.waitForSelector('.settings .folder-choirs')
  }],
  ['conductor-settings-library', async (p) => {
    await p.evaluate(() => window.__emit('open-settings', null))
    await p.click('.settings nav button:has-text("Library on your computers"), .settings nav button:has-text("Bibliotek på dina datorer")')
    await p.waitForSelector('.settings h3 >> text=/Library on your computers|Bibliotek på dina datorer/')
  }],
  // COND-22: ConductorBird's note editor (row, palette, keys, bar check) and
  // the conductor row on a setlist.
  ['conductor-edit', async (p) => {
    await p.evaluate(() => {
      window.__store.barIssues = [{ part: 0, measure: 1, number: '2', voice: '1', staff: 1, have: 3, want: 4 }]
      window.__store.barDoubts = [{ measure: 2, number: '3', parts: [0], staves: [0] }, { measure: 3, number: '4', parts: [0, 1], staves: [0, 1] }]
    })
    await p.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
    await p.click('.condrow button[data-action="edit-notes"]')
    await p.waitForSelector('.editbar .status >> text=/Bar 1|Takt 1/')
    await p.click('.editbar button:has-text("Keys"), .editbar button:has-text("Tangenter")')
    await p.waitForSelector('.keyshelp')
  }],
  ['conductor-setlist', async (p) => {
    await p.evaluate(() => {
      window.__store.setlists.push({ id: 'c22', name: 'Rättad', items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }] })
      // COND-23: a setlist sent to a choir: headings per choir, and the choir above the name.
      window.__store.setlists.push({ id: 'c23', name: 'Julkonsert', origin: { choir_id: 'ch1', choir_name: 'Kören', conductor_name: 'Hans', set_id: 'c23', version: 1 }, items: [{ kind: 'score', score: '1:Lacrymosa', start_page: null, note: '' }] })
    })
    await p.reload()
    await p.click('[role=tab] >> text=Julkonsert')
    await p.waitForSelector('.condrow')
    await p.waitForSelector('.choirhead')
  }],
  // Phase P first run: empty library and the one-time reader hint.
  ['first-run', async (p) => {
    await p.evaluate(() => { window.__store.hints = ['tour']; window.__removeScore('1:Mine', true); window.__removeScore('1:Scanned', true) })
    await p.reload()
    await p.waitForSelector('.welcome .trycard')
  }],
  ['reader-hint', async (p) => {
    await p.evaluate(() => { window.__store.hints = ['tour'] })
    await p.locator('ul.scores > li').first().locator('button.open').click()
    await p.waitForSelector('.readerhint')
  }],
  // HELP-01/02: the help (a topic open) and the introduction's first step.
  ['help', async (p) => {
    await p.click('header button[aria-label="Help"], header button[aria-label="Hjälp"]')
    await p.locator('.help nav li button').nth(6).click()
    await p.waitForSelector('.help article h3')
  }],
  ['tour', async (p) => {
    await p.evaluate(() => { window.__store.hints = ['reader'] })
    await p.reload()
    await p.waitForSelector('.tour [role=dialog]')
  }],
]

;(async () => {
  const only = process.env.ONLY
  const browser = await webkit.launch()
  let failures = 0
  const report = []
  for (const skin of ['light', 'dark', 'sepia']) {
    for (const lang of ['sv', 'en']) {
      for (const [name, go] of SCREENS) {
        if (only && !name.includes(only)) continue
        const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, hasTouch: true })
        const page = await ctx.newPage()
        await require('./mock.js').setup(page, DIR)
        await page.addInitScript(([skin, lang]) => {
          localStorage.setItem('cantor.skin', skin)
          localStorage.setItem('cantor.lang', lang)
        }, [skin, lang])
        // Instructions are edited in ConductorBird (COND-02).
        if (/^reader-instructions|^choir-conductor|^conductor-/.test(name)) await page.addInitScript(() => sessionStorage.setItem('__edition', 'conductor'))
        await page.goto((process.env.CANTOR_UI_URL || 'http://localhost:5173/'))
        await page.waitForSelector('ul.scores > li')
    await page.waitForSelector('.splash', { state: 'detached', timeout: 5000 })
        try {
          await go(page)
        } catch (e) {
          failures++
          report.push(`${skin}/${lang}/${name}: could not reach screen: ${e.message.split('\n')[0]}`)
          await ctx.close()
          continue
        }
        await page.waitForTimeout(400)
        await page.addScriptTag({ content: AXE })
        const res = await page.evaluate(async () => {
          const r = await window.axe.run(document, {
            runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
          })
          return r.violations.map((v) => ({
            id: v.id,
            impact: v.impact,
            help: v.help,
            nodes: v.nodes.slice(0, 4).map((n) => ({ target: n.target.join(' '), summary: (n.failureSummary || '').split('\n').slice(0, 3).join(' | ') })),
            count: v.nodes.length,
          }))
        })
        // Every interactive control has an accessible name.
        const unnamed = await page.evaluate(() => {
          const out = []
          for (const el of document.querySelectorAll('button, input, select, textarea, [role=button], [role=tab], [role=menuitem]')) {
            if (el.closest('[aria-hidden=true]') || el.offsetParent === null) continue
            const name =
              el.getAttribute('aria-label') ||
              (el.labels && [...el.labels].map((l) => l.textContent).join(' ')) ||
              el.getAttribute('title') ||
              el.getAttribute('placeholder') ||
              el.textContent
            if (!name || !name.trim()) out.push(el.outerHTML.slice(0, 120))
          }
          return out
        })
        const tag = `${skin}/${lang}/${name}`
        if (res.length || unnamed.length) {
          failures += res.length + unnamed.length
          for (const v of res) {
            report.push(`${tag}: [${v.impact}] ${v.id} (${v.count}) ${v.help}`)
            for (const n of v.nodes) report.push(`    ${n.target} :: ${n.summary}`)
          }
          for (const u of unnamed) report.push(`${tag}: unnamed control ${u}`)
        }
        await ctx.close()
      }
    }
  }

  // Keyboard: Tab reaches the library controls and focus is visible.
  {
    const ctx = await browser.newContext({ viewport: { width: W, height: H } })
    const page = await ctx.newPage()
    await require('./mock.js').setup(page, DIR)
    await page.goto((process.env.CANTOR_UI_URL || 'http://localhost:5173/'))
    await page.waitForSelector('ul.scores > li')
    await page.waitForSelector('.splash', { state: 'detached', timeout: 5000 })
    const seen = []
    for (let i = 0; i < 25; i++) {
      await page.keyboard.press('Tab')
      const f = await page.evaluate(() => {
        const el = document.activeElement
        if (!el || el === document.body) return null
        const cs = getComputedStyle(el)
        const visible =
          (cs.outlineStyle !== 'none' && parseFloat(cs.outlineWidth) > 0) || cs.boxShadow !== 'none'
        return { tag: el.tagName, text: (el.getAttribute('aria-label') || el.textContent || '').trim().slice(0, 30), visible }
      })
      if (f) seen.push(f)
    }
    const invisible = seen.filter((f) => !f.visible)
    if (seen.length < 8) {
      failures++
      report.push(`keyboard: only ${seen.length} focus stops on the library`)
    }
    if (invisible.length) {
      failures++
      report.push(`keyboard: focus not visible on ${invisible.map((f) => f.tag + ' ' + f.text).join(', ')}`)
    }
    // Space plays, arrows turn pages in the reader (pedal keys).
    await page.locator('ul.scores > li').first().locator('button.open').click()
    await page.waitForSelector('.pdfhost canvas')
    await page.locator('.pdfhost').click({ position: { x: 5, y: 5 } }).catch(() => {})
    await page.keyboard.press('Space')
    await page.waitForTimeout(200)
    const played = await page.evaluate(() => window.__calls.some((c) => c[0] === 'play'))
    if (!played) {
      failures++
      report.push('keyboard: Space did not start playback in the reader')
    }
    await ctx.close()
  }

  // Large text (200%): the reader's controls must not overflow off screen.
  {
    const ctx = await browser.newContext({ viewport: { width: W, height: H } })
    const page = await ctx.newPage()
    await require('./mock.js').setup(page, DIR)
    await page.addInitScript(() => localStorage.setItem('cantor.textScale', '2'))
    await page.goto((process.env.CANTOR_UI_URL || 'http://localhost:5173/'))
    await page.waitForSelector('ul.scores > li')
    await page.waitForSelector('.splash', { state: 'detached', timeout: 5000 })
    for (const screen of ['library', 'reader']) {
      if (screen === 'reader') {
        await page.locator('ul.scores > li').first().locator('button.open').click()
        await page.waitForSelector('.pdfhost canvas')
      }
      await page.waitForTimeout(400)
      const over = await page.evaluate(() => {
        const out = []
        const vw = document.documentElement.clientWidth
        for (const el of document.querySelectorAll('button, input, select, label, h1, h2, p')) {
          if (el.offsetParent === null) continue
          const r = el.getBoundingClientRect()
          if (r.right > vw + 1 || r.left < -1) out.push(el.tagName + ' ' + (el.textContent || '').trim().slice(0, 25))
        }
        return out
      })
      await page.screenshot({ path: path.join(DIR, 'shots', `a11y-bigtext-${screen}.png`) })
      if (over.length) {
        failures++
        report.push(`text 200% ${screen}: off-screen ${over.slice(0, 8).join('; ')}`)
      }
    }
    await ctx.close()
  }

  // Reduced motion: no transitions/animations longer than 10 ms.
  {
    const ctx = await browser.newContext({ viewport: { width: W, height: H }, reducedMotion: 'reduce' })
    const page = await ctx.newPage()
    await require('./mock.js').setup(page, DIR)
    await page.goto((process.env.CANTOR_UI_URL || 'http://localhost:5173/'))
    await page.waitForSelector('ul.scores > li')
    await page.waitForSelector('.splash', { state: 'detached', timeout: 5000 })
    const moving = await page.evaluate(() => {
      const out = []
      for (const el of document.querySelectorAll('*')) {
        const cs = getComputedStyle(el)
        const t = Math.max(...cs.transitionDuration.split(',').map((x) => parseFloat(x) || 0))
        const a = Math.max(...cs.animationDuration.split(',').map((x) => parseFloat(x) || 0))
        if (t > 0.01 || a > 0.01) out.push(el.tagName + '.' + el.className)
      }
      return out
    })
    if (moving.length) {
      failures++
      report.push(`reduced motion: still animating ${[...new Set(moving)].slice(0, 6).join(', ')}`)
    }
    await ctx.close()
  }

  await browser.close()
  console.log(report.length ? report.join('\n') : 'no accessibility findings')
  console.log(`a11y findings: ${failures}`)
  process.exit(failures ? 1 : 0)
})()
