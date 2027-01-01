// Shared harness setup: the Tauri backend mocked in memory, the PDF served
// for the cantor:// scheme. Used by harness.js (features) and a11y.js.
const fs = require('fs')
const path = require('path')

exports.setup = async function setup(page, dir) {
  const xml = fs.readFileSync(path.join(dir, 'score.musicxml'), 'utf8')
  const pdf = fs.readFileSync(path.join(dir, 'score.pdf'))
  const boxes = JSON.parse(fs.readFileSync(path.join(dir, 'score.measures.json'), 'utf8'))
  await page.route('http://cantor.localhost/**', (r) => r.fulfill({ body: pdf, contentType: 'application/pdf' }))
  // DATA-01 / NFR-05 / NFR-07: the app must work with no network and must not
  // call out. Every request that is not the local dev server or the cantor://
  // scheme is blocked and recorded in page.__external.
  page.__external = []
  await page.route(/^(?!http:\/\/(localhost|127\.0\.0\.1|cantor\.localhost)[:/]).*/, (r) => {
    const u = r.request().url()
    if (u.startsWith('data:') || u.startsWith('blob:')) return r.continue()
    page.__external.push(u)
    return r.abort('internetdisconnected')
  })
  await page.exposeBinding('__node', () => null)
  await page.addInitScript(
    ({ xml, boxes }) => {
      window.__boxes = boxes
      window.__xml = xml
      const calls = []
      window.__calls = calls
      const store = { metadata: {}, setlists: [], settings: {}, ann: null, pipe: [], scoreOrder: [], setlistOrder: [], home: { group: 'setlists', tab: '' }, hints: ['reader', 'tour'] }
      // Survives page reloads within one harness run (like library.json).
      try {
        const kept = JSON.parse(sessionStorage.getItem('__cantorStore') || 'null')
        if (kept) Object.assign(store, kept)
      } catch {}
      // Everything except the transient annotation document survives.
      addEventListener('beforeunload', () => {
        const { ann, ...keep } = store
        void ann
        sessionStorage.setItem('__cantorStore', JSON.stringify(keep))
      })
      window.__store = store
      const scores = [
        // The user's own copies (as after an import); the bundled demo is
        // '0:Demo' and only appears in Getting started.
        { file: '1:Lacrymosa', title: 'Lacrymosa', playable: true, pdf: true, user: true },
        { file: '1:Christmas', title: 'Christmas Day', playable: true, pdf: false, user: true },
        { file: '0:Demo', title: 'Lacrymosa (demo)', playable: true, pdf: true, user: false },
        { file: '1:Mine', title: 'Min egen', playable: false, pdf: true, user: true },
        { file: '1:Scanned', title: 'Skannad', playable: true, pdf: false, user: true },
      ]
      // Marketing screenshots: a library of public-domain choir pieces only.
      if (window.__marketing) {
        scores.splice(0, scores.length,
          { file: '1:Lacrymosa', title: 'Lacrymosa', playable: true, pdf: true, user: true },
          { file: '1:Ave', title: 'Ave verum corpus', playable: true, pdf: true, user: true },
          { file: '1:Hallelujah', title: 'Hallelujah Chorus', playable: true, pdf: true, user: true },
          { file: '1:Sicut', title: 'Sicut cervus', playable: true, pdf: true, user: true },
          { file: '1:Locus', title: 'Locus iste', playable: true, pdf: true, user: true },
          { file: '1:Cantique', title: 'Cantique de Jean Racine', playable: false, pdf: true, user: true },
          // Public-domain pieces only (composers dead more than 70 years).
          { file: '1:Ubi', title: 'Ubi caritas', playable: true, pdf: true, user: true },
          { file: '1:Sanctus', title: 'Sanctus', playable: true, pdf: true, user: true },
          { file: '1:Bogoroditse', title: 'Bogoroditse Devo', playable: true, pdf: true, user: true },
          { file: '1:Abendlied', title: 'Abendlied', playable: true, pdf: true, user: true },
          { file: '1:Jubilate', title: 'Jubilate Deo', playable: true, pdf: true, user: true },
          { file: '1:Vesper', title: 'Den blomstertid nu kommer', playable: true, pdf: true, user: true },
          { file: '1:Miserere', title: 'Miserere mei, Deus', playable: true, pdf: true, user: true },
          { file: '1:Magnum', title: 'O magnum mysterium', playable: true, pdf: true, user: true },
          { file: '1:Osjusti', title: 'Os justi', playable: true, pdf: true, user: true },
          { file: '1:Cantate', title: 'Cantate Domino', playable: true, pdf: true, user: true },
          { file: '1:Nacht', title: 'Die Nacht', playable: true, pdf: true, user: true },
          { file: '1:Linden', title: 'Der Lindenbaum', playable: true, pdf: true, user: true },
        )
        // A concert setlist, as a choir singer would have one.
        if (!store.setlists.length)
          store.setlists = [
            { id: 'spring', name: localStorage.getItem('cantor.lang') === 'sv' ? 'Vårkonsert' : 'Spring concert', items: ['1:Ave', '1:Locus', '1:Lacrymosa', '1:Hallelujah'].map((score) => ({ kind: 'score', score, start_page: null })) },
            { id: 'advent', name: 'Advent', items: ['1:Bogoroditse', '1:Ubi', '1:Jubilate'].map((score) => ({ kind: 'score', score, start_page: null })) },
          ]
        const composers = { '1:Lacrymosa': 'W. A. Mozart', '1:Ave': 'W. A. Mozart', '1:Hallelujah': 'G. F. Handel', '1:Sicut': 'G. P. da Palestrina', '1:Locus': 'Anton Bruckner', '1:Cantique': 'Gabriel Fauré', '1:Ubi': 'Gregorian chant', '1:Sanctus': 'Charles Gounod', '1:Bogoroditse': 'Sergei Rachmaninoff', '1:Abendlied': 'Josef Rheinberger', '1:Jubilate': 'Giovanni Gabrieli', '1:Vesper': 'Swedish folk hymn', '1:Miserere': 'Gregorio Allegri', '1:Magnum': 'T. L. de Victoria', '1:Osjusti': 'Anton Bruckner', '1:Cantate': 'H. L. Hassler', '1:Nacht': 'Franz Schubert', '1:Linden': 'Franz Schubert' }
        for (const [f, composer] of Object.entries(composers)) store.metadata[f] = { ...(store.metadata[f] ?? {}), composer }
      }
      // Test hook: add scores (e.g. a MusicXML and a PDF that arrived apart).
      window.__addScores = (list) => scores.push(...list.filter((n) => !scores.some((x) => x.file === n.file)))
      window.__listeners = {}
      window.__emit = (event, payload) =>
        (window.__listeners[event] ?? []).forEach((h) => window['_' + h]?.({ event, id: 1, payload }))
      // A converted score now has notes (open_score / list_scores follow).
      window.__converted = (file) => {
        store.convertedFiles = [...(store.convertedFiles ?? []), file]
        const s = scores.find((x) => x.file === file)
        if (s) s.playable = true
      }
      // keep = true: stays removed after a reload (first-run scenarios).
      window.__removeScore = (file, keep) => {
        const i = scores.findIndex((x) => x.file === file)
        if (i >= 0) scores.splice(i, 1)
        if (keep) store.gone = [...(store.gone ?? []), file]
      }
      for (const f of store.gone ?? []) window.__removeScore(f)
      // A score added by a test; kept across reloads.
      window.__addScore = (s) => {
        if (!scores.some((x) => x.file === s.file)) scores.push(s)
        if (!(store.added ?? []).some((x) => x.file === s.file)) store.added = [...(store.added ?? []), s]
      }
      for (const s of store.added ?? []) if (!(store.gone ?? []).includes(s.file)) window.__addScore(s)
      const defSettings = () => ({ my_part: null, strips: [], tempo_percent: 100, view: 'pdf', choir: 'auto', presets: [], transpose: 0, hidden_parts: [] })
      let pos = 0
      let playing = false
      // COND: edition (sessionStorage '__edition' = 'conductor' for ConductorBird).
      const edition = () => sessionStorage.getItem('__edition') || 'choir'
      const visible = (id) =>
        edition() === 'conductor' || store.setlists.some((sl) => sl.origin && sl.items.some((it) => it.kind === 'score' && it.score === id))
      const handlers = {
        edition: () => edition(),
        // COND-25: ConductorBird for Mac updates itself. A test sets
        // store.update = { enabled, offer } and reads the calls back.
        update_enabled: () => !!store.update?.enabled,
        update_check: ({ manual, lang }) => {
          store.updateChecks = [...(store.updateChecks ?? []), { manual, lang }]
          if (!store.update?.enabled) return null
          const o = store.update.offer ?? null
          if (o && !manual && store.update.skipped === o.version) return null
          return o
        },
        update_skip: ({ version }) => {
          store.update = { ...(store.update ?? {}), skipped: version }
        },
        update_install: () => {
          store.update = { ...(store.update ?? {}), installs: (store.update?.installs ?? 0) + 1 }
          window.__emit('update-progress', { downloaded: 50, total: 100 })
          window.__emit('update-progress', { downloaded: 100, total: 100 })
        },
        'plugin:app|version': () => '1.2.7',
        choir_memberships: () => store.memberships ?? [],
        // COND-19: the one-time report after leaked keys were replaced.
        exposure_take: () => {
          const e = store.exposure ?? null
          store.exposure = null
          return e
        },
        choir_pending_link: () => {
          const l = store.pendingLink ?? null
          store.pendingLink = null
          return l
        },
        choir_join: ({ link, secret }) => {
          if (!/\/j\/[A-Za-z0-9_-]+#/.test(link) && !/^[A-Z0-9]{8}$/.test(link.toUpperCase().replace(/[\s-]/g, ''))) throw 'type the invitation code (8 letters and digits) or paste the link (400)'
          if (secret !== 'viola-lark-motet-42' && secret !== '123456') throw 'wrong password or code (401)'
          const m = { choir_id: 'ch1', choir_name: 'Kammarkören', conductor_name: 'Hans', name: 'Bo', part: 'Tenor 1', server: 'https://ch.example', folder: null, sets: 0, fingerprint: 'K7QM-2XPA' }
          store.memberships = [m]
          return m
        },
        choir_pick_folder: () => store.pickFolder ?? null,
        choir_join_folder: ({ folder, name, part }) => {
          if (!store.choirCards?.[folder]) throw `no "ChoirBird choir.json" in ${folder}: is this the choir's shared folder?`
          const c = store.choirCards[folder]
          const m = { choir_id: c.choir_id, choir_name: c.choir_name, conductor_name: c.conductor_name, name, part, server: '', folder, sets: 0, fingerprint: 'K7QM-2XPA' }
          store.memberships = [...(store.memberships ?? []).filter((x) => x.choir_id !== c.choir_id), m]
          return m
        },
        conductor_set_name: ({ name }) => {
          store.conductor = { ...handlers.conductor_info(), name }
          return store.conductor
        },
        conductor_create_local_choir: ({ name, folder }) => {
          // COND-19: never in, on or around the library sync folder.
          if (store.libraryFolderPath && (folder + '/').startsWith(store.libraryFolderPath + '/')) throw 'folder-overlap:library'
          const info = handlers.conductor_info()
          if (!info.name) throw 'write your name first'
          const c = { choir_id: 'local-' + (info.choirs.length + 1), name, folder, local: true }
          store.conductor = { ...info, choirs: [...info.choirs, c] }
          store.choirCards = { ...(store.choirCards ?? {}), [folder]: { choir_id: c.choir_id, choir_name: name, conductor_name: info.name } }
          return c
        },
        choir_leave: ({ choir }) => {
          store.memberships = (store.memberships ?? []).filter((m) => m.choir_id !== choir)
        },
        choir_set_folder: ({ choir, folder }) => {
          const m = (store.memberships ?? []).find((x) => x.choir_id === choir)
          if (m) m.folder = folder
        },
        choir_sync: () => {
          const incoming = store.choirIncoming ?? []
          store.choirIncoming = []
          for (const sl of incoming) {
            store.setlists = store.setlists.filter((x) => !(x.origin && x.origin.set_id === sl.origin.set_id))
            store.setlists.push(sl)
          }
          // COND-21: the conductor's renames and deletes (setlist only).
          const renamed = []
          const removed = []
          for (const ch of store.choirChanges ?? []) {
            const sl = store.setlists.find((x) => x.origin && x.origin.set_id === ch.set_id)
            if (!sl) continue
            if (ch.op === 'rename') {
              renamed.push(`${sl.name} → ${ch.name}`)
              sl.name = ch.name
            } else {
              removed.push(sl.name)
              store.setlists = store.setlists.filter((x) => x !== sl)
            }
          }
          store.choirChanges = []
          // DATA-04: errors the next sync reports (e.g. a set that does not fit).
          const errors = store.choirErrors ?? []
          store.choirErrors = []
          return { imported: incoming.map((s) => s.name), errors, setlists: incoming.map((s) => s.id), removed, renamed }
        },
        conductor_info: () =>
          store.conductor ?? { registered: false, server: '', name: '', email: '', account_email: '', role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [] },
        conductor_register: ({ server, code, name, email }) => {
          if (code) {
            if (code !== 'rc') throw 'wrong registration code (401)'
          } else if (!(store.plans ?? []).includes(email.toLowerCase())) {
            // COND-14: a new email gets one 90-day trial.
            if ((store.trialUsed ?? []).includes(email.toLowerCase())) throw 'This email\'s conductor plan has expired. (402)'
            store.trialUsed = [...(store.trialUsed ?? []), email.toLowerCase()]
            store.planSource = 'trial'
            store.planExpires = Math.floor(Date.now() / 1000) + 90 * 86400
          }
          store.conductor = { registered: true, server, name, email, account_email: email, role: 'owner', public_key: 'PK', fingerprint: 'K7QM-2XPA', choirs: [] }
          return store.conductor
        },
        // COND-16: sign in by a mailed link or 6-digit code ("123456" here),
        // sign out, devices and score admins (3 seats).
        conductor_sign_in_start: ({ server, email, lang }) => {
          if (store.conductor?.registered) throw 'sign out first'
          store.signinMails = [...(store.signinMails ?? []), { server, email: email.toLowerCase(), lang }]
        },
        conductor_sign_in_finish: ({ server, token, email, code }) => {
          if (store.conductor?.registered) throw 'sign out first'
          let who = (email || '').toLowerCase()
          if (token) {
            if (token !== store.signinToken?.token) throw 'This sign-in link is not valid. Ask for a new one. (401)'
            who = store.signinToken.email
            store.signinToken = null
          } else if (code !== '123456' || !(store.signinMails ?? []).some((m) => m.email === who)) {
            throw 'Wrong or old code. Ask for a new one. (401)'
          }
          // COND-14: a new email gets one 90-day trial, after the link worked.
          if (!(store.trialUsed ?? []).includes(who) && !(store.plans ?? []).includes(who)) {
            store.trialUsed = [...(store.trialUsed ?? []), who]
            store.planSource = 'trial'
            store.planExpires = Math.floor(Date.now() / 1000) + 90 * 86400
          }
          const local = (store.conductor?.choirs ?? []).filter((c) => c.local)
          const owner = store.adminOf?.[who] ?? who
          const saved = store.accountChoirs?.[owner] ?? []
          store.conductor = {
            registered: true,
            server: server || 'https://ch.example',
            name: store.conductor?.name || 'Hans',
            email: who,
            account_email: owner,
            role: owner === who ? 'owner' : 'admin',
            public_key: 'PK',
            fingerprint: 'K7QM-2XPA',
            choirs: [...local, ...saved],
          }
          store.devices = [{ device_id: 'd-this', name: 'MacBook Air', email: who, created: '1', last_seen: '1', current: true }, ...(store.otherDevices ?? [])]
          return store.conductor
        },
        conductor_sign_in_link: ({ link }) => {
          const m = /^conductorbird:\/\/signin\?server=([^&]+)&t=([A-Za-z0-9_-]{20,100})$/.exec(link)
          if (!m) throw 'this is not a ConductorBird sign-in link'
          return handlers.conductor_sign_in_finish({ server: decodeURIComponent(m[1]), token: m[2], email: '', code: '' })
        },
        conductor_sign_out: () => {
          const c = store.conductor
          if (c?.registered) {
            store.accountChoirs = { ...(store.accountChoirs ?? {}), [c.account_email ?? c.email]: c.choirs.filter((x) => !x.local) }
          }
          store.signOuts = (store.signOuts ?? 0) + 1
          store.conductor = { registered: false, server: '', name: c?.name ?? '', email: '', account_email: '', role: 'owner', public_key: 'PK2', fingerprint: 'M3XZ-8QPA', choirs: (c?.choirs ?? []).filter((x) => x.local) }
          return true
        },
        conductor_devices: () => store.devices ?? [],
        conductor_revoke_device: ({ device }) => {
          store.devices = (store.devices ?? []).filter((d) => d.device_id !== device)
          store.otherDevices = (store.otherDevices ?? []).filter((d) => d.device_id !== device)
        },
        conductor_seats: () => {
          const admins = store.admins ?? []
          const free = store.planSource === 'owner_free'
          return { owner: store.conductor?.account_email ?? '', role: store.conductor?.role ?? 'owner', seats: free ? null : 3, used: (store.devices ?? []).filter((d) => d.email === store.conductor?.account_email).length + admins.length, admins }
        },
        conductor_add_admin: ({ email }) => {
          const s = handlers.conductor_seats()
          if (s.seats !== null && s.used + 1 > s.seats) throw 'All 3 seats are taken. Sign out a Mac or remove a score admin first. (409)'
          store.admins = [...(store.admins ?? []), { email: email.toLowerCase(), added: '1', devices: 0 }]
          store.adminOf = { ...(store.adminOf ?? {}), [email.toLowerCase()]: store.conductor.account_email }
          return handlers.conductor_seats()
        },
        conductor_remove_admin: ({ email }) => {
          store.admins = (store.admins ?? []).filter((a) => a.email !== email)
          return handlers.conductor_seats()
        },
        conductor_purchase: ({ email }) => {
          store.plans = [...(store.plans ?? []), email.toLowerCase()]
          const now = Math.floor(Date.now() / 1000)
          store.planExpires = Math.max(store.planExpires ?? now, now) + 365 * 86400
          return { plan: 'conductor', source: 'simulated', expires: store.planExpires }
        },
        conductor_plan: () => ({
          email: store.conductor?.account_email || store.conductor?.email || null,
          signed_in_as: store.conductor?.email ?? null,
          role: store.conductor?.role ?? 'owner',
          plan: 'conductor',
          source: store.planSource ?? 'simulated',
          expires: store.planExpires ?? null,
          period: store.planPeriod ?? null,
          status: store.planStatus ?? null,
          cancel_at_period_end: store.planCancelAtEnd ?? false,
          manage: store.planManage ?? false,
          simulation: store.planSimulation ?? true,
        }),
        // COND-15: Stripe Checkout session, customer portal and the browser opener.
        conductor_checkout: ({ period, email }) => {
          if (store.stripeNotConfigured) throw 'Subscriptions are not set up on this server yet. (503)'
          store.checkouts = [...(store.checkouts ?? []), { period, email }]
          return `https://checkout.stripe.com/c/pay/cs_test_${period}${(store.checkouts ?? []).length}`
        },
        conductor_billing_portal: () => {
          if (!store.planManage) throw 'There is no subscription to manage. (404)'
          return 'https://billing.stripe.com/p/session/test_1'
        },
        open_url: ({ url }) => {
          if (!/^https:\/\/(checkout\.stripe\.com|billing\.stripe\.com|link\.com|app\.link\.com)\//.test(url)) throw 'not a Stripe address'
          store.openedUrl = url
        },
        conductor_create_choir: ({ name }) => {
          const c = { choir_id: 'ch' + (store.conductor.choirs.length + 1), name, folder: null, local: false }
          store.conductor.choirs.push(c)
          return c
        },
        conductor_rehearsal_code: () => {
          const st = store.conductorSettings ?? { code_step: 30, qr_join: true }
          const qr = st.qr_join && store.conductor?.registered
          return {
            code: '482913',
            seconds_left: 17,
            step: st.code_step,
            pass_url: qr ? 'https://ch.example/p#v1.ch1.1800000000.c2ln' : null,
            qr_svg: qr ? '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><rect width="4" height="4" fill="#fff"/><rect width="2" height="2" fill="#000"/></svg>' : null,
          }
        },
        conductor_delete_choir: ({ choir }) => {
          store.conductor.choirs = store.conductor.choirs.filter((c) => c.choir_id !== choir)
          return store.conductor
        },
        conductor_settings: () => store.conductorSettings ?? { code_step: 30, qr_join: true, on_delete: 'ask', keymap: 'musescore' },
        // COND-21: rename and delete of a published setlist reach the choir.
        conductor_is_published: ({ setlist }) => !!(store.published ?? {})[setlist],
        conductor_set_renamed: ({ setlist, oldName }) => {
          if (!(store.published ?? {})[setlist]) return false
          store.changesSent = [...(store.changesSent ?? []), { op: 'rename', setlist, oldName, name: store.setlists.find((s) => s.id === setlist).name }]
          return true
        },
        conductor_unpublish: ({ setlist }) => {
          if (!(store.published ?? {})[setlist]) return false
          store.changesSent = [...(store.changesSent ?? []), { op: 'delete', setlist }]
          const { [setlist]: _, ...rest } = store.published
          store.published = rest
          return true
        },
        conductor_save_settings: ({ settings }) => {
          if (![30, 60, 180].includes(settings.code_step)) throw 'the code interval must be 30 s, 1 min or 3 min'
          store.conductorSettings = { ...settings }
          return store.conductorSettings
        },
        choir_parse_pass: ({ link }) => {
          const m = /^choirbird:\/\/pass\?server=([^&]+)&pass=(v1\.[\w-]+\.\d+\.[\w-]+)$/.exec(link.trim())
          return m ? { server: decodeURIComponent(m[1]), pass: m[2] } : null
        },
        choir_pass_join: ({ link, name, part }) => {
          if (!name.trim()) throw 'type your name'
          const m = { choir_id: 'qr1', choir_name: 'Rehearsal Choir', conductor_name: 'Hans', name, part, server: 'https://ch.example', folder: null, fingerprint: 'K7QM-2XPA' }
          store.memberships = [...(store.memberships ?? []), m]
          return m
        },
        conductor_roster: () => store.roster ?? { members: [], invites: [] },
        conductor_suggest_password: () => 'viola-lark-motet-42',
        conductor_invite: ({ name, part, email, method }) => {
          store.roster = store.roster ?? { members: [], invites: [] }
          store.roster.invites.push({ invite_id: 'i' + store.roster.invites.length, name, part, email, method, expires: '', used: false, locked: false })
          return { invite_id: 'i1', code: 'KQ7M-2XPA', link: 'https://ch.example/j/i1#tok', expires: '', mailto: 'mailto:' + email }
        },
        conductor_revoke: ({ member }) => {
          const m = store.roster.members.find((x) => x.member_id === member)
          if (m) m.revoked = true
        },
        conductor_delete_invite: ({ invite }) => {
          store.roster.invites = store.roster.invites.filter((i) => i.invite_id !== invite)
        },
        conductor_set_folder: ({ choir, folder }) => {
          const c = store.conductor.choirs.find((x) => x.choir_id === choir)
          if (c) c.folder = folder
        },
        conductor_open_mail: ({ url }) => {
          store.mailOpened = url
        },
        // COND-23: the member register (the real one is files in the library).
        register_list: () => [...(store.register ?? [])].sort((a, b) => a.part.localeCompare(b.part) || a.name.localeCompare(b.name)),
        register_save: ({ person }) => {
          if (!person.name.trim()) throw 'register: a name is needed'
          const p = { ...person, name: person.name.trim(), part: ({ 'sopran 1': 'S1', 'alt 2': 'A2', 'tenor 1': 'T1', 'bas 2': 'B2' })[person.part.trim().toLowerCase()] ?? person.part.trim(), updated: 1 }
          if (!p.id) p.id = (Date.now().toString(16) + Math.random().toString(16).slice(2)).slice(0, 16).padEnd(16, '0')
          store.register = [...(store.register ?? []).filter((x) => x.id !== p.id), p]
          return p
        },
        // COND-23: a person in a window of their own. Recorded when a test
        // sets store.personWindows; otherwise "no windows here" (iPad), and
        // the register opens a card instead.
        register_open_window: ({ id, choir, title }) => {
          if (!store.personWindows) throw 'one window only on this device'
          store.personWindows.push({ id, choir, title })
        },
        register_close_window: () => {
          store.personWindowClosed = (store.personWindowClosed ?? 0) + 1
        },
        register_window_title: ({ title }) => {
          store.personWindowTitle = title
        },
        register_delete: ({ id }) => {
          store.register = (store.register ?? []).filter((x) => x.id !== id)
        },
        // COND-23: groups besides the parts (board, committees ...).
        register_groups: () => [...(store.groups ?? [])].sort((a, b) => a.choir.localeCompare(b.choir) || a.name.localeCompare(b.name)),
        register_save_group: ({ group }) => {
          if (!group.name.trim()) throw 'register: a group needs a name'
          const roles = []
          for (const r of group.roles.map((r) => r.trim())) if (r && !roles.some((x) => x.toLowerCase() === r.toLowerCase())) roles.push(r)
          const g = { ...group, name: group.name.trim(), roles, updated: 1 }
          if (!g.id) g.id = ('9' + Date.now().toString(16) + Math.random().toString(16).slice(2)).slice(0, 16).padEnd(16, '0')
          store.groups = [...(store.groups ?? []).filter((x) => x.id !== g.id), g]
          return g
        },
        register_delete_group: ({ id }) => {
          let n = 0
          store.register = (store.register ?? []).map((p) => {
            if (!(p.groups ?? []).some((m) => m.group === id)) return p
            n++
            return { ...p, groups: p.groups.filter((m) => m.group !== id) }
          })
          store.groups = (store.groups ?? []).filter((g) => g.id !== id)
          return n
        },
        register_add_suggested_groups: ({ choir, lang }) => {
          const sugg = lang === 'sv'
            ? [['Styrelse', ['Ordförande', 'Vice ordförande', 'Sekreterare', 'Kassör', 'Suppleant']], ['Festkommitté', ['Sammankallande']], ['Valberedning', ['Sammankallande']]]
            : [['Board', ['Chairman', 'Vice chairman', 'Secretary', 'Treasurer', 'Deputy']], ['Party committee', ['Convener']], ['Nominating committee', ['Convener']]]
          const out = []
          for (const [name, roles] of sugg) {
            if ((store.groups ?? []).some((g) => g.choir === choir && g.name.toLowerCase() === name.toLowerCase())) continue
            const g = { id: ('8' + out.length).padEnd(16, '0'), choir, name, roles, updated: 1 }
            store.groups = [...(store.groups ?? []), g]
            out.push(g)
          }
          return out
        },
        register_import: ({ choir }) => {
          if (store.importError) throw store.importError
          const add = store.importRegister ?? []
          for (const [i, p] of add.entries()) store.register = [...(store.register ?? []), { id: 'a'.repeat(15) + i, choir, part: '', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', updated: 1, ...p }]
          return { added: add.length, duplicates: 1, nameless: 0, unknown: ['Skostorlek'] }
        },
        register_export: ({ choir, lang }) => {
          store.exported = { choir, lang }
          return lang === 'sv' ? '/Users/h/Medlemmar.csv' : '/Users/h/Members.csv'
        },
        register_template: ({ lang }) => {
          store.template = lang
          return lang === 'sv' ? '/Users/h/Medlemsmall.xlsx' : '/Users/h/Member template.xlsx'
        },
        register_from_app: ({ choir }) => {
          const reg = store.register ?? []
          const add = (store.roster?.members ?? []).filter((m) => !m.revoked && !reg.some((p) => p.choir === choir && p.member_id === m.member_id))
          store.register = [...reg, ...add.map((m, i) => ({ id: 'f'.repeat(15) + i, choir, name: m.name, part: m.part, phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: m.member_id, updated: 1 }))]
          return { added: add.length, linked: 0 }
        },
        register_mailto: ({ ids }) => {
          const to = (store.register ?? []).filter((p) => ids.includes(p.id) && p.email).map((p) => p.email)
          return to.length ? 'mailto:?bcc=' + encodeURIComponent(to.join(',')) : ''
        },
        conductor_publish: ({ setlist, choir }) => {
          if (store.planEndedServer) throw 'Your conductor plan has ended. Renew it to publish sets and invite members. (402)'
          const sl = store.setlists.find((s) => s.id === setlist)
          const prev = (store.published ?? {})[setlist] ?? 0
          store.published = { ...(store.published ?? {}), [setlist]: prev + 1 }
          sl.origin = { choir_id: choir, choir_name: store.conductor.choirs.find((c) => c.choir_id === choir).name, conductor_name: store.conductor.name, set_id: setlist, version: prev + 1 }
          return { set_id: setlist, version: prev + 1, uploaded: true, folder_file: null }
        },
        // Import: the file name (without extension) becomes a library score.
        import_bytes: (_body, opts) => {
          // DATA-04: the device is full.
          if (store.noRoom) throw store.noRoom
          const name = decodeURIComponent(opts?.headers?.['x-name'] ?? 'Imported').replace(/\.[^.]+$/, '')
          const file = '1:' + name
          window.__addScore({ file, title: name, playable: false, pdf: true, user: true })
          return [file]
        },
        list_scores: () => {
          const pos = (id) => {
            const i = store.scoreOrder.indexOf(id)
            return i < 0 ? 1e9 : i
          }
          return scores
            .map((s) => ({ ...s, title: store.metadata[s.file]?.title || s.title }))
            .sort((a, b) => pos(a.file) - pos(b.file)) // unlisted keep the fixture order
        },
        library_data: () => {
          const pos = (id) => {
            const i = store.setlistOrder.indexOf(id)
            return i < 0 ? 1e9 : i
          }
          const setlists = store.setlists.map((s, i) => [s, i]).sort((a, b) => pos(a[0].id) - pos(b[0].id) || a[1] - b[1]).map((x) => x[0])
          return { metadata: store.metadata, setlists, home: store.home, hints: store.hints }
        },
        // LIB-12 scan to PDF: tests set store.scanAvailable and store.scanResult
        // ('ok' adds a PDF-only score, 'cancel' adds nothing, else an error).
        scan_available: () => !!store.scanAvailable,
        scan_document: ({ name }) => {
          store.scans = [...(store.scans ?? []), name]
          const r = store.scanResult ?? 'ok'
          if (r === 'cancel') return null
          if (r !== 'ok') throw r
          const file = '1:' + name
          scores.push({ file, title: name, playable: false, pdf: true, user: true })
          // Like the backend: announce the new score (App opens it).
          setTimeout(() => window.__emit('library-changed', [file]), 0)
          return file
        },
        pdf_url_of: ({ file }) => (scores.find((s) => s.file === file)?.pdf ? '0/x.pdf' : null),
        read_title_page: ({ png }) => {
          store.ocrBytes = png.length
          store.ocrPng = png
          return { title: 'Vårvindar friska', subtitle: 'för blandad kör', composer: 'Svensk folkmelodi', arranger: 'Hugo Alfvén', lyricist: 'Julia Nyberg', choir: 'SATB' }
        },
        pair_suggestions: () => (store.pairs ?? []).filter((p) => !(store.dismissed ?? []).includes(p.join('|'))),
        combine_scores: ({ score, pdf, dismiss }) => {
          if (dismiss) {
            store.dismissed = [...(store.dismissed ?? []), score + '|' + pdf]
            return
          }
          const s = scores.find((x) => x.file === score)
          const i = scores.findIndex((x) => x.file === pdf)
          if (!s || i < 0) throw 'not found'
          s.pdf = true
          scores.splice(i, 1)
          store.pairs = (store.pairs ?? []).filter((p) => p[1] !== pdf)
          store.combined = [score, pdf]
        },
        mark_hint_seen: ({ id }) => {
          if (!store.hints.includes(id)) store.hints.push(id)
        },
        // Tauri events: listen registers a callback; __emit fires it.
        'plugin:event|listen': ({ event, handler }) => {
          ;(window.__listeners[event] ??= []).push(handler)
          return handler
        },
        // The page's own emit (COND-18: a menu shortcut on Windows).
        'plugin:event|emit': ({ event, payload }) => {
          store.emitted = [...(store.emitted ?? []), event]
          window.__emit(event, payload)
        },
        // LIB-10: on-device note reading (the harness drives the events).
        convert_status: () => [true, []],
        // NFR-03 device self-test: off unless a test sets __perfSelftest.
        perf_selftest: () => (window.__perfSelftest ? 1234 : null),
        perf_mark: ({ name, ms }) => {
          store.perf = [...(store.perf ?? []), [name, ms]]
          return { name, ms, memory_mb: 0 }
        },
        convert_score: ({ file }) => {
          store.converts = [...(store.converts ?? []), file]
        },
        // LIB-13: staves as recognised (a test sets window.__staves), and the
        // layout chosen per score.
        staff_layout: ({ file }) => {
          const saved = (store.staffLayouts ?? {})[file]
          const staves = window.__staves ?? [{ clef: 'G', clef_octave: 0 }, { clef: 'G', clef_octave: 0 }]
          // LIB-14: systems as a test sets them (window.__systems: first bars).
          const firsts = window.__systems ?? [0]
          const systems = firsts.map((f, i) => ({ first_measure: f, measures: (firsts[i + 1] ?? f + 4) - f, clefs: staves }))
          const choices = (store.arrangements ?? {})[file] ?? []
          const per = []
          let carry = null
          systems.forEach((_, i) => {
            const from = choices.find((c) => c.system === i && !c.only)
            if (from) carry = from.roles
            const only = choices.find((c) => c.system === i && c.only)
            per.push(only ? only.roles : (carry ?? saved?.roles))
          })
          return { staves, roles: saved?.roles ?? null, preset: saved?.preset ?? null, systems, choices, per_system: saved ? per : [], editable: !window.__arrangementReceived }
        },
        set_arrangement: ({ file, choices }) => {
          store.arrangements = { ...(store.arrangements ?? {}), [file]: choices }
        },
        set_staff_layout: ({ file, preset, roles }) => {
          store.staffLayouts = { ...(store.staffLayouts ?? {}), [file]: { preset, roles } }
        },
        forget_hints: ({ ids }) => {
          store.hints = store.hints.filter((h) => !ids.includes(h))
        },
        // SET-03/04: instructions, part hints, member, received set, practice.
        score_instructions: ({ id, set }) => {
          // COND-02: like the backend, ChoirBird hides unverified conductor content.
          const sl = set ? store.setlists.find((s) => s.id === set) : null
          const setOk = !!sl && (edition() === 'conductor' || !!sl.origin)
          const vis = setOk || visible(id)
          const own = sl?.score_instructions?.[id] ?? (store.instructions ?? {})[id]
          const ins = vis ? (own ?? { text: '', parts: [] }) : { text: '', parts: [] }
          // COND-01: the set's notes for this score plus whole-set notes.
          const notes = setOk ? (sl.rehearsal ?? []).filter((n) => !n.score || n.score === id).sort((a, b) => b.date.localeCompare(a.date)) : []
          const member = store.member ?? ''
          const hint = ins.parts.find((h) => member && h.who.toLowerCase() === member.toLowerCase())
          const practice = ((store.practice ?? {})[id] ?? []).map((part) => ({ part, url: `practice/x/${part}.m4a` }))
          return { text: ins.text, parts: ins.parts, member, member_part: hint ? hint.part : null, practice, notes }
        },
        set_instructions: ({ id, set, instructions }) => {
          if (edition() !== 'conductor') throw 'instructions are written in ConductorBird'
          const v = { text: instructions.text, parts: instructions.parts.filter((h) => h.who.trim() && h.part.trim()) }
          const sl = set ? store.setlists.find((s) => s.id === set) : null
          if (sl) {
            sl.score_instructions = { ...(sl.score_instructions ?? {}), [id]: v }
            return
          }
          store.instructions = { ...(store.instructions ?? {}), [id]: v }
        },
        set_member: ({ name }) => {
          store.member = name.trim()
        },
        take_received_set: () => {
          const r = store.receivedSet ?? null
          store.receivedSet = null
          return r
        },
        set_home_view: ({ view }) => {
          store.home = view
        },
        set_order: ({ kind, ids }) => {
          if (kind === 'scores') store.scoreOrder = ids
          else store.setlistOrder = ids
        },
        set_metadata: ({ id, metadata }) => {
          store.metadata[id] = metadata
        },
        search_scores: ({ query }) => {
          const q = query.toLowerCase()
          return scores
            .filter((s) => {
              const m = store.metadata[s.file]
              return [s.title, m?.composer, ...(m?.tags ?? [])].some((x) => x && x.toLowerCase().includes(q))
            })
            .map((s) => s.file)
        },
        save_setlist: ({ setlist, name }) => {
          if (setlist) {
            // COND-02: ChoirBird keeps the stored conductor content.
            if (edition() !== 'conductor') {
              const old = store.setlists.find((s) => s.id === setlist.id) ?? {}
              setlist = { ...setlist, instructions: old.instructions, rehearsal: old.rehearsal, origin: old.origin }
            }
            store.setlists = store.setlists.map((s) => (s.id === setlist.id ? setlist : s))
            return setlist.id
          }
          const id = 'sl' + (store.setlists.length + 1)
          store.setlists.push({ id, name, items: [] })
          return id
        },
        delete_setlist: ({ id, deleteScores }) => {
          const own = deleteScores ? handlers.setlist_own_scores({ id }).map((s) => s.file) : []
          store.setlists = store.setlists.filter((s) => s.id !== id)
          for (const f of own) window.__removeScore(f, true)
          store.deletedScores = [...(store.deletedScores ?? []), ...own]
        },
        rename_setlist: ({ id, name }) => {
          const sl = store.setlists.find((s) => s.id === id)
          if (!sl || !name.trim()) throw 'the setlist needs a name'
          sl.name = name.trim()
        },
        setlist_own_scores: ({ id }) => {
          const ids = (s) => s.items.filter((i) => i.kind === 'score').map((i) => i.score)
          const sl = store.setlists.find((s) => s.id === id)
          if (!sl) return []
          const elsewhere = new Set(store.setlists.filter((s) => s.id !== id).flatMap(ids))
          return [...new Set(ids(sl))]
            .filter((f) => f.startsWith('1:') && !elsewhere.has(f))
            .map((f) => scores.find((s) => s.file === f))
            .filter(Boolean)
            .map((s) => ({ file: s.file, title: store.metadata[s.file]?.title || s.title }))
        },
        score_settings: ({ id }) => store.settings[id] ?? defSettings(),
        save_score_settings: ({ id, settings }) => {
          // As the backend: the instruments have their own commands.
          const old = store.settings[id]
          store.settings[id] = old ? { ...settings, programs: old.programs, voice_set: old.voice_set } : settings
        },
        instruments: () => Array.from({ length: 128 }, (_, p) => [p, ['Acoustic Grand Piano', 'Bright Acoustic Piano'][p] ?? (p === 19 ? 'Church Organ' : p === 52 ? 'Choir Aahs' : p === 42 ? 'Cello' : `GM ${p}`)]),
        voice_sets: () => ({
          sets: [
            { id: 'classic', name_sv: 'Klassisk', name_en: 'Classic (distinct colours)', choir: '', roles: {} },
            { id: 'choir-aahs', name_sv: 'Kör (aah)', name_en: 'Choir aahs', choir: '', roles: { tenor: [52], bass: [52] } },
            { id: 'organ', name_sv: 'Orgel', name_en: 'Organ', choir: '', roles: { tenor: [19], bass: [20] } },
            ...(store.ownSets ?? []),
          ],
          defaults: { mixed: 'classic', male: store.defaultMale ?? 'classic', female: 'classic' },
        }),
        apply_voice_set: ({ id, file, defaultFor }) => {
          if (defaultFor === 'male') store.defaultMale = id
          if (file) {
            const s = (store.settings[file] ??= defSettings())
            s.voice_set = id
            s.programs = []
          }
        },
        save_voice_set: ({ set }) => {
          const id = 'own-' + ((store.ownSets ?? []).length + 1)
          store.ownSets = [...(store.ownSets ?? []), { ...set, id }]
          return id
        },
        remove_voice_set: ({ id }) => {
          store.ownSets = (store.ownSets ?? []).filter((v) => v.id !== id)
        },
        set_instrument: ({ file, index, program }) => {
          const s = (store.settings[file] ??= defSettings())
          s.programs = s.programs ?? []
          s.programs[index] = program
          store.instrumentCalls = [...(store.instrumentCalls ?? []), [file, index, program]]
          return program ?? { 'choir-aahs': 52, organ: 19 }[s.voice_set] ?? [56, 60, 42, 70][index]
        },
        open_score: ({ file, transpose }) => ({
          title: file.split(':')[1],
          musicxml: file === '1:Mine' || (file === '1:Imported' && !store.convertedFiles?.includes(file)) ? '' : xml,
          channels:
            file === '1:Imported' && !store.convertedFiles?.includes(file)
              ? []
              : file === '1:Mine'
              ? store.track
                ? [{ label: 'Backing track', role: 'Track', program: 0, instrument: 'M4A', pan: 0 }]
                : []
              : window.__marketing
              ? // Marketing screenshots (shots.js): Lacrymosa as it really is.
                (localStorage.getItem('cantor.lang') === 'sv'
                  ? ['Sopran', 'Alt', 'Tenor', 'Bas', 'Piano']
                  : ['Soprano', 'Alto', 'Tenor', 'Bass', 'Piano']
                ).map((label, i) => ({
                  label,
                  role: ['Soprano', 'Alto', 'Tenor', 'Bass', 'Piano'][i],
                  program: i < 4 ? 52 : 0,
                  instrument: i < 4 ? 'Choir Aahs' : 'Acoustic Grand Piano',
                  pan: [-0.3, -0.1, 0.1, 0.3, 0][i],
                }))
              : [
                  { label: 'Tenor 1', role: 'Tenor', program: 56, instrument: 'Trumpet', pan: -0.4 },
                  { label: 'Tenor 2', role: 'Tenor', program: 60, instrument: 'French Horn', pan: -0.1 },
                  { label: 'Bas 1', role: 'Bass', program: 42, instrument: 'Cello', pan: 0.1 },
                  { label: 'Bas 2', role: 'Bass', program: 70, instrument: 'Bassoon', pan: 0.4 },
                ].map((c, i) => {
                  // Same order as the backend: own choice, else the score's voice set.
                  const s = store.settings[file]
                  const own = s?.programs?.[i]
                  const set = s?.voice_set === 'choir-aahs' ? 52 : s?.voice_set === 'organ' ? 19 : null
                  const p = own ?? set ?? c.program
                  return { ...c, program: p, default_program: set ?? c.program, instrument: p === 52 ? 'Choir Aahs' : p === 19 ? 'Church Organ' : c.instrument }
                }),
          measures: boxes.map((_, i) => [i * 2, i]),
          duration: boxes.length * 2,
          choir: 'auto',
          voice_choir: 'male',
          sample_rate: 48000,
          pdf_url: file === '1:Christmas' ? null : '0/score.pdf',
          measure_boxes: file === '1:Lacrymosa' || file === '0:Demo' ? boxes : null,
          track: store.track && file === '1:Mine' ? { offset_sec: store.track.offset_sec, markers: store.track.markers, duration_sec: 30, anchors: store.track.anchors ?? [], apple: store.track.apple ?? null } : null,
          // PERF-04: a song that came with a set and waits for the singer's yes.
          offered_song: !store.track && file === '1:Mine' && store.appleMusic ? (store.offeredSong ?? null) : null,
          _transpose: transpose,
        }),
        status: () => {
          // PERF-04: markers fire as the mock clock passes them.
          if (playing) pos += 0.25
          const turns = []
          const t = store.track
          if (t && playing) {
            for (const [at, pg] of t.markers) if (!t.fired.has(at) && pos + t.offset_sec >= at) {
              t.fired.add(at)
              turns.push(pg)
            }
          }
          return { playing, position: pos, duration: 60, tempo: 1, track_position: t ? pos + t.offset_sec : null, turns }
        },
        attach_track: () => {
          store.track = { offset_sec: 0, markers: [], duration_sec: 30, fired: new Set() }
        },
        remove_track: () => {
          store.track = null
        },
        // PERF-04: Apple Music (the harness turns it on with store.appleMusic).
        apple_music_available: () => !!store.appleMusic,
        // 'search': the Mac, which has no system picker.
        apple_music_mode: () => (store.appleMusic === 'search' ? 'search' : store.appleMusic ? 'picker' : null),
        apple_music_search: ({ term }) => {
          if (store.appleSetUp === false) throw 'apple-music-not-set-up'
          if (/nothing/i.test(term)) return []
          return [
            { store_id: '1440818588', title: 'Uptown Funk', artist: 'Mark Ronson', album: 'Uptown Special', duration_sec: 270 },
            { store_id: '1440818999', title: 'Uptown Funk (Live)', artist: 'Mark Ronson', album: 'Live', duration_sec: 301 },
          ]
        },
        apple_music_choose: ({ song }) => {
          if (store.appleCanPlay === false) throw 'apple-music-cannot-play'
          store.track = { offset_sec: 0, markers: [], anchors: [], duration_sec: song.duration_sec, fired: new Set(), apple: song }
        },
        apple_music_pick: () => {
          if (store.appleMusic === 'denied') throw 'apple-music-denied'
          const apple = { store_id: '1440818588', title: 'Uptown Funk', artist: 'Mark Ronson', duration_sec: 270 }
          store.track = { offset_sec: 0, markers: [], anchors: [], duration_sec: 270, fired: new Set(), apple }
          return apple
        },
        apple_music_accept: ({ useIt }) => {
          const song = store.offeredSong
          if (!song) return
          if (useIt && store.appleMusic === 'denied') throw 'apple-music-denied'
          if (useIt) store.track = { offset_sec: 0.35, markers: [], anchors: [], duration_sec: song.duration_sec, fired: new Set(), apple: song }
          store.offeredSong = null
        },
        apple_music_remove: () => {
          store.track = null
        },
        // PERF-04: the bars after a known one, two seconds apart (or no
        // beat heard, when the test says so).
        find_track_bars: ({ visit, trackSec }) => {
          if (store.noBeat) throw 'no-beat'
          const anchors = []
          for (let v = visit; v < 8; v++) anchors.push([v, trackSec + (v - visit) * 2])
          return { anchors, confidence: 5 }
        },
        // PERF-04: the recording alone, and a guess at its start.
        set_parts_silent: ({ on }) => {
          store.partsSilent = on
        },
        find_track_start: () => {
          if (store.noSound) throw 'no-sound'
          return 1.7
        },
        score_first_note: () => 0,
        // Two seconds a bar, as `measures` above: 120 beats a minute in 4/4.
        score_bars: () => ({ bpm: 120, starts: boxes.map((_, i) => i * 2) }),
        track_tempo_marks: ({ startSec, bpm }) => {
          const late = Math.floor((boxes.length * 3) / 4)
          if (!(bpm > 0) || boxes.length < 8) throw 'no-tempo'
          return [[0, startSec], [late, startSec + (late * 2 * 120) / bpm]]
        },
        set_track_info: ({ offsetSec, markers, anchors }) => {
          store.track = { ...store.track, offset_sec: offsetSec, markers, anchors: anchors ?? store.track.anchors ?? [], fired: new Set() }
        },
        play: () => {
          playing = true
        },
        pause: () => {
          playing = false
        },
        seek: ({ seconds }) => {
          pos = seconds
        },
        backup_library: () => {
          // Android: "" when the save screen was cancelled.
          if (store.cancelSave) return ''
          store.backups = (store.backups ?? 0) + 1
          return 'ChoirBird 2026-11-22.cantorbackup'
        },
        pending_backups: () => store.pending ?? [],
        restore_pending: ({ name, discard }) => {
          store.pending = (store.pending ?? []).filter((n) => n !== name)
          store.restored = discard ? store.restored : name
          return discard ? 0 : 7
        },
        export_item: ({ kind, id }) => {
          store.exports = [...(store.exports ?? []), [kind, id]]
          return kind === 'setlist' ? 'Vårkonsert.cantorset' : kind === '4ss' ? 'Vårkonsert.4ss' : 'x.' + kind
        },
        note_lyric: (a) => {
          store.lyrics = [...(store.lyrics ?? []), a]
        },
        correct_note: (a) => {
          store.corrections = [...(store.corrections ?? []), a]
          store.undone = []
        },
        // COND-22: undo/redo pop the corrections the mock recorded.
        note_undo: ({ redo }) => {
          const from = redo ? (store.undone ?? []) : (store.corrections ?? [])
          if (!from.length) return false
          const c = from.pop()
          if (redo) store.corrections.push(c)
          else store.undone = [...(store.undone ?? []), c]
          return true
        },
        note_original: () => {
          store.restored = (store.restored ?? 0) + 1
          return true
        },
        bar_check: () => store.barIssues ?? [],
        bar_doubts: () => store.barDoubts ?? [],
        bar_checked: ({ measure }) => {
          const before = (store.barDoubts ?? []).length
          store.barDoubts = (store.barDoubts ?? []).filter((b) => b.measure !== measure)
          return store.barDoubts.length < before
        },
        conductor_notes_changed: ({ setlist }) => (store.notesChanged ?? {})[setlist] ?? [],
        conductor_menu: ({ enabled }) => {
          store.menu = enabled
        },
        sync_folder_name: () => store.syncFolder ?? null,
        choose_sync_folder: () => {
          // COND-19: the picked folder is a choir's shared folder.
          if (store.pickSyncOverlap) throw 'folder-overlap:choir:' + store.pickSyncOverlap
          store.syncFolder = 'ChoirBird (iCloud)'
          return store.syncFolder
        },
        forget_sync_folder: () => {
          store.syncFolder = null
        },
        sync_now: () => {
          store.syncs = (store.syncs ?? 0) + 1
          return { folder: store.syncFolder ?? null, sent: store.syncFolder ? 2 : 0, received: store.syncFolder ? 1 : 0, changed: 0, pending: 0 }
        },
        pitch_pipe: ({ channel }) => {
          store.pipe.push(channel ?? 'all')
        },
        annotations_open: () => {
          store.ann = store.ann ?? { version: 1, layers: [{ name: 'Default', visible: true }], items: [], next_id: 1 }
          return store.ann
        },
        annotations_edit: ({ action, command }) => {
          const d = store.ann
          if (action === 'apply') {
            if (command.op === 'Add') d.items.push({ id: d.next_id++, layer: command.layer, anchor: command.anchor, item: command.item })
            if (command.op === 'AddLayer') d.layers.push({ name: command.name, visible: true })
            if (command.op === 'SetLayerVisible') d.layers[command.layer].visible = command.visible
            if (command.op === 'Erase') d.items = d.items.filter((a) => !('Ink' in a.item))
            if (command.op === 'RemoveMany') {
              d._removed = d._removed ?? []
              d._removed.push(d.items.filter((a) => command.ids.includes(a.id)))
              d.items = d.items.filter((a) => !command.ids.includes(a.id))
            }
          } else if (action === 'undo') {
            if (d._removed?.length) d.items.push(...d._removed.pop())
            else d.items.pop()
          }
          return JSON.parse(JSON.stringify(d))
        },
      }
      window.__TAURI_INTERNALS__ = {
        invoke: async (cmd, args, opts) => {
          calls.push([cmd, args])
          const h = handlers[cmd]
          return h ? JSON.parse(JSON.stringify(h(args ?? {}, opts) ?? null)) : null
        },
        transformCallback: (cb) => {
          const id = Math.random()
          window['_' + id] = cb
          return id
        },
        unregisterCallback: () => {},
        convertFileSrc: (p) => p,
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      }
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} }
    },
    { xml, boxes },
  )
  // Force the non-WebKit URL branch in scoreFileUrl (served by the route above).
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mozilla/5.0 (Linux) Harness' })
  })

}
