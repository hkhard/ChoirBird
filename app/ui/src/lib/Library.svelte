<script module lang="ts">
  /** Where the library list was scrolled. Module scope: the Library is
   * unmounted while a score is open, and coming back puts the list where
   * it was (not at the top). Not kept across launches. */
  let savedScroll = 0
  /** LIB-11: the open list (Lists layout, lists column) and where each
   * column was scrolled, kept the same way while a score is open. */
  let savedDrill: string | null = null
  const savedPanes: Record<string, number> = {}
</script>

<script lang="ts">
  // Library screen: all scores with search (LIB-04), metadata (LIB-03),
  // setlists (SET-01, incl. ones imported from forScore, LIB-08), import and
  // remove (LIB-01/02), About (NFR-09).
  import { onMount } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import * as nudge from './backupNudge'
  import { api, type HomeGroup, type Metadata, type ScoreEntry, type Setlist } from './api'
  import Appearance from './Appearance.svelte'
  import MetaEditor from './MetaEditor.svelte'
  import AddScores from './AddScores.svelte'
  import ConductorRow from './ConductorRow.svelte'
  import { onConductor, conductorMenu, type ConductorAction } from './conductor.svelte'
  import About from './About.svelte'
  import { t, pickerAccept, android as androidApp, desktop } from './i18n.svelte'
  import { choirError } from './choirError'
  import { ask, choose, confirmBox, primeKeyboard } from './prompts.svelte'
  import { offerUpdate } from './update.svelte'
  import { sortable } from './reorder'
  import Instructions from './Instructions.svelte'
  import RehearsalNotes from './RehearsalNotes.svelte'
  import Choir from './Choir.svelte'
  import SyncProgress from './SyncProgress.svelte'
  import ConductorSettings from './ConductorSettings.svelte'
  import Members from './Members.svelte'
  import { isConductor, conductorContentVisible, appName, appMark } from './edition.svelte'
  import { isNoRoom, roomText } from './roomError'
  import Help from './Help.svelte'
  import Tour from './Tour.svelte'
  import { tourSteps, i18n } from './i18n.svelte'
  import { helpCtx } from './helpCtx'

  interface Props {
    scores: ScoreEntry[]
    notice: string
    error: string
    loading: string
    /** Open a score; with a setlist, its position for next/previous. */
    onopen: (s: ScoreEntry, set?: { list: Setlist; index: number }) => void
    onrefresh: () => Promise<void>
  }
  let { scores, notice = $bindable(), error, loading, onopen: openScore, onrefresh }: Props = $props()
  /** Open a score, remembering where the list was (the list is unmounted
   * while reading and may report scroll 0 on the way out). */
  const onopen: Props['onopen'] = (s, set) => {
    if (scrollerEl) savedScroll = scrollerEl.scrollTop
    for (const [k, el] of [['songs', songsEl], ['lists', listsEl], ['content', contentEl]] as const) if (el) savedPanes[k] = el.scrollTop
    leaving = true
    openScore(s, set)
  }
  let leaving = false

  // Getting started: how to add scores, and the bundled demo (Lacrymosa).
  // Shown until "Do not show again" (here or in the reader's intro hint);
  // About > "Show Getting started" brings it back. Bundled demo scores are
  // never listed with the user's own scores: only this card opens them.
  let hints: string[] = $state([])
  let gettingStarted = $derived(!hints.includes('reader'))
  let demo = $derived(scores.find((s) => !s.user && /lacrymosa/i.test(s.title)))
  let own = $derived(scores.filter((s) => s.user))
  let welcomeNever = $state(false)
  async function closeWelcome() {
    if (!welcomeNever) return
    hints = [...hints, 'reader']
    await api.markHintSeen('reader').catch(() => {})
  }
  let metadata: Record<string, Metadata> = $state({})
  let setlists: Setlist[] = $state([])
  /** COND-23: the setlists under a heading per choir they belong to (the
   * choir they were sent to, or came from); those of no choir last. No
   * headings while no setlist belongs to a choir. */
  const setGroups = $derived.by(() => {
    if (!setlists.some((s) => s.origin?.choir_name)) return [{ key: '', label: '', lists: setlists }]
    const m = new Map<string, Setlist[]>()
    for (const s of setlists) {
      const k = s.origin?.choir_name ?? ''
      m.set(k, [...(m.get(k) ?? []), s])
    }
    return [...m.entries()]
      .sort(([a], [b]) => Number(a === '') - Number(b === '') || a.localeCompare(b, i18n.lang))
      .map(([key, lists]) => ({ key, label: key || t(isConductor() ? 'set.noChoirGroup' : 'set.ownGroup'), lists }))
  })
  // LIB-04: the start view is a grouping (setlists by default, or genre,
  // tags, composer ...) and a selected tab ('' = all scores). Saved in the
  // library store, so it is restored on start and synced between devices.
  let group: HomeGroup = $state('setlists')
  /** '' = all scores; a setlist id (group 'setlists') or a group value. */
  let tab = $state(localStorage.getItem('cantor.tab') ?? '')
  let homeLoaded = false
  const GROUPS: HomeGroup[] = ['setlists', 'genre', 'tags', 'composer', 'arranger', 'rating', 'difficulty']
  /** Marker tab for scores without a value in the current grouping. */
  const NONE = '\u0000none'

  /** The values of `s` in grouping `g` (several for tags). */
  function valuesOf(s: ScoreEntry, g: HomeGroup): string[] {
    const m = metadata[s.file]
    switch (g) {
      case 'genre':
        return m?.genre?.trim() ? [m.genre.trim()] : []
      case 'tags':
        return (m?.tags ?? []).map((x) => x.trim()).filter(Boolean)
      case 'composer':
        return m?.composer?.trim() ? [m.composer.trim()] : []
      case 'arranger':
        return m?.arranger?.trim() ? [m.arranger.trim()] : []
      case 'rating':
        return m?.rating ? ['★'.repeat(m.rating)] : []
      case 'difficulty':
        return m?.difficulty ? ['●'.repeat(m.difficulty)] : []
      default:
        return []
    }
  }

  /** Tabs for the current non-setlist grouping: each value with its count. */
  let groupTabs = $derived.by(() => {
    if (group === 'setlists') return [] as { value: string; label: string; n: number }[]
    const counts = new Map<string, number>()
    let none = 0
    for (const s of scores) {
      const v = valuesOf(s, group)
      if (!v.length) none++
      for (const x of new Set(v)) counts.set(x, (counts.get(x) ?? 0) + 1)
    }
    const ordered = [...counts.entries()].sort((a, b) =>
      group === 'rating' || group === 'difficulty' ? b[0].length - a[0].length : a[0].localeCompare(b[0], 'sv'),
    )
    const tabs = ordered.map(([value, n]) => ({ value, label: value, n }))
    if (none && tabs.length) tabs.push({ value: NONE, label: t('lib.groupNone'), n: none })
    return tabs
  })

  function setGroup(g: HomeGroup) {
    group = g
    tab = ''
  }

  // LIB-11: how the home screen is laid out (per device, kept in
  // localStorage). 'tabs': the chips above one list (as before). 'lists':
  // setlists as rows; the arrow opens one (drill-down). 'columns': scores
  // beside the setlists, drag a score onto a list to add it; in landscape
  // the open list's content is a third column. A phone has no room for
  // columns and shows 'lists' instead.
  type Layout = 'tabs' | 'lists' | 'columns'
  const LAYOUTS: Layout[] = ['tabs', 'lists', 'columns']
  let layoutPref: Layout = $state((LAYOUTS as string[]).includes(localStorage.getItem('cantor.layout') ?? '') ? (localStorage.getItem('cantor.layout') as Layout) : 'tabs')
  let vw = $state(window.innerWidth)
  let vh = $state(window.innerHeight)
  $effect(() => {
    const on = () => {
      vw = window.innerWidth
      vh = window.innerHeight
    }
    window.addEventListener('resize', on)
    return () => window.removeEventListener('resize', on)
  })
  let phoneSize = $derived(Math.min(vw, vh) < 600)
  let layout: Layout = $derived(phoneSize && layoutPref === 'columns' ? 'lists' : layoutPref)
  /** Three columns: landscape and wide enough for songs | lists | content. */
  let threeCols = $derived(layout === 'columns' && vw > vh && vw >= 1000)
  function setLayout(l: Layout) {
    layoutPref = l
    localStorage.setItem('cantor.layout', l)
    drill = null
  }
  /** Lists layout (and the lists column): the open entry. null = the index
   *  of lists; '' = all scores; else a setlist id. */
  let drill: string | null = $state(savedDrill)
  $effect(() => {
    savedDrill = drill
  })
  let drillList = $derived(drill ? (setlists.find((s) => s.id === drill) ?? null) : null)
  let query = $state('')
  let hits: Set<string> | null = $state(null)
  let editing: ScoreEntry | null = $state(null)
  let addTo: ScoreEntry | null = $state(null)
  // SET-01: the setlist whose "Add scores" picker is open.
  let addingTo: Setlist | null = $state(null)
  // COND-22: scores of the open setlist corrected since it was sent.
  let notesChanged: string[] = $state([])
  $effect(() => {
    const id = current?.id
    const v = current?.origin?.version
    notesChanged = []
    if (isConductor() && id && v !== undefined) {
      api.conductorNotesChanged(id).then((c) => (notesChanged = c ?? []), () => {})
    }
  })
  // COND-22: the rehearsal notes of the open setlist (to start a new one).
  let rehearsalRef: { add: () => void } | undefined = $state()
  let aboutOpen = $state(false)
  // COND-04..08: the choir dialog (join in ChoirBird, members in ConductorBird).
  // DATA-01 (Android): remind to keep a backup outside the app.
  let nudgeTick = $state(0)
  const ownScores = $derived(scores.filter((s) => s.user).length)
  const showNudge = $derived(nudgeTick >= 0 && androidApp && nudge.shouldNudge(nudge.load(), ownScores, Date.now()))
  let nudgeBusy = $state(false)
  let nudgeMsg = $state('')
  async function nudgeBackup() {
    nudgeBusy = true
    nudgeMsg = ''
    try {
      const name = await api.backupLibrary()
      if (name) {
        nudge.backedUp(ownScores)
        notice = t('backup.made', { name })
        nudgeTick++
      }
    } catch (e) {
      nudgeMsg = t('backup.failed', { e: String(e) })
    }
    nudgeBusy = false
  }
  let choirOpen = $state(false)
  /** COND-23: Conductor > Show Rehearsal Code opens the choir dialog at the big code. */
  let choirPresent = $state(false)
  /** COND-23: Conductor > Member Register. */
  let membersOpen = $state(false)
  /** COND-23: the register opens on its Members or its Groups view. */
  let membersView: 'members' | 'groups' = $state('members')
  let membersKey = $state(0)
  // HELP-01/02: the help, and the five-step introduction (once, on first run).
  let helpOpen = $state(false)
  let tourOpen = $state(false)
  let tourChecked = false
  function startTour() {
    helpOpen = false
    tourOpen = true
  }
  async function endTour() {
    tourOpen = false
    if (!hints.includes('tour')) hints = [...hints, 'tour']
    await api.markHintSeen('tour').catch(() => {})
  }
  // COND-12: ConductorBird's Settings window (also Cmd/Ctrl + comma).
  let settingsPane: 'general' | 'account' | 'choirs' | 'code' | null = $state(null)
  // The choir dialog reloads after Settings closes (a new choir, a connection).
  let settingsSeen = $state(0)
  function settingsKey(e: KeyboardEvent) {
    if (isConductor() && e.key === ',' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      settingsPane = settingsPane ?? 'general'
    }
  }
  // COND-05: an invite opened from the join page (choirbird://join?…).
  let choirLink = $state('')

  // COND-22: the Conductor menu and row, on the library and setlist pages.
  $effect(() => {
    const choir: ConductorAction[] = ['choir', 'members', 'groups', 'code', 'choirs', 'settings']
    conductorMenu(current ? ['publish', 'instructions', 'rehearsal', ...choir] : choir)
  })
  onConductor((a) => {
    const sl = current
    if (a === 'choir') choirOpen = true
    else if (a === 'members' || a === 'groups') {
      // A new register at that view, also when one is open.
      membersView = a === 'groups' ? 'groups' : 'members'
      membersKey++
      membersOpen = true
    }
    else if (a === 'code') {
      choirPresent = true
      choirOpen = true
    } else if (a === 'choirs') settingsPane = 'choirs'
    else if (a === 'settings') settingsPane = settingsPane ?? 'general'
    else if (!sl) notice = t('cond.openSetFirst')
    else if (a === 'publish') publishList(sl)
    else if (a === 'instructions') {
      setInsEdit = sl.instructions ?? ''
      queueMicrotask(() => document.querySelector<HTMLElement>('.setins textarea')?.focus())
    } else if (a === 'rehearsal') rehearsalRef?.add()
    else notice = t('cond.openScoreFirst')
  })
  // COND-16: conductorbird://signin?… opens Settings > Account and signs in.
  let signinLink = $state('')
  const openChoirLink = (l: string | null | undefined) => {
    if (!l) return
    if (l.startsWith('conductorbird://signin')) {
      signinLink = l
      settingsPane = null
      queueMicrotask(() => (settingsPane = 'account'))
      return
    }
    choirLink = l
    choirOpen = true
  }
  let importing = $state(false)
  let fileInput: HTMLInputElement | undefined = $state()

  // iOS home-screen style editing: a long press lifts a card and turns on
  // edit mode (cards wiggle, drags start at once); Done ends it.
  let editMode = $state(false)
  let scrollerEl: HTMLElement | undefined = $state()
  // Columns layout: the columns and each scrolling pane.
  let colsEl: HTMLElement | undefined = $state()
  let songsEl: HTMLElement | undefined = $state()
  let listsEl: HTMLElement | undefined = $state()
  let contentEl: HTMLElement | undefined = $state()
  // Back from a score in the Columns layout: each column where it was
  // (same hold as for the page below, the lists fill in asynchronously).
  function holdPane(key: string, el: HTMLElement | undefined) {
    if (!el) return
    const target = savedPanes[key] ?? 0
    if (target <= 0) return
    const t0 = performance.now()
    let on = true
    const stop = () => (on = false)
    el.addEventListener('pointerdown', stop, { once: true })
    el.addEventListener('touchstart', stop, { once: true, passive: true })
    el.addEventListener('wheel', stop, { once: true, passive: true })
    const step = () => {
      if (!on) return
      if (Math.abs(el.scrollTop - target) >= 2) el.scrollTop = target
      if (performance.now() - t0 < 1500) requestAnimationFrame(step)
    }
    step()
  }
  $effect(() => holdPane('songs', songsEl))
  $effect(() => holdPane('lists', listsEl))
  $effect(() => holdPane('content', contentEl))
  // Back from a score: scroll to where the list was. The list fills in and
  // changes height asynchronously (metadata, setlists, sync, Getting
  // started), and WebKit may clamp the position when it shrinks for a
  // moment, so hold the place for a short while (until the user touches
  // or scrolls it, or 1.5 s have passed), not only until it is reached.
  $effect(() => {
    const el = scrollerEl
    if (!el) return
    const target = savedScroll
    let restoring = target > 0
    const t0 = performance.now()
    let raf = 0
    const step = () => {
      if (!restoring) return
      if (Math.abs(el.scrollTop - target) >= 2) el.scrollTop = target
      if (performance.now() - t0 > 1500) restoring = false
      else raf = requestAnimationFrame(step)
    }
    step()
    const onScroll = () => {
      if (!restoring && !leaving) savedScroll = el.scrollTop
    }
    const userMoved = () => (restoring = false)
    el.addEventListener('scroll', onScroll, { passive: true })
    el.addEventListener('pointerdown', userMoved)
    el.addEventListener('touchstart', userMoved, { passive: true })
    el.addEventListener('wheel', userMoved, { passive: true })
    return () => {
      cancelAnimationFrame(raf)
      el.removeEventListener('scroll', onScroll)
      el.removeEventListener('pointerdown', userMoved)
      el.removeEventListener('touchstart', userMoved)
      el.removeEventListener('wheel', userMoved)
    }
  })
  let tabsEl: HTMLElement | undefined = $state()

  async function reorderScores(ids: string[]) {
    // Search results are a subset: keep the others in their places.
    await api.setOrder('scores', ids)
    await onrefresh()
  }

  /** One-tap sort in edit mode; the result becomes the manual order. */
  async function sortBy(key: 'title' | 'composer') {
    const k = (s: ScoreEntry) =>
      key === 'title' ? s.title.toLowerCase() : `${(metadata[s.file]?.composer ?? '').toLowerCase() || '\uffff'} ${s.title.toLowerCase()}`
    const ids = [...own].sort((a, b) => k(a).localeCompare(k(b), 'sv')).map((s) => s.file)
    await api.setOrder('scores', ids)
    await onrefresh()
  }

  async function reorderTabs(ids: string[]) {
    await api.setOrder('setlists', ids)
    await reload()
  }

  async function reorderItems(sl: Setlist, keys: string[]) {
    const old = [...sl.items]
    sl.items = keys.map((k) => old[Number(k)])
    await saveList(sl)
  }

  /** Drop a score on another one: a new list with both (iOS folder). */
  async function makeList(dragged: string, target: string) {
    const a = scores.find((x) => x.file === target)
    const b = scores.find((x) => x.file === dragged)
    if (!a || !b) return
    const name = (await ask(t('lib.setlistName'), t('lib.newListFrom', { a: a.title, b: b.title }))) ?? ''
    if (!name.trim()) return
    const id = await api.createSetlist(name.trim())
    await reload()
    const sl = setlists.find((x) => x.id === id)
    if (!sl) return
    sl.items.push({ kind: 'score', score: a.file, start_page: null }, { kind: 'score', score: b.file, start_page: null })
    await saveList(sl)
    notice = t('lib.listMade', { name: sl.name })
  }

  /** Drop a score on a setlist tab: add it to the end of that list. */
  async function dropOnTab(dragged: string, setlistId: string, at?: number) {
    const sl = setlists.find((x) => x.id === setlistId)
    const s = scores.find((x) => x.file === dragged)
    if (!sl || !s) return
    const item = { kind: 'score' as const, score: s.file, start_page: null }
    if (at === undefined || at >= sl.items.length) sl.items.push(item)
    else sl.items.splice(Math.max(0, at), 0, item)
    await saveList(sl)
    notice = t('lib.addedTo', { title: s.title, name: sl.name })
  }

  // LIB-11 Columns: dragging a score. Rows of lists and the open list's
  // items are measured once when the drag starts and again after the view
  // slides; per frame only rectangles are compared (no layout reads).
  let dragging = $state(false)
  /** Columns: the score whose ⋯ menu is open. */
  let rowMenu: string | null = $state(null)
  /** The ⋯ menu: focus its first item; Escape or a tap outside closes it. */
  function menuFocus(node: HTMLElement) {
    node.querySelector<HTMLElement>('[role=menuitem]')?.focus()
    const away = (e: PointerEvent) => {
      const t = e.target as Element
      if (!node.contains(t) && !t.closest('button.more')) rowMenu = null
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && (rowMenu = null)
    window.addEventListener('pointerdown', away, true)
    window.addEventListener('keydown', esc)
    return {
      destroy() {
        window.removeEventListener('pointerdown', away, true)
        window.removeEventListener('keydown', esc)
      },
    }
  }
  let hoverContent = $state(false)
  /** Where a drop into the open list would go: insert before item `at`. */
  let insertAt: number | null = $state(null)
  let hoverRow: { id: string; since: number; el: HTMLElement } | null = null
  let rowRects: { id: string; el: HTMLElement; r: DOMRect }[] = []
  let contentRect: DOMRect | null = null
  let itemMids: number[] = []
  let measureAfter = 0
  const OPEN_DWELL = 600 // ms over a list row before it opens beside
  function measureTargets() {
    rowRects = [...(listsEl?.querySelectorAll<HTMLElement>('.rows > li[data-drop]') ?? [])].map((el) => ({ id: el.dataset.drop!, el, r: el.getBoundingClientRect() }))
    const visible = threeCols || !!drillList
    contentRect = visible && drillList ? (contentEl?.getBoundingClientRect() ?? null) : null
    itemMids = [...(contentEl?.querySelectorAll<HTMLElement>('ol.setlist > li[data-sort-id]') ?? [])].map((li) => {
      const r = li.getBoundingClientRect()
      return r.top + r.height / 2
    })
  }
  function within(r: DOMRect, x: number, y: number) {
    return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
  }
  function setRowHover(el: HTMLElement | null) {
    if (hoverRow?.el === el) return
    hoverRow?.el.classList.remove('drop-over')
    el?.classList.add('drop-over')
    hoverRow = el ? { id: el.dataset.drop!, since: performance.now(), el } : null
  }
  function colHover(x: number, y: number, now: number) {
    if (!dragging) {
      dragging = true
      // The lift turns on edit mode, which shows the sort bar and moves the
      // columns down: measure once that has been laid out.
      measureAfter = now + 120
      measureTargets()
    }
    if (measureAfter && now >= measureAfter) {
      // The view finished sliding (or the list opened): measure again.
      measureAfter = 0
      measureTargets()
    }
    const row = rowRects.find((t) => within(t.r, x, y)) ?? null
    setRowHover(row?.el ?? null)
    if (row && hoverRow && row.id !== drill && now - hoverRow.since > OPEN_DWELL) {
      // Held over a list: open it beside (portrait: slide), keep dragging.
      drill = row.id
      measureAfter = now + 420
    }
    const inContent = !!contentRect && within(contentRect, x, y)
    hoverContent = inContent
    if (inContent) {
      let k = itemMids.findIndex((m) => y < m)
      if (k < 0) k = itemMids.length
      insertAt = k
    } else insertAt = null
  }
  function colDrop(dragged: string, x: number, y: number): boolean {
    colHover(x, y, performance.now())
    if (hoverContent && drillList) {
      dropOnTab(dragged, drillList.id, insertAt ?? undefined)
      return true
    }
    const row = rowRects.find((t) => within(t.r, x, y))
    if (row) {
      dropOnTab(dragged, row.id)
      return true
    }
    return false
  }
  function colEnd() {
    dragging = false
    hoverContent = false
    insertAt = null
    setRowHover(null)
    measureAfter = 0
  }

  // LIB-11 Columns (portrait): swipe right to go back to the scores, left
  // to reopen the last list. The row follows the finger (transform only,
  // one layout read when the swipe is recognised), then settles or snaps
  // back. Only a clearly sideways move counts, so vertical scrolling and
  // the long-press drag of a score are left alone.
  let rowEl: HTMLElement | undefined = $state()
  let lastDrill: string | null = null
  $effect(() => {
    if (drill) lastDrill = drill
  })
  function colSwipe(node: HTMLElement) {
    let s: { id: number; x: number; y: number; t: number; on: boolean; w: number; base: number; dir: number } | null = null
    const down = (e: PointerEvent) => {
      if (threeCols || dragging || !e.isPrimary || (e.target as Element).closest('input, textarea, select, .rowmenu')) return
      s = { id: e.pointerId, x: e.clientX, y: e.clientY, t: e.timeStamp, on: false, w: 0, base: 0, dir: 0 }
    }
    const move = (e: PointerEvent) => {
      if (!s || e.pointerId !== s.id || dragging) return
      const dx = e.clientX - s.x
      const dy = e.clientY - s.y
      if (!s.on) {
        if (Math.abs(dx) < 14 || Math.abs(dx) < Math.abs(dy) * 1.6) {
          if (Math.abs(dy) > 20) s = null // a scroll
          return
        }
        const shifted = !!drillList
        // Right goes back (only when shifted); left reopens (only when not).
        if ((dx > 0 && !shifted) || (dx < 0 && (shifted || !lastDrill || !setlists.some((x) => x.id === lastDrill)))) {
          s = null
          return
        }
        if (!shifted) drill = lastDrill // render the content before it slides in
        // How far the row slides: the songs column plus one gap.
        const songs = rowEl?.querySelector<HTMLElement>('.pane.songs')
        const lists = rowEl?.querySelector<HTMLElement>('.pane.lists')
        const w = songs && lists ? lists.offsetLeft - songs.offsetLeft : node.getBoundingClientRect().width / 2
        s.on = true
        s.w = w
        s.base = shifted ? -w : 0
        s.dir = dx > 0 ? 1 : -1
        if (rowEl) rowEl.style.transition = 'none'
      }
      const off = Math.max(-s.w, Math.min(0, s.base + dx))
      if (rowEl) rowEl.style.transform = `translateX(${off}px)`
      e.preventDefault()
    }
    const up = (e: PointerEvent) => {
      if (!s || e.pointerId !== s.id) return
      const g = s
      s = null
      if (!g.on || !rowEl) return
      const dx = e.clientX - g.x
      const fast = Math.abs(dx) / Math.max(1, e.timeStamp - g.t) > 0.5
      const done = e.type === 'pointerup' && (Math.abs(dx) > g.w / 3 || fast)
      // Hand the end position to the CSS class (same transition).
      rowEl.style.transition = ''
      rowEl.style.transform = ''
      if (g.dir > 0) {
        if (done) drill = null
      } else if (!done) drill = null
      // The click that ends a swipe opens nothing.
      const eat = (c: Event) => (c.stopPropagation(), c.preventDefault())
      node.addEventListener('click', eat, { capture: true, once: true })
      setTimeout(() => node.removeEventListener('click', eat, { capture: true }), 400)
    }
    node.addEventListener('pointerdown', down)
    window.addEventListener('pointermove', move, { passive: false })
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
    return {
      destroy() {
        node.removeEventListener('pointerdown', down)
        window.removeEventListener('pointermove', move)
        window.removeEventListener('pointerup', up)
        window.removeEventListener('pointercancel', up)
      },
    }
  }

  let pending: string[] = $state([])
  // LIB-05: suggestions to combine a MusicXML and a PDF of the same piece.
  let pairs: [string, string][] = $state([])
  async function combine(score: string, pdf: string, yes: boolean) {
    const name = byId.get(score)?.title ?? ''
    try {
      await api.combineScores(score, pdf, !yes)
      if (yes) notice = t('lib.combined', { title: name })
      await onrefresh()
    } catch (e) {
      notice = String(e)
    }
    pairs = await api.pairSuggestions().catch(() => [])
  }
  /** LIB-05: your own scores that are the other half of `s` (a PDF for
   * notes-only, notes for a PDF-only score), suggested pairs first. */
  function combinePartners(s: ScoreEntry): { file: string; title: string }[] {
    if (!s.user || s.playable === s.pdf) return []
    const other = scores.filter((x) => x.user && x.file !== s.file && x.playable === s.pdf && x.pdf === s.playable)
    const hinted = new Set(pairs.flat())
    return other
      .sort((a, b) => Number(hinted.has(b.file)) - Number(hinted.has(a.file)) || a.title.localeCompare(b.title))
      .map((x) => ({ file: x.file, title: x.title }))
  }
  // SET-03: editing the setlist's instructions; SET-04: a set just received.
  let setInsEdit: string | null = $state(null)
  let received = $state(false)
  /** COND-06: sign and send the setlist to a choir (ConductorBird). */
  async function publishList(sl: Setlist) {
    try {
      const info = await api.conductorInfo()
      if (!info.choirs.length) {
        notice = t('set.noChoir')
        choirOpen = true
        return
      }
      let i: number | null = 0
      if (info.choirs.length > 1) i = await choose(t('set.publishTo', { name: sl.name }), info.choirs.map((c) => ({ label: c.name })))
      if (i === null) return
      const c = info.choirs[i]
      const r = await api.conductorPublish(sl.id, c.choir_id)
      notice = t('set.published', { choir: c.name, v: r.version })
      await reload()
    } catch (e) {
      notice = choirError(e)
    }
  }
  async function saveSetInstructions(sl: Setlist) {
    sl.instructions = (setInsEdit ?? '').trim()
    setInsEdit = null
    await saveList(sl)
  }
  /** SET-05: edit the note of one setlist item. */
  async function editNote(sl: Setlist, i: number) {
    const it = sl.items[i]
    if (it.kind !== 'score') return
    const v = await ask(t('set.noteFor', { title: byId.get(it.score)?.title ?? it.score }), it.note ?? '')
    if (v === null) return
    it.note = v.trim()
    await saveList(sl)
  }
  async function reload() {
    // SET-04: a received .cantorset opens on its setlist with instructions.
    const got = await api.takeReceivedSet().catch(() => null)
    pending = await api.pendingBackups().catch(() => [])
    pairs = await api.pairSuggestions().catch(() => [])
    const d = await api.libraryData()
    metadata = d.metadata
    setlists = d.setlists
    hints = d.hints ?? []
    if (!tourChecked) {
      tourChecked = true
      if (!hints.includes('tour')) tourOpen = true
    }
    if (!homeLoaded && d.home) {
      // The saved start view, once per launch.
      homeLoaded = true
      if (GROUPS.includes(d.home.group)) group = d.home.group
      tab = d.home.tab ?? ''
    }
    // After the saved start view, so a received set wins over it.
    if (got) {
      group = 'setlists'
      tab = got
      received = true
    }
    if (group === 'setlists' && tab && !setlists.some((s) => s.id === tab)) tab = ''
  }
  onMount(() => {
    reload()
    api.choirPendingLink().then(openChoirLink).catch(() => {})
    const unlisten = listen<string>('choir-link', (ev) => {
      api.choirPendingLink().catch(() => {})
      openChoirLink(ev.payload)
    }).catch(() => undefined)
    // COND-12: ConductorBird > Settings… (Cmd+,) in the Mac app menu.
    const unlistenSettings = listen('open-settings', () => (settingsPane = settingsPane ?? 'general')).catch(() => undefined)
    // HELP-01: Help > ConductorBird Help on Windows (F1), and Show Introduction.
    const unlistenHelp = listen('open-help', () => (helpOpen = true)).catch(() => undefined)
    const unlistenTour = listen('show-tour', startTour).catch(() => undefined)
    // COND-25: ConductorBird for Mac: a newer version? Ask, then update.
    // Once a day at start (the backend keeps the day), and from the menu.
    // Other builds answer "nothing" without going on the network.
    const sayUpdate = (s: string) => (notice = s)
    const unlistenUpdate = listen('check-updates', () => offerUpdate(true, sayUpdate)).catch(() => undefined)
    const updateTimer = setTimeout(() => offerUpdate(false, sayUpdate), 3000)
    // COND-19: once, what was replaced after an older library sync had
    // copied this computer's keys and secrets into the shared folder.
    const showExposure = async () => {
      const e = await api.exposureTake().catch(() => null)
      if (!e) return
      const details = [
        t('exposure.copied', { list: [...new Set(e.paths.map((p) => p.split('/')[0]))].join(', ') }),
        e.p2p_reset ? t('exposure.p2p') : '',
        e.key_replaced ? t('exposure.key') : '',
        e.choirs_done.length ? t('exposure.secrets', { n: e.choirs_done.length }) : '',
        e.folder_choirs.length ? t('exposure.folder', { list: e.folder_choirs.join(', ') }) : '',
      ].filter(Boolean)
      await choose(t('exposure.title'), [{ label: t('exposure.ok') }], details)
    }
    showExposure()
    const unlistenExposure = listen('exposure', showExposure).catch(() => undefined)
    // Files dropped in through the Files app arrive while Cantor is in the
    // background: look again when it comes back.
    // DATA-02: sync with the chosen folder on launch and when coming back.
    const syncThenRefresh = async () => {
      const r = await api.syncNow().catch(() => null)
      if (r?.folder && r.changed) notice = t('sync.done', { sent: r.sent, received: r.received })
      // COND-06/07: new versions from the conductor (no network unless joined).
      const c = await api.choirSync().catch(() => null)
      const said = [
        c?.imported.length ? t('choir.synced', { sets: c.imported.join(', ') }) : '',
        c?.renamed.length ? t('choir.renamed', { sets: c.renamed.join(', ') }) : '',
        c?.removed.length ? t('choir.removed', { sets: c.removed.join(', ') }) : '',
        // DATA-04: a set that did not fit is said even on a quiet sync.
        roomText((c?.errors ?? []).filter(isNoRoom).join('; ')),
      ].filter(Boolean)
      if (said.length) notice = said.join(' ')
      await onrefresh()
      await reload()
    }
    syncThenRefresh()
    const onVis = () => document.visibilityState === 'visible' && syncThenRefresh()
    document.addEventListener('visibilitychange', onVis)
    return () => {
      document.removeEventListener('visibilitychange', onVis)
      unlisten.then((f) => f?.())
      unlistenSettings.then((f) => f?.())
      unlistenHelp.then((f) => f?.())
      unlistenTour.then((f) => f?.())
      unlistenUpdate.then((f) => f?.())
      clearTimeout(updateTimer)
      unlistenExposure.then((f) => f?.())
    }
  })
  // Imports (also from the share sheet) can add setlists.
  $effect(() => {
    void scores
    reload()
  })
  let homeTimer: number | undefined
  $effect(() => {
    const v = { group, tab }
    localStorage.setItem('cantor.tab', tab)
    if (!homeLoaded) return
    clearTimeout(homeTimer)
    homeTimer = setTimeout(() => api.setHomeView(v).catch(() => {}), 300) as unknown as number
  })

  let searchTimer: number | undefined
  function onSearch() {
    clearTimeout(searchTimer)
    const q = query.trim()
    if (!q) {
      hits = null
      return
    }
    searchTimer = setTimeout(async () => {
      hits = new Set(await api.search(q))
    }, 120) as unknown as number
  }

  let shown = $derived.by(() => {
    let v = hits ? own.filter((s) => hits!.has(s.file)) : own
    if (group !== 'setlists' && tab) {
      v = tab === NONE ? v.filter((s) => !valuesOf(s, group).length) : v.filter((s) => valuesOf(s, group).includes(tab))
    }
    return v
  })
  let current = $derived(group === 'setlists' ? (setlists.find((s) => s.id === tab) ?? null) : null)
  let byId = $derived(new Map(scores.map((s) => [s.file, s])))

  function sub(s: ScoreEntry): string {
    const m = metadata[s.file]
    return [m?.composer, m?.arranger && `arr. ${m.arranger}`, m?.tags?.length ? m.tags.join(', ') : '']
      .filter(Boolean)
      .join(' · ')
  }

  async function importPicked(e: Event) {
    const input = e.target as HTMLInputElement
    const files = [...(input.files ?? [])]
    input.value = ''
    if (!files.length) return
    importing = true
    notice = ''
    const added: string[] = []
    const failed: string[] = []
    for (const f of files) {
      try {
        added.push(...(await api.importFile(f)))
      } catch (err) {
        failed.push(
          isNoRoom(err)
            ? t('data.noRoomFile', { name: f.name, why: roomText(err) })
            : t('lib.importFailed', { name: f.name, e: String(err) }),
        )
      }
    }
    importing = false
    await onrefresh()
    notice = [added.length ? t('lib.imported', { n: added.length }) : '', ...failed].filter(Boolean).join(' · ')
  }

  // LIB-12: scan paper sheet music with the camera (only offered where the
  // device has a camera and the system scanner).
  let canScan = $state(false)
  let scanning = $state(false)
  let importMenu = $state(false)
  // The Import menu closes on a tap outside it or Escape.
  $effect(() => {
    if (!importMenu) return
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !(e.target as Element)?.closest?.('.importwrap')) importMenu = false
    }
    document.addEventListener('pointerdown', close, true)
    document.addEventListener('keydown', close)
    return () => {
      document.removeEventListener('pointerdown', close, true)
      document.removeEventListener('keydown', close)
    }
  })
  api.scanAvailable().then((v) => (canScan = v), () => {})

  async function scan() {
    // Ask for the name first, inside the tap, so iOS shows the keyboard.
    const now = new Date()
    const p = (n: number) => String(n).padStart(2, '0')
    const date = `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`
    const time = `${p(now.getHours())}.${p(now.getMinutes())}`
    const name = (await ask(t('lib.scanName'), t('lib.scanDefault', { date, time })))?.trim()
    if (!name) return
    scanning = true
    notice = ''
    try {
      const id = await api.scanDocument(name)
      if (!id) return
      // The backend announces the new score (`library-changed`) and App
      // opens it, also when this view was rebuilt during the scan.
      await onrefresh()
    } catch (e) {
      notice = t('lib.scanFailed', { e: String(e) })
    } finally {
      scanning = false
    }
  }

  async function removeScore(s: ScoreEntry) {
    if (!(await confirmBox(t('lib.removeConfirm', { title: s.title })))) return
    await api.deleteScore(s.file)
    await onrefresh()
  }

  async function restorePending(name: string, discard: boolean) {
    if (!discard && !(await confirmBox(t('backup.restoreConfirm')))) return
    try {
      const n = await api.restorePending(name, discard)
      notice = discard ? '' : t('backup.restored', { n })
    } catch (e) {
      notice = t('backup.failed', { e: String(e) })
    }
    await onrefresh()
    await reload()
  }

  async function newSetlist() {
    const name = await ask(t('lib.setlistName'))
    if (!name) return
    tab = await api.createSetlist(name)
    await reload()
  }

  async function saveList(sl: Setlist) {
    await api.saveSetlist($state.snapshot(sl) as Setlist)
    await reload()
  }

  // SET-01: add the scores picked inside a setlist, in the order tapped.
  async function addPicked(sl: Setlist, ids: string[]) {
    addingTo = null
    sl.items.push(...ids.map((score) => ({ kind: 'score' as const, score, start_page: null })))
    await saveList(sl)
    notice = t('set.addedN', { n: ids.length, name: sl.name })
  }

  // Import from inside a setlist's picker: the new ids, and what failed.
  async function importFor(files: File[]): Promise<{ added: string[]; failed: string[] }> {
    const added: string[] = []
    const failed: string[] = []
    for (const f of files) {
      try {
        added.push(...(await api.importFile(f)))
      } catch (err) {
        failed.push(
          isNoRoom(err)
            ? t('data.noRoomFile', { name: f.name, why: roomText(err) })
            : t('lib.importFailed', { name: f.name, e: String(err) }),
        )
      }
    }
    await onrefresh()
    return { added, failed }
  }

  async function addToList(sl: Setlist, s: ScoreEntry) {
    sl.items.push({ kind: 'score', score: s.file, start_page: null })
    addTo = null
    await saveList(sl)
  }

  function move(sl: Setlist, i: number, d: number) {
    const j = i + d
    if (j < 0 || j >= sl.items.length) return
    ;[sl.items[i], sl.items[j]] = [sl.items[j], sl.items[i]]
    saveList(sl)
  }

  async function deleteList(sl: Setlist) {
    // COND-21: a setlist sent to a choir may go from the singers' devices
    // too (Settings > General: ask, remove or keep).
    let unpublish = false
    // Answering the choir question already confirms the delete.
    let asked = false
    if (isConductor() && (await api.conductorIsPublished(sl.id).catch(() => false))) {
      const how = (await api.conductorSettings().catch(() => null))?.on_delete ?? 'ask'
      if (how === 'ask') {
        const c = await choose(t('set.unpublishAsk', { name: sl.name }), [{ label: t('set.unpublishRemove'), danger: true }, { label: t('set.unpublishKeep') }])
        if (c === null) return
        unpublish = c === 0
        asked = true
      } else unpublish = how === 'remove'
    }
    // SET-01: also offer to delete the scores no other list has.
    const own = await api.setlistOwnScores(sl.id)
    let withScores = false
    if (own.length) {
      const c = await choose(
        t('set.deleteAsk', { name: sl.name, n: own.length }),
        [{ label: t('set.deleteListOnly') }, { label: t('set.deleteWithScores', { n: own.length }), danger: true }],
        own.map((s) => s.title),
      )
      if (c === null) return
      withScores = c === 1
    } else if (!asked && !(await confirmBox(t('set.deleteConfirm', { name: sl.name })))) return
    if (unpublish) {
      try {
        await api.conductorUnpublish(sl.id)
      } catch (e) {
        notice = t('set.unpublishFailed', { e: String(e) })
        return
      }
    }
    await api.deleteSetlist(sl.id, withScores)
    tab = ''
    if (drill === sl.id) drill = null
    if (withScores) await onrefresh()
    await reload()
  }

  async function renameList(sl: Setlist) {
    const name = (await ask(t('set.rename'), sl.name))?.trim()
    if (!name || name === sl.name) return
    const old = sl.name
    await api.renameSetlist(sl.id, name)
    // COND-21: a setlist sent to a choir is renamed on the singers' devices.
    if (isConductor()) await api.conductorSetRenamed(sl.id, old).catch((e) => (notice = t('set.renameFailed', { e: String(e) })))
    await reload()
  }

  async function share(kind: 'setlist' | '4ss', id: string) {
    try {
      notice = t('share.done', { name: await api.exportItem(kind, id) })
    } catch (e) {
      notice = t('share.failed', { e: String(e) })
    }
  }

  function openItem(sl: Setlist, i: number) {
    const it = sl.items[i]
    if (it.kind !== 'score') return
    const s = byId.get(it.score)
    if (s) onopen(s, { list: sl, index: i })
  }
