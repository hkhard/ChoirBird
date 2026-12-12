// Microsoft Store screenshots (COND-24, DESK-01): the real UI with the mocked
// backend in marketing mode (the public Lacrymosa fixture, invented people),
// at 1920 x 1080 with a Windows user agent so the Windows wording shows.
// The Store takes 1366 x 768 or larger, 16:9 for desktop.
// Run: tools/ui_harness/run.sh winstore  (LANG_UI=sv for Swedish)
// PNGs land in $OUT/shots/win-<edition>-<lang>-<n>.png.
const { webkit } = require('playwright')
const path = require('path')
const DIR = __dirname
const LANG = process.env.LANG_UI === 'sv' ? 'sv' : 'en'
const sv = LANG === 'sv'
const out = (ed, n) => path.join(DIR, 'shots', `win-${ed}-${LANG}-${n}.png`)
const W = 1920
const H = 1080

const PEOPLE = [
  ['Anna Ek', 'S1', 'Lund'],
  ['Maria Lind', 'S1', 'Malmö'],
  ['Sara Holm', 'S2', 'Lund'],
  ['Eva Berg', 'S2', 'Lund'],
  ['Karin Sjö', 'A1', 'Dalby'],
  ['Lena Dahl', 'A1', 'Lund'],
  ['Cecilia Ås', 'A2', 'Malmö'],
  ['Per Strand', 'T1', 'Lund'],
  ['Johan Vik', 'T2', 'Staffanstorp'],
  ['Erik Moberg', 'B1', 'Lund'],
  ['Bo Ström', 'B2', 'Malmö'],
]

async function open(browser, edition, setup) {
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, hasTouch: false })
  const page = await ctx.newPage()
  await page.addInitScript(
    ([l, e]) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0 Store' })
      window.__marketing = true
      localStorage.setItem('cantor.skin', 'light')
      localStorage.setItem('cantor.lang', l)
      sessionStorage.setItem('__edition', e)
    },
    [LANG, edition],
  )
  await require('./mock.js').setup(page, DIR)
  await page.addInitScript(() => {
    window.__store.hints = ['reader', 'intro', 'start', 'tour']
  })
  await page.goto(process.env.CANTOR_UI_URL || 'http://localhost:5173/')
  // Conductor data goes in after the first load and survives the reload
  // (the mock keeps its store in sessionStorage), as in the harness.
  if (setup) {
    await page.waitForSelector('.splash', { state: 'detached', timeout: 8000 })
    await page.evaluate(setup.fn, setup.arg)
    await page.reload()
  }
  await page.waitForSelector('ul.scores > li')
  await page.waitForSelector('.splash', { state: 'detached', timeout: 8000 })
  const close = page.locator('.getstarted button.secondary, .intro button.secondary')
  if (await close.count()) await close.first().click().catch(() => {})
  await page.waitForTimeout(400)
  return page
}

async function reader(page) {
  await page.locator('ul.scores > li', { hasText: 'Lacrymosa' }).first().locator('button.open').click()
  await page.waitForSelector('.pdfview canvas, .sheet canvas, .pdfhost canvas', { timeout: 20000 })
  await page.waitForTimeout(1500)
  const hint = page.locator('.readerhint button.primary')
  if (await hint.count()) await hint.click()
  await page.waitForTimeout(300)
}

async function cursorAt(page, sec) {
  const scrub = page.locator('input.scrub:visible').first()
  if (await scrub.count()) {
    await scrub.evaluate((el, s) => {
      el.value = String(s)
      el.dispatchEvent(new Event('input', { bubbles: true }))
      el.dispatchEvent(new Event('change', { bubbles: true }))
    }, sec)
  }
  await page.waitForTimeout(700)
}

async function showMixer(page) {
  if (!(await page.locator('.mixer').isVisible().catch(() => false))) await page.click('button[aria-label="Mixer"]').catch(() => {})
  await page.waitForTimeout(600)
  await page.locator('.strip button.name').nth(1).click().catch(() => {})
  await page.waitForTimeout(200)
  await page.click(`button:has-text("${sv ? 'Min stämma' : 'My part'}")`).catch(() => {})
  await page.waitForTimeout(500)
}

async function hideMixer(page) {
  if (await page.locator('.mixer').isVisible().catch(() => false))
    await page.click(`button[aria-label="${sv ? 'Dölj mixer' : 'Hide mixer'}"]`).catch(() => {})
  await page.waitForTimeout(400)
}