</script>

<!-- The score cards (all scores or a filtered view). `inPane`: in the songs
     column, where a drag carries a copy onto a list in the next column. -->
{#snippet scoreGrid(inPane: boolean)}
  <ul
    class="scores"
    use:sortable={{
      onreorder: reorderScores,
      onmerge: inPane ? undefined : makeList,
      onmergegesture: primeKeyboard,
      ondrop: dropOnTab,
      dropRoot: () => tabsEl,
      onlift: () => (editMode = true),
      immediate: () => editMode,
      disabled: () => hits !== null && !inPane,
      scroller: () => (inPane ? songsEl : scrollerEl),
      copyOut: () => inPane,
      onhover: colHover,
      ondropat: colDrop,
      onend: colEnd,
    }}
  >
    {#each shown as s, k (s.file)}
      {#if inPane}
        <!-- LIB-11 Columns: a compact row. The whole title shows (wraps);
             actions are behind one ⋯ button. -->
        <!-- HELP-02: the introduction points at the first score, not the
             whole list (a long list would fill the screen). -->
        <li data-sort-id={s.file} class="crow" data-tour={k === 0 ? 'scores' : undefined}>
          <button class="open" onclick={() => onopen(s)}>
            <span class="t">
              <span>{s.title}</span>
              <span class="meta">{[sub(s), s.playable ? t('lib.plays') : '', s.pdf ? 'PDF' : ''].filter(Boolean).join(' · ')}</span>
            </span>
          </button>
          <button
            class="more"
            data-nodrag
            aria-haspopup="menu"
            aria-expanded={rowMenu === s.file}
            onclick={() => (rowMenu = rowMenu === s.file ? null : s.file)}
            aria-label={t('lib.actionsFor', { title: s.title })}>⋯</button
          >
          {#if rowMenu === s.file}
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <div class="rowmenu glass" role="menu" tabindex="-1" use:menuFocus onkeydown={(e) => e.key === 'Escape' && (rowMenu = null)}>
              {#each setlists as sl (sl.id)}
                <button role="menuitem" onclick={() => { rowMenu = null; addToList(sl, s) }}>{t('set.add')}: {sl.name}</button>
              {/each}
              <button role="menuitem" onclick={() => { rowMenu = null; editing = s }}>{t('lib.edit')}</button>
              {#if s.user}
                <button role="menuitem" class="danger" onclick={() => { rowMenu = null; removeScore(s) }}>{t('common.delete')}</button>
              {/if}
            </div>
          {/if}
        </li>
      {:else}
      <li data-sort-id={s.file} data-tour={k === 0 ? 'scores' : undefined}>
        <button class="open" onclick={() => onopen(s)}>
          <span class="t">
            <span>{s.title}</span>
            {#if sub(s)}<span class="meta">{sub(s)}</span>{/if}
          </span>
          <span class="badges">
            {#if s.playable}<span class="badge">{t('lib.plays')}</span>{/if}
            {#if s.pdf}<span class="badge">PDF</span>{/if}
            {#if s.user}<span class="badge mine">{t('lib.mine')}</span>{/if}
          </span>
        </button>
        <button class="side info" data-nodrag onclick={() => (editing = s)} aria-label="{t('lib.edit')} {s.title}">{t('lib.edit')}</button>
        {#if setlists.length}
          <button class="side add" data-nodrag onclick={() => (addTo = addTo === s ? null : s)} aria-label="{t('set.add')}: {s.title}">＋</button>
        {/if}
        {#if s.user}
          <button class="remove" data-nodrag onclick={() => removeScore(s)} aria-label="{t('common.delete')} {s.title}">×</button>
        {/if}
        {#if addTo === s}
          <span class="addmenu glass">
            {#each setlists as sl (sl.id)}
              <button onclick={() => addToList(sl, s)}>{sl.name}</button>
            {/each}
          </span>
        {/if}
      </li>
      {/if}
    {:else}
      <li class="empty">{t('lib.noHits')}</li>
    {/each}
  </ul>
{/snippet}

<!-- Search and import above the scores. -->
{#snippet libBar()}
  <div class="libbar">
    <input class="search" type="search" placeholder={t('lib.search')} bind:value={query} oninput={onSearch} aria-label={t('lib.search')} />
    <span class="importwrap">
      <button
        class="chip on import"
        data-tour="import"
        onclick={() => (canScan ? (importMenu = !importMenu) : fileInput?.click())}
        disabled={importing || scanning}
        aria-haspopup={canScan ? 'menu' : undefined}
        aria-expanded={canScan ? importMenu : undefined}
      >{importing ? t('lib.importing') : scanning ? t('lib.scanning') : t('lib.import')}</button>
      {#if importMenu}
        <span class="addmenu glass importmenu" role="menu">
          <button role="menuitem" onclick={() => { importMenu = false; fileInput?.click() }}>{t('lib.fromFiles')}</button>
          <button role="menuitem" class="scan" onclick={() => { importMenu = false; scan() }}>{t('lib.scan')}</button>
        </span>
      {/if}
    </span>
    {#if notice}<span class="notice">{notice}</span>{/if}
  </div>
{/snippet}

<!-- One setlist: its actions, instructions and items. `pane`: inside a
     column (the items list then scrolls with its pane). -->
{#snippet setlistView(cur: Setlist, pane: HTMLElement | undefined)}
  <!-- COND-23: which choir this setlist belongs to, as its own heading. -->
  {#if cur.origin?.choir_name}
    <p class="choirhead"><span class="k">{t('set.choirHead')}</span> <b>{cur.origin.choir_name}</b></p>
  {/if}
  <div class="libbar">
    <h2 class="setname">{cur.name}</h2>
    {#if notice && !pane}<span class="notice">{notice}</span>{/if}
    {#if cur.items.length}
      <button class="chip on" onclick={() => openItem(cur, cur.items.findIndex((i) => i.kind === 'score'))}>{t('set.playlist')}</button>
    {/if}
    <button class="chip addscores" onclick={() => (addingTo = cur)}>{t('set.addScores')}</button>
    <button class="chip" onclick={() => share('setlist', cur.id)}>{t('share.title')}: ChoirBird</button>
    <button class="chip" onclick={() => share('4ss', cur.id)}>forScore</button>
    <button class="chip" onclick={() => renameList(cur)}>{t('set.renameBtn')}</button>
    <button class="chip" onclick={() => deleteList(cur)}>{t('common.delete')}</button>
  </div>
  {#if isConductor()}
    <!-- COND-22: the conductor's tools for this setlist, in plain sight. -->
    <ConductorRow
      items={[
        { action: 'instructions', label: t('cond.instructions'), keys: '⌘I' },
        { action: 'rehearsal', label: t('cond.newRehearsal') },
      ]}
      status={notesChanged.length ? t('cond.notesChanged', { n: notesChanged.length }) : cur.origin ? t('cond.sentV', { v: cur.origin.version }) : t('cond.notSent')}
    />
  {/if}
  {#if received}
    <p class="pending glass" role="status">{t('set.received', { name: cur.name })}</p>
  {/if}
  {#if cur.origin}
    <p class="origin">{t('set.from', { conductor: cur.origin.conductor_name, choir: cur.origin.choir_name, v: cur.origin.version })}</p>
  {/if}
  <!-- COND-02: conductor content only in ConductorBird or from a verified conductor. -->
  {#if conductorContentVisible(cur)}
  <section class="setins glass" aria-label={t('ins.forSet', { name: cur.name })}>
    {#if setInsEdit !== null}
      <label class="col"
        >{t('ins.forSet', { name: cur.name })}
        <textarea bind:value={setInsEdit} rows="5" placeholder={t('ins.placeholder')}></textarea>
      </label>
      <p class="hint">{t('ins.syntax')}</p>
      <div class="row">
        <button class="chip" onclick={() => (setInsEdit = null)}>{t('common.cancel')}</button>
        <button class="chip on" onclick={() => saveSetInstructions(cur)}>{t('common.save')}</button>
      </div>
    {:else}
      <div class="row">
        <h3>{t('ins.title')}</h3>
        {#if isConductor()}<button class="chip" onclick={() => (setInsEdit = cur.instructions ?? '')}>{t('ins.edit')}</button>{/if}
      </div>
      {#if cur.instructions?.trim()}
        <Instructions text={cur.instructions} />
      {:else}
        <p class="hint">{t('ins.emptySet')}</p>
      {/if}
    {/if}
  </section>
  <RehearsalNotes bind:this={rehearsalRef} setlist={cur} editable={isConductor()} onsave={saveList} titleOf={(id) => byId.get(id)?.title ?? id} />
  {/if}
  <ol
    class="scores setlist"
    use:sortable={{
      onreorder: (keys) => reorderItems(cur, keys),
      onlift: () => (editMode = true),
      immediate: () => editMode,
      scroller: () => pane ?? scrollerEl,
    }}
  >
    {#each cur.items as it, i (`${i}-${it.kind === 'score' ? it.score : it.title}`)}
      <li data-sort-id={String(i)} class:insert-before={pane && insertAt === i && hoverContent}>
        {#if pane && insertAt === i && hoverContent}<span class="insert-line" aria-hidden="true"></span>{/if}
        {#if it.kind === 'score' && byId.get(it.score)}
          <button class="open" onclick={() => openItem(cur, i)}
            ><span class="num">{i + 1}</span>
            <span class="t"
              ><span>{byId.get(it.score)!.title}</span>{#if it.note}<span class="meta itemnote">{it.note}</span>{/if}</span
            ></button
          >
          <button class="side notebtn" data-nodrag onclick={() => editNote(cur, i)} aria-label={t('set.noteFor', { title: byId.get(it.score)!.title })}
            >✎</button
          >
        {:else}
          <span class="open missing"
            ><span class="num">{i + 1}</span>
            {it.kind === 'placeholder' ? it.title : it.score} <span class="badge">{t('set.missing')}</span></span
          >
        {/if}
        <button class="side up" data-nodrag onclick={() => move(cur, i, -1)} disabled={i === 0} aria-label={t('set.up')}>↑</button>
        <button class="side down" data-nodrag onclick={() => move(cur, i, 1)} disabled={i === cur.items.length - 1} aria-label={t('set.down')}>↓</button>
        <button
          data-nodrag
          class="remove"
          onclick={() => {
            cur.items.splice(i, 1)
            saveList(cur)
          }}
          aria-label={t('set.remove')}>×</button
        >
      </li>
    {:else}
      <li class="empty withadd"><span>{t('set.empty')}</span> <button class="chip on addscores" onclick={() => (addingTo = cur)}>{t('set.addScores')}</button></li>
    {/each}
    {#if pane && hoverContent && insertAt === cur.items.length}<li class="insert-end" aria-hidden="true"><span class="insert-line"></span></li>{/if}
  </ol>
{/snippet}

<!-- LIB-11: the setlists as rows with an arrow into each. `withAll`: a first
     row for all scores (Lists layout; the songs column shows them already
     in Columns). `drops`: rows accept a dragged score (Columns). -->
{#snippet listRows(withAll: boolean, drops: boolean)}
  <ul class="rows" aria-label={t('lib.setlists')}>
    {#if withAll}
      <li>
        <button class="row" onclick={() => (drill = '')}>
          <span class="rowname">{t('lib.all')}</span>
          <span class="rowcount">{t('lib.nScores', { n: own.length })}</span>
          <span class="chev" aria-hidden="true">›</span>
        </button>
      </li>
    {/if}
    {#each setGroups as g (g.key)}
      {#if g.label}<li class="rowhead"><h3>{g.label}</h3></li>{/if}
      {#each g.lists as sl (sl.id)}
        <li data-drop={drops ? sl.id : undefined} class:on={drill === sl.id}>
          <button class="row" onclick={() => (drill = sl.id)} aria-current={drill === sl.id ? 'true' : undefined}>
            <span class="rowname">{sl.name}</span>
            <span class="rowcount">{t('lib.nScores', { n: sl.items.length })}</span>
            <span class="chev" aria-hidden="true">›</span>
          </button>
        </li>
      {/each}
    {/each}
    {#if !setlists.length}
      <li class="empty">{t('lib.noLists')}</li>
    {/if}
  </ul>
  <button class="chip newlist" data-tour="setlists" onclick={newSetlist}>{t('lib.newSetlist')}</button>
{/snippet}

{#snippet backTo(label: string)}
  <button class="drillback" onclick={() => (drill = null)}><span aria-hidden="true">‹</span> {label}</button>
{/snippet}

<main class="library" bind:this={scrollerEl} class:editing={editMode} class:cols={layout === 'columns'}>
  <SyncProgress />
  <header>
    <img class="mark" src={appMark()} alt="" width="64" height="64" />
    <div class="titles">
      <h1>{appName()}</h1>
      <p class="sub">{t('lib.subtitle')}</p>
    </div>
    <!-- LIB-11: layout, colours and About as three pills of one height. -->
    <div class="pills">
      <div class="segmented layoutsel" role="group" aria-label={t('lib.layout')}>
        {#each LAYOUTS as l}
          {#if l !== 'columns' || !phoneSize}
            <button class:on={layout === l} aria-pressed={layout === l} onclick={() => setLayout(l)}>{t(`lib.layout.${l}`)}</button>
          {/if}
        {/each}
      </div>
      <Appearance />
      <button class="aboutpill aboutbtn" data-tour="about" onclick={() => (aboutOpen = true)} aria-label={t('lib.about')}>{t('lib.aboutShort')}</button>
      <!-- COND-23: in ConductorBird the choir is in the Conductor menu, not a button here. -->
      {#if !isConductor()}<button class="aboutpill choirpill" data-tour="choir" onclick={() => (choirOpen = true)} aria-label={t('choir.title')}>{t('choir.pill')}</button>{/if}
      <button class="aboutpill helppill" data-tour="help" onclick={() => (helpOpen = true)} aria-label={t('help.title')}>{t('help.open')}</button>
    </div>
  </header>
  {#if error}<p class="error">{error}</p>{/if}
  {#if loading}<p class="loading">{loading}</p>{/if}
  {#each pending as name (name)}
    <div class="pending glass" role="alert">
      <span>{t('backup.waiting', { name })}</span>
      <button class="chip on" onclick={() => restorePending(name, false)}>{t('backup.restoreNow')}</button>
      <button class="chip" onclick={() => restorePending(name, true)}>{t('backup.discard')}</button>
    </div>
  {/each}

  {#each pairs as [score, pdf] (score + pdf)}
    <div class="pending glass" role="alert">
      <span>{t('lib.combineAsk', { a: byId.get(score)?.title ?? score, b: byId.get(pdf)?.title ?? pdf })}</span>
      <button class="chip on" onclick={() => combine(score, pdf, true)}>{t('lib.combine')}</button>
      <button class="chip" onclick={() => combine(score, pdf, false)}>{t('lib.combineNo')}</button>
    </div>
  {/each}

  <div class="viewbar">
    {#if layout === 'tabs'}
      <label class="viewsel"
        >{t('lib.show')}
        <select value={group} onchange={(e) => setGroup((e.target as HTMLSelectElement).value as HomeGroup)}>
          {#each GROUPS as g}
            <option value={g}>{t(`lib.group.${g}`)}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if editMode && layout !== 'tabs'}
      {#if layout === 'columns'}
        <!-- On this row, so starting a drag (edit mode) moves nothing below. -->
        <div class="sortbar inline" role="group" aria-label={t('lib.sortBy')}>
          <button class="chip" onclick={() => sortBy('title')}>{t('lib.sortTitle')}</button>
          <button class="chip" onclick={() => sortBy('composer')}>{t('lib.sortComposer')}</button>
        </div>
      {/if}
      <button class="chip on done" onclick={() => (editMode = false)}>{t('common.done')}</button>
    {/if}
  </div>
  <input
    bind:this={fileInput}
    type="file"
    multiple
    accept={pickerAccept(".mxl,.musicxml,.xml,.pdf,.mscz,.4sc,.4ss,.cantorset,.cantorbackup,application/pdf,application/vnd.recordare.musicxml,application/vnd.recordare.musicxml+xml")}
    style="display:none"
    onchange={importPicked}
  />

  {#if layout === 'tabs'}
    <div class="tabs" bind:this={tabsEl}>
      {#if group !== 'setlists'}
        <div class="tablist" role="tablist" aria-label={t(`lib.group.${group}`)}>
          <button role="tab" class="chip" class:on={tab === ''} aria-selected={tab === ''} onclick={() => (tab = '')}>{t('lib.all')}</button>
          {#each groupTabs as g (g.value)}
            <button role="tab" class="chip" class:on={tab === g.value} aria-selected={tab === g.value} onclick={() => (tab = g.value)}
              >{g.label} <span class="count">{g.n}</span></button
            >
          {:else}
            <span class="hint">{t('lib.groupEmpty')}</span>
          {/each}
        </div>
      {:else}
      <div
        class="tablist"
        role="tablist"
        aria-label={t('lib.setlists')}
        use:sortable={{ onreorder: reorderTabs, onlift: () => (editMode = true), immediate: () => editMode }}
      >
        <button role="tab" class="chip" class:on={tab === ''} aria-selected={tab === ''} onclick={() => (tab = '')}>{t('lib.all')}</button>
        {#each setGroups as g, gi (g.key)}
          {#if g.label}<span class="sethead" id="sethead-{gi}">{g.label}</span>{/if}
          {#each g.lists as sl (sl.id)}
            <button
              role="tab"
              class="chip"
              class:on={tab === sl.id}
              aria-selected={tab === sl.id}
              aria-describedby={g.label ? `sethead-${gi}` : undefined}
              data-sort-id={sl.id}
              data-drop={sl.id}
              onclick={() => (tab = sl.id)}>{sl.name}</button
            >
          {/each}
        {/each}
      </div>
      <button class="chip" data-tour="setlists" onclick={newSetlist}>{t('lib.newSetlist')}</button>
      {/if}
      {#if editMode}
        <button class="chip on done" onclick={() => (editMode = false)}>{t('common.done')}</button>
      {/if}
    </div>
  {/if}
  {#if editMode && ((layout === 'tabs' && !current) || (layout === 'lists' && drill === ''))}
    <div class="sortbar" role="group" aria-label={t('lib.sortBy')}>
      <button class="chip" onclick={() => sortBy('title')}>{t('lib.sortTitle')}</button>
      <button class="chip" onclick={() => sortBy('composer')}>{t('lib.sortComposer')}</button>
    </div>
  {/if}
  {#if editMode && layout !== 'columns'}<p class="hint sort-hint">{(layout === 'tabs' ? current : drillList) ? t('lib.sortHintList') : t('lib.sortHint')}</p>{/if}

  {#if gettingStarted && (layout === 'columns' || (layout === 'tabs' && !current) || (layout === 'lists' && drill === null))}
    <section class="welcome glass" aria-labelledby="welcome-title">
      <h2 id="welcome-title">{t('first.title', { app: appName() })}</h2>
      <p>{t('first.body')}</p>
      <ul class="how">
        <li><button class="linklike" onclick={() => fileInput?.click()}>{t('first.import')}</button></li>
        {#if !desktop}
          <!-- Mac and Windows have no AirDrop share sheet or Files app. -->
          <li>{t('first.share')}</li>
          <li>{t('first.files', { device: phoneSize ? 'iPhone' : 'iPad' })}</li>
        {/if}
      </ul>
      {#if demo}
        <button class="trycard" onclick={() => demo && onopen(demo)}>
          <b>{t('first.try')}</b>
          <span>{t('first.tryBody')}</span>
        </button>
      {/if}
      <div class="welcomefoot">
        <label class="never"><input type="checkbox" bind:checked={welcomeNever} /> {t('hint.never')}</label>
        <button class="chip" onclick={closeWelcome} disabled={!welcomeNever}>{t('common.close')}</button>
      </div>
    </section>
  {/if}

  {#if showNudge}
    <section class="nudge" aria-labelledby="nudge-title">
      <h3 id="nudge-title">{t('nudge.title')}</h3>
      <p>{t('nudge.body')}</p>
      <div class="row">
        <button class="primary" onclick={nudgeBackup} disabled={nudgeBusy}>{t('nudge.backup')}</button>
        <button
          onclick={() => {
            nudge.snooze()
            nudgeTick++
          }}>{t('nudge.later')}</button
        >
      </div>
      {#if nudgeMsg}<p role="status">{nudgeMsg}</p>{/if}
    </section>
  {/if}
  {#if layout === 'tabs'}
    {#if !current}
      {@render libBar()}
      {@render scoreGrid(false)}
    {:else}
      {@render setlistView(current, undefined)}
    {/if}
  {:else if layout === 'lists'}
    {#if drill === null}
      {#if notice}<p class="notice">{notice}</p>{/if}
      {@render listRows(true, false)}
    {:else if drill === ''}
      {@render backTo(t('lib.setlists'))}
      {@render libBar()}
      {@render scoreGrid(false)}
    {:else if drillList}
      {@render backTo(t('lib.setlists'))}
      {@render setlistView(drillList, undefined)}
    {/if}
  {:else}
    <!-- Columns: scores | setlists | the open list. Each column scrolls on
         its own; the page does not. In landscape all three show; in
         portrait two at a time, and opening a list slides the view left
         (scores out, the list's content in). -->
    <div class="colclip" bind:this={colsEl} use:colSwipe>
    <div class="columns" class:three={threeCols} class:shifted={!threeCols && !!drillList} bind:this={rowEl}>
      <section class="pane songs" aria-label={t('lib.all')} bind:this={songsEl} inert={!threeCols && !!drillList}>
        {@render libBar()}
        {@render scoreGrid(true)}
      </section>
      <section class="pane lists" aria-label={t('lib.setlists')} bind:this={listsEl}>
        <h2 class="panetitle">{t('lib.setlists')}</h2>
        <!-- Always there (no jump under a moving finger). -->
        <p class="hint">{t('lib.dragToList')}</p>
        {@render listRows(false, true)}
      </section>
      <section class="pane content" class:drop-over={hoverContent} aria-label={drillList ? drillList.name : t('lib.pickList')} bind:this={contentEl} inert={!threeCols && !drillList}>
        {#if drillList}
          {#if !threeCols}{@render backTo(t('lib.setlists'))}{/if}
          {@render setlistView(drillList, contentEl)}
        {:else}
          <p class="hint pickhint">{t('lib.pickList')}</p>
        {/if}
      </section>
    </div>
    </div>
  {/if}
</main>

{#if addingTo}
  {@const sl = addingTo}
  <AddScores
    name={sl.name}
    scores={own}
    inList={new Set(sl.items.flatMap((i) => (i.kind === 'score' ? [i.score] : [])))}
    subOf={sub}
    onadd={(ids) => addPicked(sl, ids)}
    onclose={() => (addingTo = null)}
    onimport={importFor}
  />
{/if}

{#if editing}
  <MetaEditor
    id={editing.file}
    title={editing.title}
    pdf={editing.pdf}
    initial={metadata[editing.file]}
    partners={combinePartners(editing)}
    oncombine={async (other) => {
      const e = editing!
      const [score, pdf] = e.pdf ? [other, e.file] : [e.file, other]
      await api.combineScores(score, pdf, false)
      notice = t('lib.combined', { title: byId.get(score)?.title ?? '' })
      editing = null
      await onrefresh()
      await reload()
    }}
    onclose={async (saved) => {
      editing = null
      if (saved) {
        await reload()
        await onrefresh()
      }
    }}
  />
{/if}
{#if membersOpen}{#key membersKey}<Members initialView={membersView} onclose={() => (membersOpen = false)} />{/key}{/if}
{#if choirOpen}{#key settingsSeen}<Choir
    initialLink={choirLink}
    initialPresent={choirPresent}
    onsettings={(p) => (settingsPane = p)}
    onclose={() => {
      choirOpen = false
      choirPresent = false
      choirLink = ''
    }}
    onsynced={async (ids) => {
      await onrefresh()
      await reload()
      if (ids.length) {
        group = 'setlists'
        tab = ids[0]
      }
    }}
  />{/key}{/if}
{#if settingsPane}<ConductorSettings
    pane={settingsPane}
    {signinLink}
    onsynced={async () => {
      await onrefresh()
      await reload()
    }}
    onclose={() => {
      settingsPane = null
      signinLink = ''
      settingsSeen++
    }}
  />{/if}
<svelte:window onkeydown={settingsKey} />
{#if helpOpen}<Help onclose={() => (helpOpen = false)} ontour={startTour} />{/if}
{#if tourOpen}<Tour steps={tourSteps(i18n.lang, helpCtx())} onclose={endTour} />{/if}
{#if aboutOpen}<About
    onclose={() => (aboutOpen = false)}
    onstarted={async () => {
      await api.forgetHints(['reader'])
      await reload()
    }}
    onrestored={async () => {
      await onrefresh()
      await reload()
    }}
  />{/if}

<style>
  /* LIB-11 layouts. */
  .sortbar.inline {
    margin: 0;
  }
  .viewbar {
    gap: 0.75rem;
    flex-wrap: wrap;
    align-items: center;
    /* Same height with or without the edit-mode buttons (a drag that turns
       edit mode on must not move the columns under the finger). */
    min-height: 2.75rem;
  }
  .viewbar :global(.chip) {
    min-height: 2.25rem;
  }
  .layoutsel button {
    /* Text and background change together (no unreadable moment). */
    transition: none;
  }
  /* The three pills: one row with small gaps, all as tall as the colour
     picker; on a narrow screen they take their own row below the title
     and shrink their text and padding to fit. */
  .pills {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    /* Wrap rather than run off screen (large text, narrow windows). */
    flex-wrap: wrap;
    max-width: 100%;
  }
  .aboutpill {
    border-radius: var(--radius-pill);
    background: var(--control);
    border: 1px solid var(--line);
    /* Outer 3px like the segmented pills, plus a segment's own padding. */
    padding: 9px 17px;
    font-size: 0.875rem;
    color: var(--ink);
    line-height: inherit;
    align-self: stretch;
  }
  @media (max-width: 600px) {
    /* Too narrow for all three in one row: layout and About first, the
       colours below (same height and gaps). */
    .pills {
      flex-basis: 100%;
      justify-content: flex-start;
      flex-wrap: wrap;
      gap: 0.375rem;
    }
    .pills > :global(.segmented[role='radiogroup']) {
      order: 3;
    }
    .pills > .aboutpill {
      order: 2;
    }
    .pills :global(.segmented button) {
      padding: 6px 9px;
      font-size: 0.8125rem;
    }
    .aboutpill {
      font-size: 0.8125rem;
      padding: 9px 12px;
    }
  }
  .rows {
    list-style: none;
    margin: 0 0 0.75rem;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    max-width: 47.5rem;
  }
  .rows > li {
    border-radius: var(--radius-m);
  }
  .rows .row {
    width: 100%;
    min-height: 3.5rem;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    justify-content: flex-start;
    text-align: left;
    padding: 0.75rem 1rem;
    border-radius: var(--radius-m);
    background: var(--glass-bg);
    border: 1px solid var(--glass-border);
    font-size: 1.0625rem;
  }
  .rows > li.on .row {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .rowname {
    flex: 1;
    min-width: 0;
    font-family: var(--font-display);
  }
  .rowcount {
    font-size: 0.8125rem;
    color: var(--muted);
  }
  .chev {
    font-size: 1.5rem;
    line-height: 1;
    color: var(--muted);
  }
  .drillback {
    background: transparent;
    color: var(--accent);
    padding: 0.4rem 0.25rem;
    margin: 0 0 0.5rem;
    min-height: 2.75rem;
    font-size: 1rem;
  }
  .drillback span {
    font-size: 1.4rem;
    line-height: 1;
  }
  .newlist {
    margin-bottom: 0.75rem;
  }
  /* Columns: the library fills the screen and each pane scrolls itself. */
  .library.cols {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .columns {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
    gap: 1rem;
  }
  .columns.three {
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 0.8fr) minmax(0, 1.1fr);
  }
  /* Portrait: three columns, two of them on screen (each half the width).
     Opening a list slides the row left by one column (transform only). */
  .colclip {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    display: flex;
  }
  /* Portrait: three columns, two on screen. Scores and the list's content
     get 60%, the lists 40%: songs | lists fills the clip box, and so does
     lists | content after sliding left by the songs column plus a gap.
     With C the clip width and g the gap: songs = content = 0.6(C - g),
     lists = 0.4(C - g); the row is 1.6(C - g) + 2g = 160% + 0.4g. */
  .colclip > .columns:not(.three) {
    flex: none;
    gap: 1rem;
    width: calc(160% + 0.4rem);
    grid-template-columns: 3fr 2fr 3fr;
    transition: transform 320ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .colclip > .columns.shifted {
    /* songs + g = 0.6(C - g) + g; the row R = 1.6(C - g) + 2g, so
       C - g = (R - 2g) / 1.6 and the shift = 0.375R - 0.75g + g. */
    transform: translateX(calc(-37.5% - 0.25rem));
  }
  .colclip > .columns.three {
    width: 100%;
  }
  .insert-before,
  .insert-end {
    position: relative;
  }
  .insert-end {
    list-style: none;
    height: 0;
  }
  .insert-line {
    position: absolute;
    left: 0.5rem;
    right: 0.5rem;
    top: -0.45rem;
    height: 0.25rem;
    border-radius: 0.125rem;
    background: var(--accent);
    pointer-events: none;
    z-index: 5;
  }
  .pane {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    -webkit-overflow-scrolling: touch;
    padding: 0.25rem 0.25rem 2rem;
  }
  .pane.songs .scores {
    grid-template-columns: 1fr;
    gap: 0.5rem;
  }
  /* Compact score row: the title gets the full width and wraps; the line
     below holds composer and badges, with the ⋯ in the card's lower right
     corner (on that line, never over the title). */
  .scores > li.crow {
    position: relative;
  }
  .scores > li.crow > :global(button.open) {
    width: 100%;
    min-height: 0;
    padding: 0.625rem 0.875rem 0.25rem;
    justify-content: flex-start;
    font-size: 1.0625rem;
  }
  .crow .t {
    padding-right: 0;
    width: 100%;
  }
  .crow .t > span:first-child {
    overflow-wrap: anywhere;
    line-height: 1.25;
  }
  .crow .meta {
    font-family: -apple-system, system-ui, sans-serif;
    /* As tall as the ⋯ button, and clear of it on the right. */
    min-height: 2.75rem;
    display: flex;
    align-items: center;
    padding-right: 3rem;
  }
  .scores > li.crow > :global(button.more) {
    position: absolute;
    right: 0.25rem;
    bottom: 0.25rem;
    width: 2.75rem;
    height: 2.75rem;
    min-height: 0;
    padding: 0;
    font-size: 1.25rem;
    line-height: 1;
    border-radius: 50%;
    border: none;
    background: transparent;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    color: var(--ink-muted, var(--muted));
    font-family: -apple-system, system-ui, sans-serif;
  }
  .rowmenu {
    position: absolute;
    right: 0;
    top: calc(100% - 0.25rem);
    z-index: 20;
    display: flex;
    flex-direction: column;
    min-width: 12rem;
    max-width: 100%;
    padding: 0.375rem;
    border-radius: 0.75rem;
    gap: 0.25rem;
  }
  .rowmenu :global(button) {
    min-height: 2.75rem;
    justify-content: flex-start;
    text-align: left;
    font-size: 0.9375rem;
    padding: 0.5rem 0.875rem;
    font-family: -apple-system, system-ui, sans-serif;
    background: transparent;
    border: none;
    box-shadow: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .rowmenu :global(button.danger) {
    color: var(--danger, #b91c1c);
  }
  .pane.songs .libbar {
    flex-wrap: wrap;
  }
  .pane.songs .search {
    min-width: 0;
    flex-basis: 100%;
  }
  .pane.content {
    border-radius: var(--radius-m);
    border: 1px dashed transparent;
  }
  .pane.content:global(.drop-over) {
    border-color: var(--accent);
  }
  .panetitle {
    margin: 0.25rem 0 0.75rem;
    font-size: 1.125rem;
  }
  .pickhint {
    margin-top: 2rem;
    text-align: center;
  }
  .pane .setlist {
    max-width: none;
  }
  .pane .libbar {
    flex-wrap: wrap;
  }
  .pane .setname {
    flex-basis: 100%;
  }
  .pane .setlist li > :global(.open) {
    padding-right: 10.625rem;
  }
  .pending {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-radius: 14px;
    margin-bottom: 10px;
  }
  .viewbar {
    display: flex;
    justify-content: flex-end;
    margin-bottom: 6px;
  }
  .viewsel {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
    color: var(--muted);
  }
  .viewsel select {
    font: inherit;
    color: var(--text);
    padding: 6px 10px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--surface);
  }
  .count {
    opacity: 0.7;
    font-size: 0.85em;
    margin-left: 2px;
  }
  .tablist {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .sortbar {
    display: flex;
    gap: 6px;
    margin-bottom: 8px;
  }
  .sort-hint {
    margin: -4px 0 10px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 4px 0 10px;
  }
  .search {
    flex: 1;
    min-width: 200px;
    font-size: 1rem;
    padding: 8px 12px;
    border-radius: 12px;
    border: 1px solid rgba(0, 0, 0, 0.12);
    background: var(--glass-bg-strong, rgba(255, 255, 255, 0.8));
    color: inherit;
  }
  .scores li {
    position: relative;
  }
  .t {
    padding-right: 28px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
  }
  .meta {
    font-size: 0.75rem;
    opacity: 0.65;
  }
  .scores :global(.side) {
    position: absolute;
    bottom: 8px;
    width: auto;
    min-width: 34px;
    height: 28px;
    min-height: 0;
    padding: 0 10px;
    font-size: 0.8125rem;
    font-family: -apple-system, system-ui, sans-serif;
    border-radius: 14px;
  }
  .scores :global(.side.info) {
    right: 8px;
  }
  .scores :global(.side.add) {
    right: 64px;
  }
  .scores :global(.side.up) {
    right: 84px;
    bottom: auto;
    top: 50%;
    transform: translateY(-50%);
  }
  .scores :global(.side.down) {
    right: 42px;
    bottom: auto;
    top: 50%;
    transform: translateY(-50%);
  }
  .setlist :global(.remove) {
    top: 50% !important;
    transform: translateY(-50%);
  }
  .setlist li > :global(.open) {
    min-height: 56px;
    padding-right: 170px;
    flex-direction: row !important;
    align-items: center !important;
    justify-content: flex-start !important;
  }
  .setlist {
    grid-template-columns: 1fr !important;
    max-width: 760px;
  }
  .addmenu :global(button) {
    min-height: 40px;
    font-size: 0.9375rem;
    padding: 8px 14px;
  }
  .importwrap {
    position: relative;
  }
  /* Solid (not glass): card buttons must not show through it. */
  .importmenu {
    top: calc(100% + 6px);
    right: 0;
    min-width: 12rem;
    z-index: 30;
    background: var(--surface);
    box-shadow: 0 0.5rem 1.5rem rgba(0, 0, 0, 0.18);
  }
  .importmenu :global(button) {
    text-align: start;
    white-space: nowrap;
  }
  .addmenu {
    position: absolute;
    right: 8px;
    top: calc(100% - 6px);
    z-index: 10;
    display: flex;
    flex-direction: column;
    padding: 6px;
    border-radius: 12px;
    gap: 4px;
  }
  .setname {
    flex: 1;
    margin: 0;
    font-size: 1.25rem;
  }
  /* Phones: the name gets its own row and the actions wrap below it. */
  @media (max-width: 40rem) {
    .setname {
      flex-basis: 100%;
    }
  }
  .num {
    display: inline-block;
    min-width: 1.8em;
    opacity: 0.55;
  }
  .missing {
    opacity: 0.6;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 56px;
    padding: 12px 18px;
    border-radius: var(--radius-m);
    border: 1px dashed var(--glass-border);
  }
  .empty {
    opacity: 0.65;
    padding: 12px;
  }
  /* Faded text, full-contrast button (WCAG contrast). */
  .empty.withadd {
    opacity: 1;
  }
  .empty.withadd > span {
    opacity: 0.65;
  }
  /* COND-23: the choir a setlist belongs to, above its name, and the
     headings of the setlist list per choir. */
  .choirhead {
    margin: 0 0 0.25rem;
    font-size: 0.875rem;
    letter-spacing: 0.02em;
    color: var(--accent);
  }
  .choirhead .k {
    text-transform: uppercase;
    font-size: 0.75rem;
    color: var(--ink-muted);
    margin-right: 0.25rem;
  }
  .sethead {
    align-self: center;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-muted);
    padding: 0 0.25rem 0 0.75rem;
    white-space: nowrap;
  }
  .rows > li.rowhead h3 {
    margin: 0.75rem 0 0;
    font-size: 0.8125rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-muted);
  }
  .origin {
    margin: 0.25rem 0 0;
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  .setins {
    max-width: 760px;
    margin: 0 0 0.75rem;
    padding: 0.75rem 1rem;
    border-radius: 1rem;
  }
  .setins .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    justify-content: space-between;
  }
  .setins h3 {
    margin: 0;
    font-size: 1rem;
  }
  .setins .col {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .setins textarea {
    font: inherit;
    font-size: 1rem;
    padding: 0.4rem 0.6rem;
    border-radius: 0.6rem;
    border: 1px solid var(--line, rgba(0, 0, 0, 0.2));
    background: var(--surface, #fff);
    color: var(--text, inherit);
  }
  .itemnote {
    font-style: italic;
  }
  .scores :global(.side.notebtn) {
    right: 126px;
    bottom: auto;
    top: 50%;
    transform: translateY(-50%);
  }
  .welcome {
    margin: 0.75rem 0;
    padding: 1rem 1.25rem;
    border-radius: 1rem;
  }
  .welcomefoot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin-top: 0.75rem;
  }
  .welcomefoot .never {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
  }
  .welcomefoot .never input {
    width: 1.25rem;
    height: 1.25rem;
    accent-color: var(--accent);
  }
  .welcome h2 {
    margin: 0 0 0.25rem;
    font-size: 1.25rem;
  }
  .welcome .how {
    margin: 0.5rem 0 0.75rem;
    padding-left: 1.25rem;
    line-height: 1.5;
  }
  .welcome .linklike {
    all: unset;
    cursor: pointer;
    text-decoration: underline;
    color: var(--accent);
  }
  .welcome .linklike:focus-visible,
  .trycard:focus-visible {
    outline: 0.125rem solid var(--accent);
    outline-offset: 0.125rem;
  }
  .trycard {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.25rem;
    width: 100%;
    min-height: 2.75rem;
    padding: 0.75rem 1rem;
    border-radius: 0.75rem;
    border: 0.0625rem solid var(--accent);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .nudge {
    margin: 0.5rem 1rem;
    padding: 0.75rem 1rem;
    border: 0.125rem solid var(--accent);
    border-radius: 0.75rem;
  }
  .nudge h3 {
    margin: 0 0 0.25rem;
    font-size: 1rem;
  }
  .nudge p {
    margin: 0 0 0.5rem;
  }
  .nudge .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .nudge button {
    min-height: 2.75rem;
  }
  .nudge button.primary {
    background: var(--accent);
    color: var(--accent-ink);
    border-color: var(--accent);
  }
</style>