async function view(page, label) {
  const direct = page.locator(`.top button:has-text("${label}")`).first()
  if (await direct.isVisible().catch(() => false)) return direct.click()
  await page.click('.top button:has-text("•••")')
  await page.click(`.popover.more button:has-text("${label}")`)
  if (await page.locator('.popover.more').isVisible().catch(() => false)) await page.click('.top button:has-text("•••")')
}

// A signed-in conductor with one choir, its members and a register.
function conductorSetup(people, choir, set) {
  return { fn: ([people, choir, set]) => {
    const st = window.__store
    st.conductor = {
      registered: true,
      server: 'https://ch.example',
      name: 'Hans',
      email: 'conductor@example.org',
      account_email: 'conductor@example.org',
      role: 'owner',
      public_key: 'PK',
      fingerprint: 'K7QM-2XPA',
      choirs: [{ choir_id: 'ch1', name: choir, folder: null, local: false }],
    }
    st.roster = {
      members: people.slice(0, 8).map(([name, part], i) => ({ member_id: 'm' + i, name, part, device_name: 'iPhone', joined: '2026-11-30', revoked: false })),
      invites: [],
    }
    st.register = people.map(([name, part, city], i) => ({
      id: 'p' + i,
      name,
      part,
      phone: `070-${100 + i} ${10 + i} ${20 + i}`,
      email: name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z]+/g, '.') + '@example.se',
      street: '',
      postcode: '',
      city,
      birthday: '',
      since: '2019-08-20',
      status: 'active',
      notes: '',
      member_id: i < 8 ? 'm' + i : '',
      groups: [],
      updated: 1,
      choir: 'ch1',
    }))
  }, arg: [people, choir, set] }
}

;(async () => {
  const browser = await webkit.launch()
  // ChoirBird: the score with the mixer, the notation, the library.
  {
    const page = await open(browser, 'choir')
    await reader(page)
    await cursorAt(page, 9)
    await showMixer(page)
    await page.screenshot({ path: out('choir', 1) })
    await hideMixer(page)
    await view(page, sv ? 'Notbild' : 'Notation').catch(() => {})
    await page.waitForSelector('.score svg', { timeout: 20000 }).catch(() => {})
    await cursorAt(page, 9)
    await page.waitForTimeout(1200)
    await page.screenshot({ path: out('choir', 2) })
    await page.context().close()
  }
  {
    const page = await open(browser, 'choir')
    await page.screenshot({ path: out('choir', 3) })
    await page.context().close()
  }
  // ConductorBird: the setlist with the conductor row, the member register,
  // the score with instructions.
  const choir = sv ? 'Kammarkören' : 'Chamber Choir'
  const set = sv ? 'Vårkonsert' : 'Spring concert'
  {
    const page = await open(browser, 'conductor', conductorSetup(PEOPLE, choir, set))
    await page.click(`[role=tab] >> text=${set}`).catch(() => {})
    await page.waitForTimeout(600)
    await page.screenshot({ path: out('conductor', 1) })
    await page.evaluate(() => window.__emit('conductor-action', 'members'))
    await page.locator('.register[role=dialog]').waitFor()
    await page.waitForTimeout(600)
    await page.screenshot({ path: out('conductor', 2) })
    await page.context().close()
  }
  {
    const page = await open(browser, 'conductor', conductorSetup(PEOPLE, choir, set))
    await reader(page)
    await hideMixer(page)
    await page.click('.top button[aria-label="Instructions"], .top button[aria-label="Instruktioner"]').catch(() => {})
    const edit = page.locator(`.inspanel button:has-text("${sv ? 'Redigera' : 'Edit'}")`)
    if (await edit.count()) {
      await edit.click()
      await page.fill(
        '.inspanel textarea',
        sv
          ? 'Andas före takt 3.\n\n**Alt** håll tonen ut i takt 8.\n\nPianot börjar i takt 2.'
          : 'Breathe before bar 3.\n\n**Altos** hold the note through bar 8.\n\nPiano from bar 2.',
      )
      const done = page.locator(`.inspanel button:has-text("${sv ? 'Klar' : 'Done'}"), .inspanel button:has-text("${sv ? 'Spara' : 'Save'}")`)
      if (await done.count()) await done.first().click()
    }
    await cursorAt(page, 9)
    await page.waitForTimeout(800)
    await page.screenshot({ path: out('conductor', 3) })
    await page.context().close()
  }
  await browser.close()
  console.log('winstore shots done')
})()
