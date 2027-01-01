<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { api, type ChannelInfo, type Opened, type ScoreEntry, type Strip, type ScoreSettings, type Setlist } from './lib/api'
  import { engrave, partNames, withoutParts, withNoteIds, noteAddress, type Engraved } from './lib/engrave'
  import Appearance from './lib/Appearance.svelte'
  import PdfView from './lib/PdfView.svelte'
  import Library from './lib/Library.svelte'
  import TrackPanel from './lib/TrackPanel.svelte'
  import VoicePanel from './lib/VoicePanel.svelte'
  import InstrumentPicker from './lib/InstrumentPicker.svelte'
  import { scoreFileUrl, type PageMode } from './lib/pdf'
  import { loadZooms, saveZooms, zoomFor, type PageZooms } from './lib/focus'
  import { t, i18n, exportFormats, desktop, type Key } from './lib/i18n.svelte'
  import { ask } from './lib/prompts.svelte'
  import Dialog from './lib/Dialog.svelte'
  import StaffDialog from './lib/StaffDialog.svelte'
  import { guess, presetKinds, presetName, roles as staffRoles, systemOf, describe, changesAt, withChoice, type Kind, type Preset, type Staff, type StaffLayout, type SystemChoice } from './lib/staves'
  import SystemDialog from './lib/SystemDialog.svelte'
  import Icon from './lib/Icon.svelte'
  import { listen } from '@tauri-apps/api/event'
  import { openAnnotations, editAnnotations, STAMPS, type AnnDoc, type AnnCommand, type Tool, type Box } from './lib/annot'
  import AnnotLayer from './lib/AnnotLayer.svelte'
  import { swipe } from './lib/swipe'
  import Splash from './lib/Splash.svelte'
  import InstructionsPanel from './lib/InstructionsPanel.svelte'
  import { conductorContentVisible, isConductor } from './lib/edition.svelte'
  import ConductorRow from './lib/ConductorRow.svelte'
  import { onConductor, conductorMenu, runConductor, listenConductorMenu, publishSet, type ConductorAction } from './lib/conductor.svelte'
  import { actionOf, keysOf, type EditAction, type KeymapId } from './lib/keymaps'
  import { noteInfo, editFor, move, firstOf, describeNote, afterEdit, type Addr } from './lib/noteEditor'
  import type { BarProblem, BarToCheck } from './lib/api'
  import type { InstructionsData } from './lib/api'

  let scores: ScoreEntry[] = $state([])
  /** The library is loaded: the cold-start splash may go. */
  let started = $state(false)
  let notice = $state('')
  let opened: Opened | null = $state(null)
  // First run (phase P): a one-time hint in the reader, remembered in the
  // library store (not only localStorage), so it stays dismissed.
  let readerHint = $state(false)
  let hintChecked = false
  async function maybeShowHint() {
    // Once per app run (not again on every piece of a setlist), unless
    // "Show Getting started" cleared it meanwhile.
    const d = await api.libraryData().catch(() => null)
    const seen = !d || (d.hints ?? []).includes('reader')
    if (seen) hintChecked = false
    if (hintChecked || seen) return
    hintChecked = true
    hintNever = false
    readerHint = true
  }
  /** The intro hint shows each time a score opens until the user ticks
   * "do not show again"; that choice is saved in the library store. */
  let hintNever = $state(false)
  function dismissHint() {
    readerHint = false
    if (hintNever) api.markHintSeen('reader').catch(() => {})
  }
  let engraved: Engraved | null = $state(null)
  let page = $state(1)
  let svg = $state('')
  let loading = $state('')
  let error = $state('')

  let playing = $state(false)
  let position = $state(0)
  let tempo = $state(100)
  let strips: Strip[] = $state([])
  let mine: number | null = $state(null)
  let follow = $state(true)
  // On narrow screens (iPad mini portrait) the mixer starts closed so the
  // music gets the full width.
  let mixerOpen = $state(window.innerWidth >= 1000)
  // VIEW-08 iPhone: compact layout (phone width or phone-height landscape).
  // The music owns the screen; controls never sit on the notes.
  let vw = $state(window.innerWidth)
  let vh = $state(window.innerHeight)
  let phone = $derived(Math.min(vw, vh) < 600)
  let landscape = $derived(vw > vh)
  /** Practice sheet (rehearsal controls + mixer) on a phone. */
  let sheetOpen = $state(false)
  /** Phone landscape: controls shown after a tap on the music. */
  let rowShown = $state(false)
  let rowTimer: number | undefined
  /** Settings: hide the landscape row after N seconds ('0' = stay). */
  function autoHide(): number {
    return Number(localStorage.getItem('choirbird.autohide') ?? '0')
  }
  function showRow() {
    rowShown = true
    clearTimeout(rowTimer)
    const s = autoHide()
    if (s > 0) rowTimer = setTimeout(() => (rowShown = false), s * 1000) as unknown as number
  }
  /** Phone: a tap on the music in landscape toggles the control row. */
  function phoneTap(e: MouseEvent) {
    if (!phone || !landscape || performance) return
    if ((e.target as Element).closest('button, a, input, select')) return
    if (rowShown) {
      rowShown = false
      clearTimeout(rowTimer)
    } else showRow()
  }
  /** What the phone shows besides the music. */
  let phoneHeader = $derived(!phone || (!landscape ? !playing : rowShown))
  let phoneMini = $derived(!phone || !landscape || rowShown)
  /** PLAY-09: the voice-set panel inside the mixer. */
  let voicesOpen = $state(false)
  /** PLAY-09: the mixer channel whose instrument is being chosen. */
  let instFor: number | null = $state(null)
  let appearanceOpen = $state(false)
  /** 'pdf' = the original page, 'notation' = engraved from MusicXML. */
  let view: 'pdf' | 'notation' = $state('notation')
  let playingMeasure = $state(-1)
  // PLAY-07 loop: tap "Slinga", then the first and last bar.
  let loopPick: 'off' | 'a' | 'b' = $state('off')
  let loopA: number | null = $state(null)
  let loopB: number | null = $state(null)
  // PLAY-06
  let metronome = $state(false)
  let countIn = $state(false)
  let exportOpen = $state(false)
  let exporting = $state('')
  // LIB-10: on-device note reading. busy: score id -> progress text.
  const conv = $state<{ available: boolean; busy: Record<string, string> }>({ available: false, busy: {} })
  let convNote: { text: string; file?: string; staves?: string } | null = $state(null)
  // LIB-13: the "What are these staves?" dialog, for this score.
  let stavesFor: { file: string; staves: Staff[]; preset: string | null; kinds: string[] | null; layout?: StaffLayout } | null = $state(null)
  // LIB-14: "This system is..." for one system of this score.
  let systemFor: { file: string; index: number; layout: StaffLayout } | null = $state(null)
  /** LIB-14: open "This system is..." for the system of a bar (0-based). */
  async function openSystem(file: string, measure: number) {
    try {
      let l = await api.staffLayout(file)
      // A layout for the whole score first (the guess), so there is one to fall back on.
      if (!l.roles && l.editable !== false) {
        const g = guess(l.staves)
        const kinds = presetKinds(g.preset, l.staves.length)
        if (kinds) {
          await api.setStaffLayout(file, g.preset, staffRoles(l.staves, kinds))
          l = await api.staffLayout(file)
        }
      }
      stavesFor = null
      systemFor = { file, index: systemOf(l.systems ?? [], measure), layout: l }
    } catch (e) {
      convNote = { text: t('staves.failed', { error: String(e) }) }
    }
  }
  async function saveArrangement(file: string, choices: SystemChoice[]) {
    await api.setArrangement(file, choices)
    systemFor = null
    stavesFor = null
    if (opened && currentEntry?.file === file) {
      const s = scores.find((x) => x.file === file)
      if (s) await open(s, undefined, setCtx ?? undefined)
    }
  }
  async function openStaves(file: string) {
    try {
      const l = await api.staffLayout(file)
      stavesFor = { file, staves: l.staves, preset: l.preset, kinds: l.roles?.map((r) => r.kind) ?? null, layout: l }
    } catch (e) {
      convNote = { text: t('staves.failed', { error: String(e) }) }
    }
  }
  async function applyStaves(file: string, staves: Staff[], preset: Preset, kinds: Kind[]) {
    await api.setStaffLayout(file, preset, staffRoles(staves, kinds))
    stavesFor = null
    scores = await api.listScores()
    if (opened && currentEntry?.file === file) {
      const s = scores.find((x) => x.file === file)
      if (s) await open(s, undefined, setCtx ?? undefined)
    }
  }
  /** After reading: use the layout the clefs make sure of, else ask. */
  async function layoutAfterReading(file: string): Promise<string | undefined> {
    try {
      const l = await api.staffLayout(file)
      if (l.roles) return undefined
      const g = guess(l.staves)
      const kinds = presetKinds(g.preset, l.staves.length)
      if (g.sure && kinds) {
        await api.setStaffLayout(file, g.preset, staffRoles(l.staves, kinds))
        return presetName(g.preset)
      }
      stavesFor = { file, staves: l.staves, preset: null, kinds: null }
    } catch {
      // The score plays as read; Staves can be chosen later.
    }
    return undefined
  }
  type ConvEvent =
    // convert::JobEvent: serde tag "kind" in snake_case; `page` is 1-based.
    | { kind: 'progress'; id: string; title: string; page: number; pages: number; fraction: number }
    | { kind: 'done'; id: string; title: string; measures: number }
    | { kind: 'failed'; id: string; title: string; error: string }
  async function onConvert(ev: ConvEvent) {
    if (ev.kind === 'progress') {
      conv.busy[ev.id] = t('conv.progress', { page: ev.page, pages: ev.pages })
      return
    }
    if (ev.kind !== 'done' && ev.kind !== 'failed') return
    delete conv.busy[ev.id]
    if (ev.kind === 'failed') {
      convNote = { text: t('conv.failed', { title: ev.title, error: ev.error }) }
      return
    }
    scores = await api.listScores()
    const readAs = await layoutAfterReading(ev.id)
    const done = t('conv.done', { title: ev.title }) + (readAs ? ' ' + t('staves.readAs', { layout: readAs }) : '')
    convNote = { text: done, file: ev.id, staves: readAs ? ev.id : undefined }
    // The piece is open: reload it so it plays at once.
    if (opened && currentEntry?.file === ev.id) {
      const s = scores.find((x) => x.file === ev.id)
      if (s) await open(s, undefined, setCtx ?? undefined)
      convNote = { text: done, staves: readAs ? ev.id : undefined }
    }
  }
  async function startConvert() {
    if (!currentEntry) return
    const f = currentEntry.file
    conv.busy[f] = t('conv.queued')
    try {
      await api.convertScore(f)
    } catch (e) {
      delete conv.busy[f]
      convNote = { text: t('conv.failed', { title: currentEntry.title, error: String(e) }) }
    }
  }
  async function openConverted() {
    const f = convNote?.file
    convNote = null
    const s = f && scores.find((x) => x.file === f)
    if (s) await open(s)
  }
  $effect(() => {
    api.setUiLang(i18n.lang).catch(() => {})
  })

  // ANN-01..03: annotation mode on the original page.
  let ann: AnnDoc | null = $state(null)
  let annotating = $state(false)
  let tool: Tool = $state('pen')
  let inkColor = $state('#1d4ed8')
  let annLayer = $state(0)
  let stamp = $state('Breath')
  let layersOpen = $state(false)
  const inkColors = ['#1d4ed8', '#b91c1c', '#15803d', '#1d1d1f']

  async function annEdit(c: AnnCommand) {
    try {
      ann = await editAnnotations('apply', c)
    } catch (e) {
      notice = String(e)
    }
  }
  async function annUndo(redo = false) {
    try {
      ann = await editAnnotations(redo ? 'redo' : 'undo')
    } catch {
      /* nothing to undo */
    }
  }
  async function addLayer() {
    const name = await ask(t('ann.layerName'), `${t('ann.layer')} ${(ann?.layers.length ?? 0) + 1}`)
    if (!name) return
    await annEdit({ op: 'AddLayer', name })
    if (ann) annLayer = ann.layers.length - 1
  }

  // Remembered per score (library store): mixer, my part, tempo, view,
  // choir, transposition (VIEW-05), hidden parts (VIEW-04), saved mixes (PLAY-04).
  let currentEntry: ScoreEntry | null = $state(null)
  let settings: ScoreSettings | null = $state(null)
  let parts: string[] = $state([])
  let moreOpen = $state(false)
  /** PERF-04: the recording's live controls float over the score; the menu steps aside. */
  let trackLive = $state(false)
  $effect(() => {
    if (!moreOpen) trackLive = false
  })
  let pageMode: PageMode = $state((localStorage.getItem('cantor.pageMode') as PageMode) ?? 'single')
  /** Open from a setlist: position for previous/next piece (SET-01). */
  let setCtx: { list: Setlist; index: number } | null = $state(null)
  // SET-03/04/05: instructions panel, the score's instructions and hints.
  let insOpen = $state(false)
  let ins: InstructionsData | null = $state(null)
  let setNote = $derived.by(() => {
    const it = setCtx?.list.items[setCtx.index]
    return it?.kind === 'score' ? (it.note ?? '') : ''
  })
  /** Mixer channel of the member's hinted part (SET-03). */
  let hintedPart = $derived(partIndex(ins, opened))
  function partIndex(d: InstructionsData | null, o: Opened | null): number {
    const want = d?.member_part?.toLowerCase()
    return want && o ? o.channels.findIndex((c) => c.label.toLowerCase() === want) : -1
  }
  async function loadInstructions(file: string) {
    ins = await api.scoreInstructions(file, setCtx?.list.id ?? null).catch(() => null)
  }
  /** SET-03: a bar reference ("t. 12") seeks to that bar (1-based). */
  async function goBar(bar: number) {
    await seekMeasure(bar - 1)
  }

  let persistTimer: number | undefined
  function persist() {
    if (!currentEntry || !settings) return
    settings.strips = strips.map((s) => ({ ...s, volume_db: s.volume_db === -Infinity ? -1000 : s.volume_db }))
    settings.my_part = mine
    settings.tempo_percent = tempo
    settings.view = view
    const id = currentEntry.file
    const snap = $state.snapshot(settings) as ScoreSettings
    clearTimeout(persistTimer)
    persistTimer = setTimeout(() => api.saveScoreSettings(id, snap).catch(() => {}), 300) as unknown as number
  }

  function notationXml(xml: string | undefined = opened?.musicxml): string {
    // The conductor edits every part, also those hidden for reading.
    const hidden = isConductor() && correcting ? [] : (settings?.hidden_parts ?? [])
    return xml ? withoutParts(withNoteIds(xml), hidden) : ''
  }

  // LIB-06: correct OMR mistakes on the notation (user's own scores).
  let correcting = $state(false)
  let picked: { part: number; measure: number; note: number; id: string } | null = $state(null)
  function markPicked() {
    scoreEl?.querySelectorAll('.picked').forEach((el) => el.classList.remove('picked'))
    if (picked) scoreEl?.querySelector(`[data-id="${CSS.escape(picked.id)}"]`)?.classList.add('picked')
  }
  // Every new SVG (an edit reloads and re-engraves, sometimes twice) loses
  // the mark: put it back on whatever is rendered last.
  $effect(() => {
    void svg
    void picked
    if (!correcting) return
    tick().then(() => {
      markPicked()
      // A late re-engraving (a resize, the playing position) may show
      // another page: turn back to the selected note's page.
      if (!picked || !engraved || scoreEl?.querySelector('.picked')) return
      const loc = engraved.measurePage.get(picked.measure)
      if (loc && loc.page !== page) {
        page = loc.page
        svg = engraved.render(page)
      }
    })
  })
  async function correct(edit: string) {
    if (!picked || !currentEntry) return
    const keep = picked
    // Phase 3: after an insert or a delete the selection moves with the notes.
    const next = fullEditor && opened ? afterEdit(edit, keep, opened.musicxml) : null
    try {
      await api.correctNote(currentEntry.file, keep.part, keep.measure, keep.note, edit)
      await reloadNotes(next ?? (edit === 'rest' && !fullEditor ? null : keep))
      if (fullEditor) say(t('edit.done'))
    } catch (e) {
      say(String(e), true)
    }
  }
  /** The notes changed (an edit, undo, "As it was"): take the new notes in
   * place, with `keep` selected. No reopen: the view, page, PDF beside,
   * panels, annotations and mixer stay as they are, so nothing flashes;
   * only the engraving is swapped for the new one once it is ready. */
  async function reloadNotes(keep: Addr | null | ((xml: string) => Addr | null)) {
    if (!currentEntry || !opened) return
    const seq = ++openSeq
    const o = await api.openScore(currentEntry.file, opened.choir === 'auto' ? undefined : opened.choir, settings?.transpose ?? 0, settings?.concert_pitch ?? false)
    if (seq !== openSeq || !opened) return
    const w = scoreEl?.clientWidth ?? Math.max(600, window.innerWidth - (mixerOpen ? 320 : 0))
    const h = scoreEl?.clientHeight ?? Math.max(600, window.innerHeight - 140)
    const eng = await engrave(notationXml(o.musicxml), w, h, noteZoom)
    if (seq !== openSeq) return
    // The audio was rebuilt: put the mixer and tempo back on it.
    strips.forEach((st, c) => {
      if (st.volume_db !== 0 || st.mute || st.solo) api.setChannel(c, { volumeDb: st.volume_db <= -40 ? -1000 : st.volume_db, mute: st.mute, solo: st.solo }).catch(() => {})
    })
    if (tempo !== 100 && o.channels.length) api.setTempo(tempo / 100).catch(() => {})
    playing = false
    // Same PDF and bar boxes: the page beside must not reload.
    opened = { ...o, pdf_url: opened.pdf_url, measure_boxes: opened.measure_boxes }
    engraved = eng
    lastSize = `${w}x${h}`
    page = Math.min(page, eng.pages)
    const k = typeof keep === 'function' ? keep(o.musicxml) : keep
    picked = k ? { ...k, id: `cn-${k.part}-${k.measure}-${k.note}` } : null
    svg = eng.render(page)
    await tick()
    markPicked()
    if (fullEditor) await checkBars()
  }

  // COND-22: the conductor's note editor (ConductorBird): keys from a
  // chosen keymap, a palette, undo, the bar check and the PDF beside the
  // notes. ChoirBird keeps the simple Up / Down / Rest above.
  let keymap: KeymapId = $state('musescore')
  let barIssues: BarProblem[] = $state([])
  /** LIB-10: bars the note reading was unsure of, still to check. */
  let barDoubts: BarToCheck[] = $state([])
  const pickedDoubt = $derived(picked ? barDoubts.find((b) => b.measure === picked!.measure) : undefined)
  let keysHelp = $state(false)
  let editMsg = $state('')
  let editErr = $state(false)
  const fullEditor = $derived(isConductor() && correcting)
  const splitEdit = $derived(fullEditor && !!(opened as Opened | null)?.pdf_url && !phone)
  // The divider between the scan and the notes: drag it (or use the arrow
  // keys on it) to give the notes more room, all the way until the scan is
  // gone; the divider stays at the edge to bring the scan back. The panes
  // follow the pointer live (one update per frame); the notes re-engrave
  // when the pointer rests (scheduleRelayout), the scan redraws at its size.
  const SPLIT_MAX = 0.85
  const savedSplit = Number(localStorage.getItem('choirbird.splitPdf'))
  let pdfShare = $state(Number.isFinite(savedSplit) && localStorage.getItem('choirbird.splitPdf') !== null ? Math.min(SPLIT_MAX, Math.max(0, savedSplit)) : 0.5)
  let lastShare = pdfShare || 0.5
  let splitDragging = $state(false)
  let splitDrag: { x: number; total: number; from: number } | null = null
  let splitFrame = 0
  let splitWant = 0
  let pdfPane: HTMLDivElement | undefined = $state()
  const snapShare = (v: number) => (v < 0.06 ? 0 : Math.min(SPLIT_MAX, v))
  function setShare(v: number) {
    const share = snapShare(v)
    if (share > 0) lastShare = share
    pdfShare = share
    localStorage.setItem('choirbird.splitPdf', String(share))
  }
  function splitDown(e: PointerEvent) {
    // The only layout reads: once, when the drag starts.
    const notes = scoreEl?.getBoundingClientRect().width ?? 0
    const scan = pdfShare > 0 ? (pdfPane?.getBoundingClientRect().width ?? 0) : 0
    splitDrag = { x: e.clientX, total: Math.max(1, notes + scan), from: pdfShare }
    splitWant = pdfShare
    splitDragging = true
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function splitMove(e: PointerEvent) {
    if (!splitDrag) return
    const { x, total, from } = splitDrag
    splitWant = snapShare(Math.max(0, from + (e.clientX - x) / total))
    // At most one layout change per frame, however fast the pointer moves.
    if (!splitFrame)
      splitFrame = requestAnimationFrame(() => {
        splitFrame = 0
        if (splitDrag) pdfShare = splitWant
      })
  }
  function splitUp() {
    if (!splitDrag) return
    splitDrag = null
    splitDragging = false
    cancelAnimationFrame(splitFrame)
    splitFrame = 0
    setShare(splitWant)
  }
  function splitKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.2 : 0.05
    const to =
      e.key === 'ArrowLeft' ? pdfShare - step
      : e.key === 'ArrowRight' ? (pdfShare ? pdfShare + step : 0.1)
      : e.key === 'Home' ? 0
      : e.key === 'End' ? SPLIT_MAX
      : e.key === 'Enter' || e.key === ' ' ? (pdfShare ? 0 : lastShare)
      : null
    if (to === null) return
    // The editor's own arrow keys must not also move the selection.
    e.preventDefault()
    e.stopPropagation()
    setShare(to)
  }
  const pickedInfo = $derived(picked && opened ? noteInfo((opened as Opened).musicxml, picked) : null)
  const transposedView = $derived(((settings as ScoreSettings | null)?.transpose ?? 0) !== 0)
  function say(m: string, err = false) {
    editMsg = m
    editErr = err
    if (!fullEditor) {
      exporting = m
      setTimeout(() => (exporting = ''), 6000)
    }
  }
  async function startEditing(on: boolean) {
    if (on && !(opened?.musicxml && currentEntry?.user)) {
      say(t('edit.notEditable'), true)
      return
    }
    correcting = on
    picked = null
    annotating = false
    if (on && isConductor()) insOpen = false
    editMsg = ''
    barIssues = []
    barDoubts = []
    // Hidden parts come back while editing and hide again after.
    if (isConductor() && view === 'notation' && settings?.hidden_parts.length) {
      lastSize = ''
      await relayout()
    }
    if (on) {
      if (view !== 'notation') switchView('notation')
      if (isConductor()) {
        keymap = ((await api.conductorSettings().catch(() => null))?.keymap ?? 'musescore') as KeymapId
        await checkBars()
        const first = opened ? firstOf(opened.musicxml, 0, 0) : null
        if (first) await pick(first)
      }
    }
    await tick()
    markPicked()
    markBars()
  }
  async function checkBars() {
    if (!currentEntry) return
    const file = currentEntry.file
    const [bad, unsure] = await Promise.all([api.barCheck(file).catch(() => []), api.barDoubts(file).catch(() => [])])
    barIssues = bad
    barDoubts = unsure
    await tick()
    markBars()
  }
  /** Coral staff lines on the bars that do not add up, dashed ones on the bars to check. */
  function markBars() {
    scoreEl?.querySelectorAll('.barbad, .bardoubt').forEach((el) => el.classList.remove('barbad', 'bardoubt'))
    if (!fullEditor || !engraved) return
    const barOf = (measure: number) => {
      const loc = engraved?.measurePage.get(measure)
      return loc ? scoreEl?.querySelector(`[data-id="${CSS.escape(loc.id)}"], #${CSS.escape(loc.id)}`) : null
    }
    for (const b of barDoubts) {
      const staves = barOf(b.measure)?.querySelectorAll(':scope > g.staff')
      for (const i of b.staves) staves?.[i]?.classList.add('bardoubt')
    }
    for (const b of barIssues) barOf(b.measure)?.classList.add('barbad')
  }
  /** Select a note, turning to its page. */
  async function pick(a: Addr) {
    if (!engraved || !opened) return
    const loc = engraved.measurePage.get(a.measure)
    if (loc && loc.page !== page) {
      page = loc.page
      svg = engraved.render(page)
      await tick()
      markBars()
    }
    picked = { ...a, id: `cn-${a.part}-${a.measure}-${a.note}` }
    markPicked()
    scoreEl?.querySelector('.picked')?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
  }
  async function nextBadBar() {
    if (!opened || !barIssues.length) return
    const after = barIssues.find((b) => !picked || b.measure > picked.measure || (b.measure === picked.measure && b.part > picked.part)) ?? barIssues[0]
    const a = firstOf(opened.musicxml, after.part, after.measure)
    if (a) await pick(a)
    say(t('edit.badBar', { bar: after.number, have: after.have, want: after.want }))
  }
  /** LIB-10: to the next bar to check; the scan beside shows the same bar. */
  async function nextDoubt() {
    if (!opened || !barDoubts.length) return
    const b = barDoubts.find((d) => !picked || d.measure > picked.measure) ?? barDoubts[0]
    const a = firstOf(opened.musicxml, b.parts[0], b.measure) ?? firstOf(opened.musicxml, 0, b.measure)
    if (a) await pick(a)
    const names = partNames(opened.musicxml)
    say(t('edit.doubt', { bar: b.number, parts: b.parts.map((p) => names[p] || String(p + 1)).join(', ') }))
  }
  /** LIB-10: the bar is right (or put right): take its mark off, and go on. */
  async function doubtChecked() {
    if (!currentEntry || !pickedDoubt) return
    const { measure, number } = pickedDoubt
    try {
      await api.barChecked(currentEntry.file, measure)
    } catch (e) {
      return say(String(e), true)
    }
    barDoubts = barDoubts.filter((b) => b.measure !== measure)
    markBars()
    if (barDoubts.length) await nextDoubt()
    else say(t('edit.doubtLast', { bar: number }))
  }
  async function editAction(a: EditAction) {
    if (!opened || !currentEntry) return
    if (a === 'done') return startEditing(false)
    if (a === 'help') return void (keysHelp = !keysHelp)
    if (a === 'undo' || a === 'redo') {
      const ok = await api.noteUndo(currentEntry.file, a === 'redo').catch((e) => (say(String(e), true), false))
      if (ok) await reloadNotes(picked)
      say(ok ? t(a === 'undo' ? 'edit.undone' : 'edit.redone') : t(a === 'undo' ? 'edit.nothingUndo' : 'edit.nothingRedo'))
      return
    }
    if (a === 'lyric') return startLyric()
    if (a === 'time') return askTime()
    if (a === 'play') {
      if (picked) await seekMeasure(picked.measure)
      if (!playing) await toggle()
      return
    }
    if (!picked) {
      const first = firstOf(opened.musicxml, 0, 0)
      if (first) await pick(first)
      return
    }
    const to = move(opened.musicxml, picked, a)
    if (to) return pick(to)
    if (['next', 'prev', 'bar-next', 'bar-prev', 'part-up', 'part-down'].includes(a)) return
    const info = noteInfo(opened.musicxml, picked)
    if (!info) return
    if (transposedView) return say(t('edit.transposed'), true)
    const edit = editFor(a, info)
    if (!edit) return say(t('edit.cannot'), true)
    await correct(edit)
  }
  // Phase 3: lyrics, typed note by note as in the notation programs: Space
  // or Enter goes to the next note, a hyphen joins the syllable to the next.
  let lyricOn = $state(false)
  let lyricText = $state('')
  let lyricVerse = $state(1)
  let lyricJoined = false
  let lyricInput: HTMLInputElement | undefined = $state()
  async function startLyric() {
    if (!picked || !opened) return
    const i = noteInfo(opened.musicxml, picked)
    if (!i || i.rest) return say(t('edit.lyricRest'), true)
    lyricOn = true
    lyricText = i.lyric
    const prev = move(opened.musicxml, picked, 'prev')
    const pi = prev ? noteInfo(opened.musicxml, prev) : null
    lyricJoined = !!pi && ['begin', 'middle'].includes(pi.syllabic)
    await tick()
    lyricInput?.focus()
    // Typing replaces what is there (a misread syllable); arrows keep it.
    lyricInput?.select()
  }
  async function saveLyric(hyphen: boolean) {
    if (!picked || !opened || !currentEntry) return
    const text = lyricText.trim().replace(/-+$/, '')
    const syllabic = !text ? null : hyphen ? (lyricJoined ? 'middle' : 'begin') : lyricJoined ? 'end' : 'single'
    const here = picked
    // The next note that can carry a syllable (rests are skipped).
    let to = move(opened.musicxml, here, 'next')
    while (to && noteInfo(opened.musicxml, to)?.rest) to = move(opened.musicxml, to, 'next')
    try {
      await api.noteLyric(currentEntry.file, here.part, here.measure, here.note, lyricVerse, text, syllabic)
      lyricJoined = !!text && hyphen
      await reloadNotes(to ?? here)
      lyricText = picked && opened ? (noteInfo((opened as Opened).musicxml, picked)?.lyric ?? '') : ''
      if (!to) lyricOn = false
      await tick()
      lyricInput?.select()
    } catch (e) {
      say(String(e), true)
    }
  }
  function onLyricKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault()
      lyricOn = false
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      saveLyric(false)
    } else if (e.key === '-') {
      e.preventDefault()
      saveLyric(true)
    }
  }
  async function askTime() {
    if (!picked || !pickedInfo) return
    const v = await ask(t('edit.timeAsk', { bar: pickedInfo.number }), '4/4')
    if (v == null) return
    const m = v.trim().match(/^(\d{1,2})\s*\/\s*(\d{1,2})$/)
    if (!m) return say(t('edit.timeBad'), true)
    await correct(`time:${m[1]}:${m[2]}`)
  }
  async function restoreOriginal() {
    if (!currentEntry) return
    const ok = await api.noteOriginal(currentEntry.file).catch(() => false)
    if (ok) await reloadNotes(picked)
    say(ok ? t('edit.restored') : t('edit.noOriginal'))
  }
  // The reader's conductor row and Conductor menu.
  $effect(() => {
    const can: ConductorAction[] = ['instructions', 'choir', 'members', 'groups', 'code', 'choirs', 'settings']
    if (opened?.musicxml && currentEntry?.user) can.push('edit-notes')
    if (opened?.musicxml) can.push('staves')
    if (setCtx) can.push('publish', 'rehearsal')
    conductorMenu(can)
  })
  onConductor(async (a) => {
    if (!opened || !currentEntry) return
    if (a === 'edit-notes') await startEditing(!correcting)
    else if (a === 'staves') await openStaves(currentEntry.file)
    else if (a === 'instructions') insOpen = true
    else if (a === 'publish' && setCtx) say(await publishSet(setCtx.list))
    else {
      // Choir, settings and rehearsal notes live on the library pages.
      close()
      await tick()
      runConductor(a)
    }
  })

  async function setTranspose(n: number) {
    if (!settings || !currentEntry) return
    settings.transpose = Math.max(-12, Math.min(12, n))
    persist()
    const keepSet = setCtx
    await open(currentEntry, opened?.choir === 'auto' ? undefined : opened?.choir, keepSet)
  }

  async function toggleHidden(i: number) {
    if (!settings || !opened) return
    const h = new Set(settings.hidden_parts)
    if (h.has(i)) h.delete(i)
    else if (h.size < parts.length - 1) h.add(i)
    settings.hidden_parts = [...h].sort((a, b) => a - b)
    persist()
    lastSize = ''
    if (view === 'notation') await relayout()
    else if (scoreEl) await relayout()
    else {
      const w = Math.max(600, window.innerWidth - (mixerOpen ? 320 : 0))
      const h2 = Math.max(600, window.innerHeight - 140)
      engraved = await engrave(notationXml(), w, h2, noteZoom)
    }
  }

  function setPageMode(m: PageMode) {
    pageMode = m
    localStorage.setItem('cantor.pageMode', m)
  }

  // PERF-06: tapping the right/left side moves one bar instead of a page.
  let barTaps = $state(localStorage.getItem('cantor.barTaps') === '1')
  // PERF-05: swipe left/right turns the page (on by default).
  let swipeTurns = $state(localStorage.getItem('cantor.swipe') !== '0')
  function setBarTaps(v: boolean) {
    barTaps = v
    localStorage.setItem('cantor.barTaps', v ? '1' : '0')
  }
  function setSwipe(v: boolean) {
    swipeTurns = v
    localStorage.setItem('cantor.swipe', v ? '1' : '0')
  }
  /** One bar forward or back (written measures), the page follows. */
  async function stepBar(d: number) {
    if (!opened) return
    const last = Math.max(0, ...opened.measures.map((m) => m[1]))
    const from = playingMeasure < 0 ? (d > 0 ? -1 : 0) : playingMeasure
    const to = Math.min(last, Math.max(0, from + d))
    await seekMeasure(to)
  }
  /** Swipe: is there a page that way in the view that is showing? */
  function canSwipe(d: number): boolean {
    const p = shownPage
    return d > 0 ? p.page < p.pages : p.page > 1
  }
  /** Swipe: a whole page in the view that is showing. */
  function swipePage(d: number) {
    if (view === 'pdf' && pdfView) pdfView.turnPage(d)
    else turn(d)
  }
  // Test hooks for the UI harness (no effect in the app).
  if (typeof window !== 'undefined') {
    const w = window as unknown as Record<string, unknown>
    w.__seekBar = (m: number) => seekMeasure(m)
    w.__playingBar = () => playingMeasure
    w.__gotoPage = (p: number) => gotoPage(p)
  }

  async function savePreset() {
    if (!settings) return
    const name = await ask(t('mix.presetName'), t('mix.default', { n: settings.presets.length + 1 }))
    if (!name) return
    settings.presets.push({ name, strips: strips.map((s) => ({ ...s, volume_db: s.volume_db === -Infinity ? -1000 : s.volume_db })) })
    persist()
  }

  async function applyCustom(i: number) {
    const p = settings?.presets[i]
    if (!p) return
    for (let c = 0; c < strips.length && c < p.strips.length; c++) {
      const st = p.strips[c]
      strips[c] = { volume_db: st.volume_db <= -40 ? -Infinity : st.volume_db, mute: st.mute, solo: st.solo }
      await api.setChannel(c, { volumeDb: st.volume_db, mute: st.mute, solo: st.solo })
    }
    persist()
  }

  async function removePreset(i: number) {
    settings?.presets.splice(i, 1)
    persist()
  }

  async function stepSet(d: number) {
    if (!setCtx) return
    const items = setCtx.list.items
    for (let i = setCtx.index + d; i >= 0 && i < items.length; i += d) {
      const it = items[i]
      if (it.kind !== 'score') continue
      const s = scores.find((x) => x.file === it.score)
      if (s) {
        await open(s, undefined, { list: setCtx.list, index: i })
        return
      }
    }
  }

  let scoreEl: HTMLDivElement | undefined = $state()
  /** ANN-04: bars of the engraved page as boxes in fractions of the score
   *  pane (page = notation page), so notes drawn on the notation are anchored
   *  to bars and follow them through re-layout. */
  let notationBoxes: (Box | null)[] = $state([])
  let paneSize = $state({ w: 0, h: 0 })
  function measureNotation() {
    if (!scoreEl || !engraved) return
    const host = scoreEl.getBoundingClientRect()
    paneSize = { w: host.width, h: host.height }
    const out: (Box | null)[] = []
    for (const [i, loc] of engraved.measurePage) {
      out[i] = null
      if (loc.page !== page) continue
      const g = scoreEl.querySelector(`g.measure[data-id="${CSS.escape(loc.id)}"]`) as SVGGElement | null
      if (!g) continue
      // Staff lines span the whole bar; notes and lyrics can stick out.
      const staves = g.querySelectorAll('g.staff')
      let r = g.getBoundingClientRect()
      if (staves.length) {
        const rs = [...staves].map((st) => st.getBoundingClientRect())
        const top = Math.min(...rs.map((q) => q.top))
        const bottom = Math.max(...rs.map((q) => q.bottom))
        r = new DOMRect(r.left, top, r.width, bottom - top)
      }
      if (r.width < 1 || r.height < 1) continue
      out[i] = {
        page,
        x: (r.left - host.left) / host.width,
        y: (r.top - host.top) / host.height,
        w: r.width / host.width,
        h: r.height / host.height,
      }
    }
    notationBoxes = out
  }
  $effect(() => {
    // Re-measure whenever a page is rendered.
    void svg
    void page
    tick().then(() => requestAnimationFrame(measureNotation))
  })
  let currentMeasure = -1
  let poll: number | undefined

  onMount(async () => {
    listenConductorMenu()
    try {
      scores = await api.listScores().finally(() => (started = true))
      listen<ConvEvent>('convert', (ev) => onConvert(ev.payload))
      api.convertStatus().then((st) => {
        if (!st) return
        conv.available = st[0]
        for (const id of st[1]) conv.busy[id] ??= t('conv.queued')
      }).catch(() => {})
      // Files shared to Cantor from other apps (share sheet, AirDrop, Files).
      listen<string[]>('library-changed', async (ev) => {
        scores = await api.listScores()
        const added = ev.payload ?? []
        notice = added.length ? t('lib.imported', { n: added.length }) : ''
        // A single shared score opens straight away.
        if (added.length === 1) {
          const s = scores.find((x) => x.file === added[0])
          if (s) await open(s)
        }
      })
      // Demo/test hook: auto-open a score whose title contains this text,
      // set at build time (VITE_OPEN) or via ?open= in the URL.
      const want =
        new URLSearchParams(location.search).get('open') ?? import.meta.env.VITE_OPEN
      const hit = want && scores.find((s) => s.title.toLowerCase().includes(want.toLowerCase()))
      if (hit) await open(hit)
      if (hit && import.meta.env.VITE_AUTOPLAY) await toggle()
      // NFR-03 device self-test (only when the app was launched for it).
      api.perfSelftest().then((ms) => {
        if (ms != null) import('./lib/perfrun').then((m) => m.perfRun(ms)).catch((e) => api.perfMark(`perf error ${e}`, 0))
      }).catch(() => {})
    } catch (e) {
      error = String(e)
    }
  })

  function fmt(s: number) {
    const m = Math.floor(s / 60)
    const r = Math.floor(s % 60)
    return `${m}:${r.toString().padStart(2, '0')}`
  }

  let openSeq = 0
  async function open(entry: ScoreEntry, choir?: string, set?: { list: Setlist; index: number }) {
    const seq = ++openSeq
    const tOpen = globalThis.performance.now()
    error = ''
    loading = t('read.opening', { title: entry.title })
    try {
      await stopPolling()
      setCtx = set ?? null
      if (currentEntry?.file !== entry.file || !settings) {
        settings = await api.scoreSettings(entry.file).catch(() => null)
      }
      currentEntry = entry
      pageZooms = loadZooms(entry.file)
      applyPageZoom()
      if (!choir && settings && settings.choir !== 'auto') choir = settings.choir
      if (settings && choir) settings.choir = choir as ScoreSettings['choir']
      const o = await api.openScore(entry.file, choir, settings?.transpose ?? 0, settings?.concert_pitch ?? false)
      // A later open() started meanwhile: it wins, this one must not
      // overwrite it with an older state of the piece.
      if (seq !== openSeq) return
      opened = o
      parts = opened.musicxml ? partNames(opened.musicxml) : []
      maybeShowHint()
      await loadInstructions(entry.file)
      // Show the director's words when there are any for this piece, its
      // set item or the set (the first piece of a set).
      const it = set?.list.items[set.index]
      // Not on a phone: it would cover the music (the ℹ︎ dot shows there is text).
      // Not while the conductor edits notes: an edit reopens the piece and
      // the panel would cover the editor's bar.
      insOpen =
        !phone &&
        !fullEditor &&
        !!ins &&
        (!!ins.text.trim() || !!ins.notes?.some((n) => n.score) || (it?.kind === 'score' && !!it.note?.trim()) || (conductorContentVisible(set?.list) && !!set?.list.instructions?.trim() && set!.index === set.list.items.findIndex((x) => x.kind === 'score')))
      strips = opened.channels.map(() => ({ volume_db: 0, mute: false, solo: false }))
      mine = null
      view = opened.pdf_url ? 'pdf' : 'notation'
      if (settings) {
        if (settings.view === 'notation' || !opened.pdf_url) view = opened.musicxml ? (opened.pdf_url ? settings.view : 'notation') : 'pdf'
        if (settings.strips.length === opened.channels.length) {
          for (let c = 0; c < strips.length; c++) {
            const st = settings.strips[c]
            strips[c] = { volume_db: st.volume_db <= -40 ? -Infinity : st.volume_db, mute: st.mute, solo: st.solo }
            if (st.volume_db !== 0 || st.mute || st.solo)
              api.setChannel(c, { volumeDb: st.volume_db, mute: st.mute, solo: st.solo })
          }
        }
        if (settings.my_part !== null && settings.my_part < strips.length) mine = settings.my_part
      }
      // SET-03: no own choice yet: the part the director gave this member.
      if (mine === null && hintedPart >= 0) mine = hintedPart
      annotating = false
      annLayer = 0
      ann = await openAnnotations(entry.file).catch(() => null)
      loopPick = 'off'
      loopA = null
      loopB = null
      if (metronome || countIn) api.setClick({ metronome, countIn })
      playingMeasure = -1
      playing = false
      position = 0
      tempo = settings?.tempo_percent ?? 100
      if (tempo !== 100 && opened.channels.length) api.setTempo(tempo / 100)
      if (!opened.musicxml) {
        // PDF only: show the page, no notation; a backing track still plays.
        engraved = null
        svg = ''
        if (opened.channels.length) startPolling()
        return
      }
      loading = t('read.engraving')
      await tick()
      // In PDF view the notation pane is not mounted: size from the window.
      const w = scoreEl?.clientWidth ?? Math.max(600, window.innerWidth - (mixerOpen ? 320 : 0))
      const h = scoreEl?.clientHeight ?? Math.max(600, window.innerHeight - 140)
      const tEngrave = globalThis.performance.now()
      engraved = await engrave(notationXml(), w, h, noteZoom)
      api.perfMark(`engrave ${entry.title} (${engraved.pages} pages, ${opened.measures.length} bars)`, globalThis.performance.now() - tEngrave).catch(() => {})
      lastSize = `${w}x${h}`
      page = 1
      currentMeasure = -1
      svg = engraved.render(1)
      await tick()
      api.perfMark(`first page ${entry.title}`, globalThis.performance.now() - tOpen).catch(() => {})
      if (opened.channels.length) startPolling()
    } catch (e) {
      if (seq === openSeq) error = String(e)
    } finally {
      if (seq === openSeq) loading = ''
    }
  }

  function close() {
    persist()
    insOpen = false
    // The menu belongs to the piece that is left; the next one opens clean.
    moreOpen = false
    setCtx = null
    stopPolling()
    api.pause().catch(() => {})
    opened = null
    engraved = null
    svg = ''
  }

  async function stopPolling() {
    if (poll) clearInterval(poll)
    poll = undefined
  }

  function startPolling() {
    stopPolling()
    poll = setInterval(async () => {
      try {
        const st = await api.status()
        playing = st.playing
        position = st.position
        // PERF-04: page turns from the backing track's markers.
        for (const p of st.turns ?? []) gotoPage(p)
        updateCursor()
      } catch {
        /* score closed */
      }
    }, 80) as unknown as number
  }

  /** Written measure sounding at `position` (repeats unfolded by the core). */
  function measureAt(t: number): number {
    if (!opened) return -1
    const ms = opened.measures
    let lo = 0
    let hi = ms.length - 1
    let found = -1
    while (lo <= hi) {
      const mid = (lo + hi) >> 1
      if (ms[mid][0] <= t + 1e-6) {
        found = mid
        lo = mid + 1
      } else hi = mid - 1
    }
    return found < 0 ? -1 : ms[found][1]
  }

  async function updateCursor() {
    playingMeasure = measureAt(position)
    if (!engraved || view !== 'notation') return
    const m = measureAt(position)
    if (m === currentMeasure) return
    currentMeasure = m
    const loc = engraved.measurePage.get(m)
    if (!loc) return
    if (follow && loc.page !== page) {
      page = loc.page
      svg = engraved.render(page)
      await tick()
    }
    highlight(loc.id)
  }

  /** Tint the playing measure and draw a band behind it (PLAY-08 cursor). */
  function highlight(id: string) {
    scoreEl?.querySelectorAll('.playing').forEach((el) => el.classList.remove('playing'))
    scoreEl?.querySelectorAll('rect.cursor').forEach((el) => el.remove())
    const el = scoreEl?.querySelector(`g.measure[data-id="${CSS.escape(id)}"]`) as SVGGElement | null
    if (!el) return
    el.classList.add('playing')
    try {
      const b = el.getBBox()
      const r = document.createElementNS('http://www.w3.org/2000/svg', 'rect')
      r.setAttribute('class', 'cursor')
      r.setAttribute('x', String(b.x - 40))
      r.setAttribute('y', String(b.y - 40))
      r.setAttribute('width', String(b.width + 80))
      r.setAttribute('height', String(b.height + 80))
      r.setAttribute('rx', '60')
      el.parentNode?.insertBefore(r, el)
    } catch {
      /* not rendered yet */
    }
  }

  async function toggle() {
    if (playing) await api.pause()
    else await api.play()
    playing = !playing
  }

  async function toStart() {
    await api.seek(0)
    position = 0
    currentMeasure = -1
    if (engraved && page !== 1) {
      page = 1
      svg = engraved.render(1)
    }
    updateCursor()
  }

  async function scrub(e: Event) {
    const v = Number((e.target as HTMLInputElement).value)
    await api.seek(v)
    position = v
    updateCursor()
  }

  /** Tap a measure in the score to play from there. */
  async function tapScore(e: MouseEvent) {
    if (!opened || !engraved) return
    if (correcting) {
      // Nearest note head to the tap (glyphs are thin and the tap target is
      // often the staff or the page, not the note itself).
      let el = (e.target as Element).closest('[data-id^="cn-"]')
      if (!el && scoreEl) {
        let best = 28 * 28 // within 28 px
        for (const n of scoreEl.querySelectorAll('g.note[data-id^="cn-"], g.rest[data-id^="cn-"], g.mRest[data-id^="cn-"]')) {
          const r = n.getBoundingClientRect()
          const dx = Math.max(r.left - e.clientX, 0, e.clientX - r.right)
          const dy = Math.max(r.top - e.clientY, 0, e.clientY - r.bottom)
          const d = dx * dx + dy * dy
          if (d < best) {
            best = d
            el = n
          }
        }
      }
      const id = el?.getAttribute('data-id') ?? null
      const a = noteAddress(id)
      picked = a && id ? { ...a, id } : null
      markPicked()
      if (fullEditor && a) scoreEl?.focus({ preventScroll: true })
      return
    }
    const g = (e.target as Element).closest('g.measure')
    if (!g) return
    const id = g.getAttribute('data-id') ?? g.id
    let written = -1
    for (const [i, loc] of engraved.measurePage) if (loc.id === id) written = i
    if (written >= 0) await seekMeasure(written)
  }

  async function setTempo(e: Event) {
    tempo = Number((e.target as HTMLInputElement).value)
    await api.setTempo(tempo / 100)
    persist()
  }

  function turn(d: number) {
    if (!engraved) return
    const p = Math.min(engraved.pages, Math.max(1, page + d))
    if (p !== page) {
      page = p
      svg = engraved.render(p)
      tick().then(() => {
        const loc = engraved?.measurePage.get(currentMeasure)
        if (loc) highlight(loc.id)
      })
    }
  }

  async function setMute(i: number) {
    strips[i].mute = !strips[i].mute
    await api.setChannel(i, { mute: strips[i].mute })
    persist()
  }

  async function setSolo(i: number) {
    strips[i].solo = !strips[i].solo
    await api.setChannel(i, { solo: strips[i].solo })
    persist()
  }

  async function setVolume(i: number, e: Event) {
    const v = Number((e.target as HTMLInputElement).value)
    strips[i].volume_db = v <= -40 ? -Infinity : v
    await api.setChannel(i, { volumeDb: v <= -40 ? -1000 : v })
    persist()
  }

  async function preset(p: 'my_part' | 'without_me' | 'balanced') {
    if (p !== 'balanced' && mine === null) return
    strips = await api.applyPreset(p, mine ?? undefined)
    persist()
  }

  async function changeChoir(e: Event) {
    if (!opened) return
    const v = (e.target as HTMLSelectElement).value
    if (settings) settings.choir = v as ScoreSettings['choir']
    persist()
    if (currentEntry) await open(currentEntry, v === 'auto' ? undefined : v, setCtx ?? undefined)
  }

  function roleClass(c: ChannelInfo) {
    return c.role.toLowerCase()
  }

  /** Play from the first time a written measure sounds (repeats unfolded). */
  async function seekMeasure(written: number) {
    if (loopPick === 'a') {
      loopA = written
      loopB = null
      loopPick = 'b'
      markLoop()
      return
    }
    if (loopPick === 'b' && loopA !== null) {
      loopB = written
      loopPick = 'off'
      const [a, b] = [Math.min(loopA, written), Math.max(loopA, written)]
      loopA = a
      loopB = b
      await api.setLoop(a, b)
      markLoop()
      return
    }
    const first = opened?.measures.find((m) => m[1] === written)
    if (!first) return
    await api.seek(first[0])
    position = first[0]
    currentMeasure = -1
    updateCursor()
  }

  async function toggleLoop() {
    if (loopPick !== 'off' || loopB !== null) {
      loopPick = 'off'
      loopA = null
      loopB = null
      await api.setLoop()
      markLoop()
    } else {
      loopPick = 'a'
    }
  }

  /** Outline the loop's bars in the notation view. */
  function markLoop() {
    scoreEl?.querySelectorAll('g.measure.inloop').forEach((el) => el.classList.remove('inloop'))
    if (!engraved || loopA === null) return
    const b = loopB ?? loopA
    for (let m = loopA; m <= b; m++) {
      const loc = engraved.measurePage.get(m)
      if (loc) scoreEl?.querySelector(`g.measure[data-id="${CSS.escape(loc.id)}"]`)?.classList.add('inloop')
    }
  }

  // PLAY-11: a saved choice the platform cannot write falls back to its first format.
  const formats = exportFormats()
  const savedFormat = localStorage.getItem('cantor.audioFormat') as 'm4a' | 'wav' | null
  let audioFormat: 'm4a' | 'wav' = $state(savedFormat && formats.includes(savedFormat) ? savedFormat : formats[0])
  async function exportAudio(what: 'mix' | 'parts') {
    exportOpen = false
    exporting = what === 'mix' ? t('tr.exportingMix') : t('tr.exportingParts')
    try {
      const names = await api.exportAudio(what, audioFormat)
      exporting = t('tr.exported', { n: names.length })
    } catch (e) {
      exporting = t('tr.exportFailed', { e: String(e) })
    }
    setTimeout(() => (exporting = ''), 6000)
  }

  async function shareItem(kind: 'pdf' | '4sc') {
    exportOpen = false
    if (!currentEntry) return
    try {
      exporting = t('share.done', { name: await api.exportItem(kind, currentEntry.file) })
    } catch (e) {
      exporting = t('share.failed', { e: String(e) })
    }
    setTimeout(() => (exporting = ''), 6000)
  }

  async function toggleMetronome() {
    metronome = !metronome
    await api.setClick({ metronome })
  }

  async function toggleCountIn() {
    countIn = !countIn
    await api.setClick({ countIn })
  }

  /** Re-engrave for the current pane size (rotation, mixer shown/hidden),
   *  keeping the playing measure in view. */
  let relayoutTimer: number | undefined
  let lastSize = ''
  function scheduleRelayout() {
    clearTimeout(relayoutTimer)
    relayoutTimer = setTimeout(relayout, 150) as unknown as number
  }
  async function relayout() {
    if (!opened || !scoreEl || view !== 'notation') return
    const w = scoreEl.clientWidth
    const h = scoreEl.clientHeight
    const key = `${w}x${h}`
    if (key === lastSize || w < 200) return
    lastSize = key
    engraved = await engrave(notationXml(), w, h, noteZoom)
    const loc = engraved.measurePage.get(currentMeasure >= 0 ? currentMeasure : 0)
    page = loc?.page ?? 1
    svg = engraved.render(page)
    await tick()
    if (loc && currentMeasure >= 0) highlight(loc.id)
    if (correcting) {
      // Keep the selected note in view and marked (COND-22).
      if (picked && fullEditor) await pick(picked)
      markPicked()
      markBars()
    }
  }

  $effect(() => {
    if (!scoreEl) return
    const ro = new ResizeObserver(scheduleRelayout)
    ro.observe(scoreEl)
    return () => ro.disconnect()
  })

  async function switchView(v: 'pdf' | 'notation') {
    view = v
    persist()
    currentMeasure = -1
    if (v === 'notation' && engraved) {
      await tick()
      svg = engraved.render(page)
      await tick()
      updateCursor()
    }
  }

  /** PERF-02: Bluetooth page turners (AirTurn, PageFlip, ...) are
   *  keyboards; each key maps to an action the user can change. */
  type PedalAction = 'next' | 'prev' | 'play' | 'none'
  const pedalKeys = ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'PageDown', 'PageUp', 'Space', 'Enter']
  const defaultPedals: Record<string, PedalAction> = {
    ArrowRight: 'next',
    ArrowDown: 'next',
    PageDown: 'next',
    ArrowLeft: 'prev',
    ArrowUp: 'prev',
    PageUp: 'prev',
    Space: 'play',
    Enter: 'none',
  }
  let pedals: Record<string, PedalAction> = $state(
    (() => {
      try {
        return { ...defaultPedals, ...JSON.parse(localStorage.getItem('cantor.pedals') ?? '{}') }
      } catch {
        return { ...defaultPedals }
      }
    })(),
  )
  let pedalsOpen = $state(false)
  function setPedal(key: string, a: PedalAction) {
    pedals[key] = a
    localStorage.setItem('cantor.pedals', JSON.stringify(pedals))
  }

  // PERF-01: performance mode hides everything but the music and makes the
  // left/right halves of the screen page-turn zones; editing is locked.
  let performance = $state(false)  // PERF-07: false = Practice mode

  let pdfView: { turn: (d: number) => void; turnPage: (d: number) => void; goto: (p: number) => void; pageInfo: () => { page: number; pages: number }; peek: (d: number) => ReturnType<NonNullable<import('./lib/swipe').SwipeOpts['peek']>> } | undefined = $state()
  /** PERF-07: shown PDF page and count (for the performance bar). */
  let pdfPage = $state({ page: 1, pages: 1 })

  // VIEW-09: zoom on a computer (an iPad pinches the page itself). The
  // original page and the notation each have their own: the page is drawn
  // bigger and scrolls, the notation is laid out again with bigger notes.
  const ZOOM_STEP = 1.25
  const zoomMod = /Macintosh/.test(navigator.userAgent) ? '⌘' : 'Ctrl+'
  const ZOOM_MAX = { pdf: 4, note: 3 }
  const ZOOM_MIN = 0.5
  let pdfZoom = $state(1)
  let noteZoom = $state(1)
  /** What the page is drawn at: follows `pdfZoom` once a pinch pauses. */
  let pdfZoomDrawn = $state(1)
  let zoomTimer = 0
  type ZoomPane = 'pdf' | 'note'
  // VIEW-10: what the user chose for each page of the open score, kept on
  // this device: a number of systems to show, or a plain zoom.
  let pageZooms: PageZooms = $state({})
  const pageChoice = $derived(zoomFor(pageZooms, pdfPage.page))
  const pdfSystems = $derived(pageChoice && 'systems' in pageChoice ? pageChoice.systems : 0)
  /** The zoom the page is drawn at (told by the page view). */
  let pdfShown = $state(1)
  /** The page in view has its own zoom: use it. */
  function applyPageZoom() {
    const c = zoomFor(pageZooms, pdfPage.page)
    const z = c && 'zoom' in c ? c.zoom : 1
    clearTimeout(zoomTimer)
    pdfZoom = z
    pdfZoomDrawn = z
  }
  function choosePage(c: PageZooms[number]) {
    pageZooms = { ...pageZooms, [pdfPage.page]: c }
    if (currentEntry) saveZooms(currentEntry.file, pageZooms)
  }
  /** 1 to 3 systems on this page (and on from it), or 0 for the whole page. */
  function setSystems(n: number) {
    if (n === 1 || n === 2 || n === 3) choosePage({ systems: n })
    else if (pageChoice) choosePage({ zoom: 1 })
    applyPageZoom()
  }
  /** Systems can be shown: the single page view of a page with known bars. */
  const canFocus = $derived(!!opened?.measure_boxes?.length && (pageMode === 'single' || (performance && pageMode === 'scroll')))
  /** The pane the buttons and keys zoom: the one being read or edited. */
  const zoomPane = $derived<ZoomPane>(view === 'pdf' && !splitEdit && opened?.pdf_url ? 'pdf' : 'note')
  const zoomNow = $derived(zoomPane === 'pdf' ? (pdfSystems ? pdfShown : pdfZoom) : noteZoom)
  const zoomOf = (pane: ZoomPane) => (pane === 'pdf' ? (pdfSystems ? pdfShown : pdfZoom) : noteZoom)
  function setZoom(pane: ZoomPane, z: number) {
    z = Math.round(Math.min(ZOOM_MAX[pane], Math.max(ZOOM_MIN, z)) * 100) / 100
    if (Math.abs(z - 1) < 0.03) z = 1
    clearTimeout(zoomTimer)
    if (pane === 'pdf') {
      const was = pageChoice
      if (was ? 'zoom' in was && was.zoom === z : z === 1) return
      choosePage({ zoom: z })
      pdfZoom = z
      zoomTimer = setTimeout(() => (pdfZoomDrawn = z), 60) as unknown as number
    } else {
      if (z === noteZoom) return
      noteZoom = z
      zoomTimer = setTimeout(() => {
        lastSize = ''
        relayout()
      }, 120) as unknown as number
    }
  }
  /** One step on the 25 % ladder (100, 125, 156, ...). */
  function zoomStep(pane: ZoomPane, d: number) {
    const z = zoomOf(pane)
    const n = Math.round(Math.log(z) / Math.log(ZOOM_STEP)) + d
    setZoom(pane, Math.pow(ZOOM_STEP, n))
  }
  function paneOf(e: Event): ZoomPane | null {
    const el = (e.target as Element | null)?.closest?.('.score')
    return el ? (el.classList.contains('pdf') ? 'pdf' : 'note') : null
  }
  /** Ctrl/Cmd with the wheel, which is also what a trackpad pinch sends in
   *  WebView2; WKWebView on the Mac sends gesture events instead. */
  function zoomGestures(node: HTMLElement) {
    if (!desktop) return
    const wheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return
      const pane = paneOf(e)
      if (!pane) return
      e.preventDefault()
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
      setZoom(pane, zoomOf(pane) * Math.exp(-dy * 0.01))
    }
    let from = 1
    const gstart = (e: Event) => {
      const pane = paneOf(e)
      if (!pane) return
      e.preventDefault()
      from = zoomOf(pane)
    }
    const gchange = (e: Event) => {
      const pane = paneOf(e)
      if (!pane) return
      e.preventDefault()
      setZoom(pane, from * ((e as Event & { scale?: number }).scale ?? 1))
    }
    node.addEventListener('wheel', wheel, { passive: false })
    node.addEventListener('gesturestart', gstart)
    node.addEventListener('gesturechange', gchange)
    // Space with a mouse drag moves a page that is bigger than its pane,
    // as in drawing programs. Caught first, so it is neither a page turn
    // nor a tap on a bar.
    let pan: { host: HTMLElement; x: number; y: number; left: number; top: number; id: number } | null = null
    const pdown = (e: PointerEvent) => {
      if (!spaceHeld || e.button !== 0) return
      const host = (e.target as Element | null)?.closest?.('.score.pdf')?.querySelector<HTMLElement>('.pdfhost')
      if (!host) return
      e.preventDefault()
      e.stopPropagation()
      pan = { host, x: e.clientX, y: e.clientY, left: host.scrollLeft, top: host.scrollTop, id: e.pointerId }
      spacePanned = true
      panning = true
      node.setPointerCapture?.(e.pointerId)
    }
    const pmove = (e: PointerEvent) => {
      if (!pan || e.pointerId !== pan.id) return
      e.stopPropagation()
      pan.host.scrollTo({ left: pan.left - (e.clientX - pan.x), top: pan.top - (e.clientY - pan.y) })
    }
    const pup = (e: PointerEvent) => {
      if (!pan || e.pointerId !== pan.id) return
      e.stopPropagation()
      pan = null
      panning = false
      node.releasePointerCapture?.(e.pointerId)
      // The click that ends the drag is not a tap on a bar.
      const eat = (c: Event) => (c.stopPropagation(), c.preventDefault())
      node.addEventListener('click', eat, { capture: true, once: true })
      setTimeout(() => node.removeEventListener('click', eat, { capture: true }), 0)
    }
    node.addEventListener('pointerdown', pdown, { capture: true })
    node.addEventListener('pointermove', pmove, { capture: true })
    node.addEventListener('pointerup', pup, { capture: true })
    node.addEventListener('pointercancel', pup, { capture: true })
    return {
      destroy() {
        node.removeEventListener('wheel', wheel)
        node.removeEventListener('gesturestart', gstart)
        node.removeEventListener('gesturechange', gchange)
        node.removeEventListener('pointerdown', pdown, { capture: true })
        node.removeEventListener('pointermove', pmove, { capture: true })
        node.removeEventListener('pointerup', pup, { capture: true })
        node.removeEventListener('pointercancel', pup, { capture: true })
      },
    }
  }
  /** VIEW-09: Space is held (it may become a drag of the page). */
  let spaceHeld = $state(false)
  let spacePanned = false
  let panning = $state(false)
  /** Is the original page bigger than its pane right now? */
  function pdfScrolls(): boolean {
    const h = pdfPane?.querySelector('.pdfhost')
    return !!h && (h.scrollWidth > h.clientWidth + 1 || h.scrollHeight > h.clientHeight + 1)
  }
  /** Ctrl/Cmd with + (also =), - and 0. */
  function zoomKey(e: KeyboardEvent): boolean {
    if (!desktop || !(e.ctrlKey || e.metaKey) || e.altKey) return false
    const d = e.key === '+' || e.key === '=' ? 1 : e.key === '-' || e.key === '_' ? -1 : e.key === '0' ? 0 : null
    if (d === null) return false
    e.preventDefault()
    if (d === 0) setZoom(zoomPane, 1)
    else zoomStep(zoomPane, d)
    return true
  }
  /** The page and count of whichever view is showing. */
  let shownPage = $derived(view === 'pdf' && opened?.pdf_url ? pdfPage : { page, pages: engraved?.pages ?? 1 })
  /** Score items of the open setlist, in order: [item index, title]. */
  let setPieces = $derived(
    setCtx
      ? setCtx.list.items
          .map((it, i) => [i, it.kind === 'score' ? scores.find((x) => x.file === it.score) : undefined] as const)
          .filter((x): x is readonly [number, ScoreEntry] => !!x[1])
          .map(([i, s]) => [i, s.title] as const)
      : [],
  )
  let pieceNo = $derived(setCtx ? setPieces.findIndex(([i]) => i === setCtx!.index) : -1)
  async function gotoPiece(itemIndex: number) {
    if (!setCtx) return
    const it = setCtx.list.items[itemIndex]
    const s = it?.kind === 'score' ? scores.find((x) => x.file === it.score) : undefined
    if (s) await open(s, undefined, { list: setCtx.list, index: itemIndex })
  }
  function setPerformance(on: boolean) {
    performance = on
    if (on) {
      mixerOpen = false
      annotating = false
      moreOpen = false
      insOpen = false
    }
  }
  function gotoPage(p: number) {
    if (view === 'pdf' && pdfView) pdfView.goto(p)
    else if (engraved && p >= 1 && p <= engraved.pages && p !== page) {
      page = p
      svg = engraved.render(p)
    }
  }
  function currentPage(): number {
    return view === 'pdf' && pdfView ? pdfView.pageInfo().page : page
  }
  function turnAny(d: number) {
    if (view === 'pdf' && pdfView) pdfView.turn(d)
    else turn(d)
  }

  function onKey(e: KeyboardEvent) {
    if (!opened) return
    const target = e.target as HTMLElement | null
    if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return
    if (zoomKey(e)) return
    // VIEW-09: on a computer, Space over a page that scrolls waits for its
    // release: with a mouse drag in between it moved the page, and without
    // one it does what Space always does.
    if (desktop && e.code === 'Space' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && (spaceHeld || pdfScrolls())) {
      e.preventDefault()
      if (!e.repeat && !spaceHeld) {
        spaceHeld = true
        spacePanned = false
      }
      return
    }
    runKey(e)
  }
  function onKeyUp(e: KeyboardEvent) {
    if (e.code !== 'Space' || !spaceHeld) return
    spaceHeld = false
    if (!spacePanned && opened) runKey(e)
  }
  function runKey(e: KeyboardEvent) {
    if (!opened) return
    // COND-22: the note editor takes its keys first.
    if (fullEditor) {
      const a = actionOf(keymap, e)
      if (a) {
        e.preventDefault()
        editAction(a)
        return
      }
    }
    const action = pedals[e.code]
    if (!action || action === 'none') {
      if (e.code === 'Escape' && performance) setPerformance(false)
      return
    }
    e.preventDefault()
    if (action === 'next') turnAny(1)
    else if (action === 'prev') turnAny(-1)
    else if (action === 'play' && opened.channels.length) toggle()
  }
</script>

<svelte:window
  onkeydown={onKey}
  onkeyup={onKeyUp}
  onblur={() => (spaceHeld = false)}
  onresize={() => {
    vw = window.innerWidth
    vh = window.innerHeight
  }}
/>

{#if !opened}
  <Library
    {scores}
    bind:notice
    {error}
    {loading}
    onopen={(s, set) => open(s, undefined, set)}
    onrefresh={async () => {
      scores = await api.listScores()
    }}
  />
{:else}
  <main class="reader" class:performance class:phone class:landscape class:hidehead={!phoneHeader} class:hidemini={!phoneMini}>
    {#if performance}
      <!-- PERF-01: big turn zones, no editing. PERF-07: a small bar with
           the mode switch, pages and (from a setlist) pieces. -->
      <button class="turnzone left" onclick={() => (barTaps ? stepBar(-1) : turnAny(-1))} aria-label={barTaps ? t('read.prevBar') : t('read.prev')}></button>
      <button class="turnzone right" onclick={() => (barTaps ? stepBar(1) : turnAny(1))} aria-label={barTaps ? t('read.nextBar') : t('read.next')}></button>
      <div class="perfbar glass" role="toolbar" aria-label={t('perf.bar')}>
        <button class="perfexit" onclick={() => setPerformance(false)}>{t('mode.practice')}</button>
        <span class="sep" aria-hidden="true"></span>
        <button onclick={() => turnAny(-1)} disabled={shownPage.page <= 1} aria-label={t('perf.prevPage')}>‹</button>
        <label class="pp"
          ><span class="sr">{t('perf.gotoPage')}</span>
          <select value={String(shownPage.page)} onchange={(e) => gotoPage(Number((e.target as HTMLSelectElement).value))} aria-label={t('perf.gotoPage')}>
            {#each Array.from({ length: shownPage.pages }, (_, i) => i + 1) as n}
              <option value={String(n)}>{n} / {shownPage.pages}</option>
            {/each}
          </select></label
        >
        <button onclick={() => turnAny(1)} disabled={shownPage.page >= shownPage.pages} aria-label={t('perf.nextPage')}>›</button>
        {#if setCtx && setPieces.length > 1}
          <span class="sep" aria-hidden="true"></span>
          <button onclick={() => stepSet(-1)} disabled={pieceNo <= 0} aria-label={t('perf.prevPiece')}>«</button>
          <label class="piece"
            ><span class="sr">{t('perf.gotoPiece')}</span>
            <select value={String(setCtx.index)} onchange={(e) => gotoPiece(Number((e.target as HTMLSelectElement).value))} aria-label={t('perf.gotoPiece')}>
              {#each setPieces as [i, title], k}
                <option value={String(i)}>{k + 1}/{setPieces.length} {title}</option>
              {/each}
            </select></label
          >
          <button onclick={() => stepSet(1)} disabled={pieceNo >= setPieces.length - 1} aria-label={t('perf.nextPiece')}>»</button>
        {/if}
      </div>
    {/if}
    <nav class="top glass">
      <button class="icon" onclick={close} aria-label={t('read.library')}><Icon name="back" size={20} /> <span class="wide">{t('read.library')}</span></button>
      {#if setCtx}
        <button class="icon" onclick={() => stepSet(-1)} disabled={setCtx.index === 0} aria-label={t('read.prevScore')}>◀</button>
      {/if}
      <h2>{opened.title}{#if setCtx}<span class="setpos"> · {setCtx.list.name} {setCtx.index + 1}/{setCtx.list.items.length}</span>{/if}</h2>
      {#if setCtx}
        <button class="icon" onclick={() => stepSet(1)} disabled={setCtx.index >= setCtx.list.items.length - 1} aria-label={t('read.nextScore')}>▶</button>
      {/if}
      {#if opened.pdf_url && opened.musicxml && !phone}
        <div class="seg" role="group" aria-label={t('read.pageMode')}>
          <button class:on={view === 'pdf'} aria-pressed={view === 'pdf'} onclick={() => switchView('pdf')}>{t('read.original')}</button>
          <button class:on={view === 'notation'} aria-pressed={view === 'notation'} onclick={() => switchView('notation')}>{t('read.notation')}</button>
        </div>
      {/if}
      {#if view === 'notation' && engraved && currentEntry?.user && !performance}
        <button class="icon" class:active={correcting} aria-pressed={correcting} onclick={() => startEditing(!correcting)}
          >{correcting ? t('common.done') : isConductor() ? t('edit.button') : t('read.correct')}</button
        >
      {/if}
      {#if ann && (view === 'pdf' ? !!opened.pdf_url : !!engraved) && (!phone || annotating)}
        <button class="icon annotate" class:active={annotating} aria-pressed={annotating} onclick={() => (annotating = !annotating)}
          >{annotating ? t('common.done') : t('read.annotate')}</button
        >
      {/if}
      {#if !performance}
        <button class="icon" class:active={insOpen} aria-pressed={insOpen} onclick={() => (insOpen = !insOpen)} aria-label={t('ins.title')}
          >ℹ︎ <span class="wide">{t('ins.title')}</span>{#if ins && (ins.text.trim() || setNote.trim())}<span class="dot" aria-hidden="true"></span>{/if}</button
        >
      {/if}
      <button class="icon" class:active={moreOpen} onclick={() => { moreOpen = !moreOpen; pedalsOpen = false; appearanceOpen = false }} aria-haspopup="dialog" aria-expanded={moreOpen} aria-label={t('read.more')}>•••</button>
      {#if opened.channels.length}
        <button
          class="icon"
          class:active={phone ? sheetOpen : mixerOpen}
          onclick={() => (phone ? (sheetOpen = !sheetOpen) : (mixerOpen = !mixerOpen))}
          aria-label={mixerOpen && !phone ? t('read.hideMixer') : t('read.mixer')}
          aria-pressed={phone ? sheetOpen : mixerOpen}
          ><Icon name="sliders" /> <span class="wide">{mixerOpen ? t('read.hideMixer') : t('read.mixer')}</span></button
        >
      {/if}
      {#if moreOpen}
        <div class="popover glass more" class:away={trackLive}>
          {#if phone}
            <!-- On a phone the header has no room: view and annotate live here. -->
            {#if opened.pdf_url && opened.musicxml}
              <div class="seg" role="group" aria-label={t('read.pageMode')}>
                <button class:on={view === 'pdf'} aria-pressed={view === 'pdf'} onclick={() => switchView('pdf')}>{t('read.original')}</button>
                <button class:on={view === 'notation'} aria-pressed={view === 'notation'} onclick={() => switchView('notation')}>{t('read.notation')}</button>
              </div>
            {/if}
            {#if ann && (view === 'pdf' ? !!opened.pdf_url : !!engraved) && !annotating}
              <button onclick={() => { annotating = true; moreOpen = false }}>{t('read.annotate')}</button>
            {/if}
          {/if}
          {#if currentEntry?.file.startsWith('1:') && opened.musicxml && opened.pdf_url && !performance}
            {@const f = currentEntry.file}
            <button class="staves" onclick={() => { moreOpen = false; openStaves(f) }}>{t('staves.button')}…</button>
            <button class="staves system" onclick={() => { moreOpen = false; openSystem(f, opened.measures[playingMeasure]?.[1] ?? 0) }}>{t('system.button')}</button>
          {/if}
          {#if opened.channels.length}
            <label class="row"
              >{t('read.choir')}
              <select value={opened.choir} onchange={changeChoir}>
                <option value="auto">{t('read.choirAuto')}</option>
                <option value="mixed">{t('read.choirMixed')}</option>
                <option value="male">{t('read.choirMale')}</option>
                <option value="female">{t('read.choirFemale')}</option>
              </select>
            </label>
          {/if}
          {#if opened.musicxml}
            <div class="row">
              <span>{t('read.transpose')}</span>
              <span class="stepper">
                <button onclick={() => setTranspose((settings?.transpose ?? 0) - 1)} aria-label="−1">−</button>
                <span class="val">{(settings?.transpose ?? 0) > 0 ? '+' : ''}{settings?.transpose ?? 0}</span>
                <button onclick={() => setTranspose((settings?.transpose ?? 0) + 1)} aria-label="+1">+</button>
                {#if settings?.transpose}<button onclick={() => setTranspose(0)}>0</button>{/if}
              </span>
            </div>
            {#if opened.has_transposing}
              <label class="check"
                ><input
                  type="checkbox"
                  checked={settings?.concert_pitch ?? false}
                  onchange={async () => {
                    if (!settings || !currentEntry) return
                    settings.concert_pitch = !settings.concert_pitch
                    persist()
                    await open(currentEntry, opened?.choir === 'auto' ? undefined : opened?.choir, setCtx ?? undefined)
                  }}
                /> {t('read.concertPitch')}</label
              >
            {/if}
            {#if parts.length > 1}
              <div class="col">
                <span>{t('read.parts')}</span>
                {#each parts as name, i}
                  <label class="check"
                    ><input type="checkbox" checked={!settings?.hidden_parts.includes(i)} onchange={() => toggleHidden(i)} /> {name}</label
                  >
                {/each}
              </div>
            {/if}
          {/if}
          {#if opened.pdf_url}
            <label class="row"
              >{t('read.pageMode')}
              <select class="pagemodesel" value={pageMode} onchange={(e) => setPageMode((e.target as HTMLSelectElement).value as PageMode)}>
                <option value="single">{t('read.pageSingle')}</option>
                <option value="two">{t('read.pageTwo')}</option>
                <option value="half">{t('read.pageHalf')}</option>
                <option value="scroll">{t('read.pageScroll')}</option>
              </select>
            </label>
            {#if view === 'pdf'}
              <!-- VIEW-10 -->
              <label class="row"
                >{t('focus.label')}
                <select
                  class="focussel"
                  disabled={!canFocus}
                  value={pdfSystems ? String(pdfSystems) : pageChoice && 'zoom' in pageChoice && pageChoice.zoom !== 1 ? 'z' : '0'}
                  onchange={(e) => setSystems(Number((e.target as HTMLSelectElement).value) || 0)}
                >
                  <option value="0">{t('focus.page')}</option>
                  <option value="1">{t('focus.one')}</option>
                  <option value="2">{t('focus.two')}</option>
                  <option value="3">{t('focus.three')}</option>
                  {#if !pdfSystems && pageChoice && 'zoom' in pageChoice && pageChoice.zoom !== 1}
                    <option value="z">{t('focus.own', { n: Math.round(pageChoice.zoom * 100) })}</option>
                  {/if}
                </select>
              </label>
              <p class="focushint">{canFocus ? t('focus.hint') : t('focus.cannot')}</p>
            {/if}
          {/if}
          <label class="check"
            ><input type="checkbox" checked={barTaps} onchange={(e) => setBarTaps((e.target as HTMLInputElement).checked)} /> {t('read.barTaps')}</label
          >
          <label class="check"
            ><input type="checkbox" checked={swipeTurns} onchange={(e) => setSwipe((e.target as HTMLInputElement).checked)} /> {t('read.swipe')}</label
          >
          {#if currentEntry}
            <TrackPanel
              file={currentEntry.file}
              track={opened.track}
              page={currentPage()}
              {position}
              bars={opened.measures.length}
              measures={opened.measures}
              offer={opened.offered_song ?? null}
              onlive={(on) => (trackLive = on)}
              onplayfrom={async (sec) => {
                if (playing) await toggle()
                await api.seek(sec)
                position = sec
                await toggle()
              }}
              onstart={async () => {
                if (playing) await toggle()
                await toStart()
                await toggle()
              }}
              onstop={async () => {
                if (playing) await toggle()
              }}
              onchanged={async () => {
                if (currentEntry) await open(currentEntry, opened?.choir === 'auto' ? undefined : opened?.choir, setCtx ?? undefined)
              }}
            />
          {/if}
          <div class="row">
            <button onclick={() => (pedalsOpen = !pedalsOpen)} class:on={pedalsOpen}>{t('read.pedal')}</button>
            <button onclick={() => (appearanceOpen = !appearanceOpen)} class:on={appearanceOpen}><Icon name="appearance" /> {t('read.appearance')}</button>
          </div>
          {#if appearanceOpen}<Appearance />{/if}
          {#if pedalsOpen}
            <div class="col pedals">
              <p class="hint">{t('read.pedalHint')}</p>
              {#each pedalKeys as k}
                <label class="row"
                  >{k}
                  <select value={pedals[k] ?? 'none'} onchange={(e) => setPedal(k, (e.target as HTMLSelectElement).value as PedalAction)}>
                    <option value="next">{t('read.next')}</option>
                    <option value="prev">{t('read.prev')}</option>
                    <option value="play">{t('read.playPause')}</option>
                    <option value="none">{t('read.nothing')}</option>
                  </select>
                </label>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </nav>

    {#if isConductor() && !performance}
      <!-- COND-22: the conductor's tools for this piece, in plain sight
           (also while playing). -->
      <div class="condwrap">
        <ConductorRow
          items={[
            { action: 'edit-notes', label: correcting ? t('edit.stop') : t('edit.button'), pressed: correcting, disabled: !(opened.musicxml && currentEntry?.user), keys: '⌘E' },
            { action: 'staves', label: t('staves.button'), disabled: !opened.musicxml },
            { action: 'instructions', label: t('cond.instructions'), keys: '⌘I' },
          ]}
        />
      </div>
    {/if}

    {#if fullEditor && view === 'notation'}
      {@const dur = (k: string) => ({ action: `dur:${k}` as EditAction })}
      <div class="annbar glass editbar" role="toolbar" aria-label={t('edit.palette')}>
        <span class="group" role="group" aria-label={t('edit.value')}>
          {#each [['whole', '1/1'], ['half', '1/2'], ['quarter', '1/4'], ['eighth', '1/8'], ['16th', '1/16'], ['32nd', '1/32']] as [k, g] (k)}
            <button class="icon glyph" class:on={pickedInfo?.type === k} aria-pressed={pickedInfo?.type === k} disabled={!picked} onclick={() => editAction(dur(k).action)} aria-label="{g} {t(`edit.dur.${k}` as Key)}" title={t(`edit.dur.${k}` as Key)}>{g}</button>
          {/each}
          <button class="icon" class:on={(pickedInfo?.dots ?? 0) > 0} aria-pressed={(pickedInfo?.dots ?? 0) > 0} disabled={!picked} onclick={() => editAction('dot')} aria-label="• {t('edit.dot')}" title={t('edit.dot')}>•</button>
        </span>
        <span class="group" role="group" aria-label={t('edit.pitch')}>
          <button class="icon" disabled={!picked} onclick={() => editAction('step-up')} aria-label="↑ {t('edit.stepUp')}" title={t('edit.stepUp')}>↑</button>
          <button class="icon" disabled={!picked} onclick={() => editAction('step-down')} aria-label="↓ {t('edit.stepDown')}" title={t('edit.stepDown')}>↓</button>
          <button class="icon" disabled={!picked} onclick={() => editAction('sharp')} aria-label="♯ {t('edit.sharp')}" title={t('edit.sharp')}>♯</button>
          <button class="icon" disabled={!picked} onclick={() => editAction('flat')} aria-label="♭ {t('edit.flat')}" title={t('edit.flat')}>♭</button>
          <button class="icon" disabled={!picked} onclick={() => editAction('natural')} aria-label="♮ {t('edit.natural')}" title={t('edit.natural')}>♮</button>
        </span>
        <span class="group" role="group" aria-label={t('edit.notes')}>
          <button class="icon" disabled={!picked} onclick={() => editAction('insert')} title={t('edit.act.insert')}>{t('edit.insert')}</button>
          <button class="icon" disabled={!picked || !!pickedInfo?.rest} onclick={() => editAction('chord-third')} title={t('edit.act.chord-third')}>{t('edit.chord')}</button>
          <button class="icon" disabled={!picked} onclick={() => editAction('delete')} title={t('edit.act.delete')}>{t('edit.delete')}</button>
          <button class="icon" disabled={!picked || !!pickedInfo?.rest} aria-pressed={lyricOn} class:active={lyricOn} onclick={() => (lyricOn ? (lyricOn = false) : startLyric())} title={t('edit.act.lyric')}>{t('edit.lyric')}</button>
          <button class="icon" disabled={!picked} onclick={askTime} title={t('edit.act.time')}>{t('edit.time')}</button>
        </span>
        <span class="group" role="group" aria-label={t('edit.more')}>
          <button class="icon" disabled={!picked} onclick={() => editAction('rest')}>{t('fix.rest')}</button>
          <button class="icon" class:on={!!pickedInfo?.tied} aria-pressed={!!pickedInfo?.tied} disabled={!picked} onclick={() => editAction('tie')}>{t('edit.tie')}</button>
          <button class="icon" onclick={() => editAction('undo')} aria-label={t('ann.undo')} title={t('ann.undo')}>↶</button>
          <button class="icon" onclick={() => editAction('redo')} aria-label={t('ann.redo')} title={t('ann.redo')}>↷</button>
          <button class="icon" aria-pressed={keysHelp} class:active={keysHelp} onclick={() => (keysHelp = !keysHelp)}>{t('edit.keys')}</button>
          <button class="icon" onclick={restoreOriginal}>{t('edit.original')}</button>
        </span>
        {#if lyricOn}
          <span class="group lyricin" role="group" aria-label={t('edit.lyric')}>
            <label
              >{t('edit.verse')}
              <select bind:value={lyricVerse}>
                {#each [1, 2, 3, 4, 5] as v (v)}<option value={v}>{v}</option>{/each}
              </select></label
            >
            <input bind:this={lyricInput} bind:value={lyricText} onkeydown={onLyricKey} aria-label={t('edit.lyricText')} placeholder={t('edit.lyricHint')} />
          </span>
        {/if}
        {#if barIssues.length}
          <button class="chip barchip" onclick={nextBadBar}>{barIssues.length === 1 ? t('edit.badBar1') : t('edit.badBars', { n: barIssues.length })}</button>
        {:else}
          <span class="hint okbars">{t('edit.barsOk')}</span>
        {/if}
        {#if barDoubts.length}
          <span class="group" role="group" aria-label={t('edit.doubts')}>
            <button class="chip doubtchip" onclick={nextDoubt} title={t('edit.doubtNext')}>{barDoubts.length === 1 ? t('edit.doubt1') : t('edit.doubtN', { n: barDoubts.length })}</button>
            <button class="icon" disabled={!pickedDoubt} onclick={doubtChecked} title={t('edit.doubtOkTip')}>✓ {t('edit.doubtOk')}</button>
          </span>
        {/if}
        <span class="hint status" aria-live="polite"
          >{#if pickedInfo && picked}{t('edit.at', { bar: pickedInfo.number, part: pickedInfo.partName, note: describeNote(pickedInfo, i18n.lang === 'sv' ? 'sv' : 'en') })}{:else}{t('edit.hint')}{/if}{#if editMsg}<span class:err={editErr}> · {editMsg}</span>{/if}</span
        >
      </div>
      {#if keysHelp}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls: keyboard users need to reach it) -->
        <div class="keyshelp glass" role="region" aria-label={t('edit.keys')} tabindex="0">
          <h3>{t('edit.keysTitle', { map: t(`cfg.keymap.${keymap}` as Key) })}</h3>
          <dl>
            {#each keysOf(keymap).filter(([a]) => !/^(letter|chord|insert):/.test(a)) as [a, ks] (a)}
              <div><dt>{ks.join(', ')}</dt><dd>{t(`edit.act.${a.replace(':', '.')}` as Key)}</dd></div>
            {/each}
            <div><dt>A–G</dt><dd>{t('edit.act.letter')}</dd></div>
            {#each ['chord', 'insert'] as kind (kind)}
              {@const ks = keysOf(keymap).find(([a]) => a === `${kind}:A`)?.[1]}
              {#if ks}<div><dt>{ks.map((k) => k.replace(/A$/, 'A–G')).join(', ')}</dt><dd>{t(`edit.act.${kind}Letter` as Key)}</dd></div>{/if}
            {/each}
          </dl>
          <p class="hint">{t('edit.keysChange')}</p>
        </div>
      {/if}
    {:else if correcting && view === 'notation'}
      <div class="annbar glass" role="toolbar" aria-label={t('read.correct')}>
        <span class="hint">{picked ? t('fix.picked', { bar: picked.measure + 1 }) : t('fix.hint')}</span>
        <button class="icon" disabled={!picked} onclick={() => correct('up')} aria-label={t('fix.up')}>↑ {t('fix.up')}</button>
        <button class="icon" disabled={!picked} onclick={() => correct('down')} aria-label={t('fix.down')}>↓ {t('fix.down')}</button>
        <button class="icon" disabled={!picked} onclick={() => correct('rest')}>{t('fix.rest')}</button>
      </div>
    {/if}

    {#if annotating && ann}
      <div class="annbar glass" role="toolbar">
        <div class="seg" role="group">
          <button class:on={tool === 'pen'} aria-pressed={tool === 'pen'} onclick={() => (tool = 'pen')}>{t('ann.pen')}</button>
          <button class:on={tool === 'highlighter'} aria-pressed={tool === 'highlighter'} onclick={() => (tool = 'highlighter')}>{t('ann.highlighter')}</button>
          <button class:on={tool === 'eraser'} aria-pressed={tool === 'eraser'} onclick={() => (tool = 'eraser')}>{t('ann.eraser')}</button>
          <button class:on={tool === 'text'} aria-pressed={tool === 'text'} onclick={() => (tool = 'text')}>{t('ann.text')}</button>
          <button class:on={tool === 'stamp'} aria-pressed={tool === 'stamp'} onclick={() => (tool = 'stamp')}>{t('ann.stamp')}</button>
        </div>
        {#if tool === 'pen' || tool === 'text'}
          <span class="colors" role="group" aria-label={t('ann.color')}>
            {#each inkColors as c}
              <button class="swatch" class:on={inkColor === c} aria-pressed={inkColor === c} style="background:{c}" onclick={() => (inkColor = c)} aria-label="{t('ann.color')} {c}"></button>
            {/each}
          </span>
        {/if}
        {#if tool === 'stamp'}
          <span class="stamps" role="group" aria-label={t('ann.stamp')}>
            {#each STAMPS as st}
              <button class:on={stamp === st.id} aria-pressed={stamp === st.id} aria-label={st.name.startsWith('stamp.') ? t(st.name as Key) : st.name} onclick={() => (stamp = st.id)}>{st.label}</button>
            {/each}
          </span>
        {/if}
        <button class="icon" onclick={() => annUndo()} aria-label={t('ann.undo')}>↶</button>
        <button class="icon" onclick={() => annUndo(true)} aria-label={t('ann.redo')}>↷</button>
        <span class="exportwrap">
          <button class="icon" class:active={layersOpen} onclick={() => (layersOpen = !layersOpen)}
            >{t('ann.layer')}: {ann.layers[annLayer]?.name ?? ''}</button
          >
          {#if layersOpen}
            <span class="menu glass layers">
              {#each ann.layers as l, i}
                <span class="layerrow">
                  <input
                    type="checkbox"
                    checked={l.visible}
                    onchange={() => annEdit({ op: 'SetLayerVisible', layer: i, visible: !l.visible })}
                    aria-label={l.name}
                  />
                  <button class:on={annLayer === i} onclick={() => { annLayer = i; layersOpen = false }}>{l.name}</button>
                </span>
              {/each}
              <button onclick={() => { layersOpen = false; addLayer() }}>{t('ann.newLayer')}</button>
            </span>
          {/if}
        </span>
      </div>
    {/if}

    {#if insOpen && ins && currentEntry && !performance}
      <InstructionsPanel
        file={currentEntry.file}
        set={setCtx?.list.id ?? null}
        parts={opened.channels.map((c) => c.label)}
        setName={setCtx?.list.name ?? ''}
        setText={conductorContentVisible(setCtx?.list) ? (setCtx?.list.instructions ?? '') : ''}
        note={setNote}
        data={ins}
        onbar={goBar}
        onclose={() => (insOpen = false)}
        onchanged={async () => {
          if (currentEntry) await loadInstructions(currentEntry.file)
          if (hintedPart >= 0 && mine === null) mine = hintedPart
        }}
      />
    {/if}

    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="body" class:canpan={spaceHeld} class:panning onclickcapture={phoneTap} use:zoomGestures>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      {#if (view === 'pdf' || splitEdit) && opened.pdf_url}
        <div class="score pdf" class:side={splitEdit} class:gone={splitEdit && pdfShare === 0} bind:this={pdfPane} style:flex-grow={splitEdit ? pdfShare : null} use:swipe={{ enabled: swipeTurns && !(annotating && !performance), onswipe: swipePage, canturn: canSwipe, peek: (d) => pdfView?.peek(d) ?? null }}>
          <PdfView
            bind:this={pdfView}
            url={scoreFileUrl(opened.pdf_url)}
            boxes={opened.measure_boxes}
            measure={splitEdit && picked ? picked.measure : playingMeasure}
            follow={splitEdit ? true : follow}
            label={splitEdit ? t('read.original') : undefined}
            onseek={seekMeasure}
            loop={loopA !== null ? [loopA, loopB ?? loopA] : null}
            mode={performance && pageMode === 'scroll' ? 'single' : pageMode}
            {ann}
            tool={annotating && !performance ? tool : null}
            {inkColor}
            layer={annLayer}
            {stamp}
            onedit={annEdit}
            onside={barTaps ? stepBar : null}
            onpage={(p, n) => {
              pdfPage = { page: p, pages: n }
              applyPageZoom()
            }}
            zoom={pdfZoomDrawn}
            systems={pdfSystems}
            onzoom={(z) => (pdfShown = z)}
          />
        </div>
      {/if}
      {#if splitEdit && opened.pdf_url}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (a focusable separator is the ARIA window splitter pattern) -->
        <div
          class="splitter"
          class:dragging={splitDragging}
          role="separator"
          aria-orientation="vertical"
          aria-label={t('edit.split')}
          aria-valuemin={0}
          aria-valuemax={Math.round(SPLIT_MAX * 100)}
          aria-valuenow={Math.round(pdfShare * 100)}
          aria-valuetext={pdfShare === 0 ? t('edit.splitHidden') : t('edit.splitPct', { n: Math.round(pdfShare * 100) })}
          title={t('edit.splitTip')}
          tabindex="0"
          onpointerdown={splitDown}
          onpointermove={splitMove}
          onpointerup={splitUp}
          onpointercancel={splitUp}
          ondblclick={() => setShare(pdfShare ? 0 : lastShare)}
          onkeydown={splitKey}
        >
          <span class="grip" aria-hidden="true"></span>
        </div>
      {/if}
      {#if view !== 'pdf' || splitEdit}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events (COND-22: the notes take the editor's keys while editing) -->
      <div class="score" class:editing={fullEditor} style:flex-grow={splitEdit ? 1 - pdfShare : null} bind:this={scoreEl} onclick={tapScore} tabindex={fullEditor ? 0 : undefined} use:swipe={{ enabled: swipeTurns && !(annotating && !performance), onswipe: swipePage, canturn: canSwipe }} role={fullEditor ? 'application' : 'region'} aria-label={t('a11y.notation', { n: page, of: engraved?.pages ?? 1 })}>
        {#if loading}<p class="loading">{loading}</p>{/if}
        {#if error}<p class="error">{error}</p>{/if}
        {@html svg}
        {#if engraved && paneSize.w > 0}
          <AnnotLayer
            doc={ann}
            {page}
            w={paneSize.w}
            h={paneSize.h}
            tool={annotating && !performance ? tool : null}
            color={inkColor}
            layer={annLayer}
            {stamp}
            onedit={annEdit}
            boxes={notationBoxes}
            measureOnly
          />
        {/if}
        {#if engraved && barTaps && !(annotating && !performance)}
          <button class="pageturn left" onclick={(e) => { e.stopPropagation(); stepBar(-1) }} aria-label={t('read.prevBar')}></button>
          <button class="pageturn right" onclick={(e) => { e.stopPropagation(); stepBar(1) }} aria-label={t('read.nextBar')}></button>
        {:else if engraved && engraved.pages > 1 && !(annotating && !performance)}
          <button class="pageturn left" onclick={(e) => { e.stopPropagation(); turn(-1) }} aria-label={t('read.prev')}></button>
          <button class="pageturn right" onclick={(e) => { e.stopPropagation(); turn(1) }} aria-label={t('read.next')}></button>
        {/if}
      </div>
      {/if}

      {#if desktop && !phone && !performance}
        <!-- VIEW-09 -->
        <div class="zoombar" role="group" aria-label={t('zoom.group')}>
          <button class="icon" onclick={() => zoomStep(zoomPane, -1)} disabled={zoomNow <= ZOOM_MIN} aria-label={t('zoom.out')} title="{t('zoom.out')} ({zoomMod}−)">−</button>
          <button class="pct" onclick={() => setZoom(zoomPane, 1)} aria-label={t('zoom.reset', { n: Math.round(zoomNow * 100) })} title="{t('zoom.fit')} ({zoomMod}0)">{Math.round(zoomNow * 100)}%</button>
          <button class="icon" onclick={() => zoomStep(zoomPane, 1)} disabled={zoomNow >= ZOOM_MAX[zoomPane]} aria-label={t('zoom.in')} title="{t('zoom.in')} ({zoomMod}+)">+</button>
        </div>
      {/if}

      {#if (phone ? sheetOpen : mixerOpen) && opened.channels.length}
        {#if phone}<div class="sheetbg" role="presentation" onclick={() => (sheetOpen = false)}></div>{/if}
        <aside class="mixer glass" class:practicesheet={phone} role={phone ? 'dialog' : undefined} aria-label={phone ? t('phone.sheet') : undefined}>
          {#if phone}
            <div class="sheethead">
              <span class="grab" aria-hidden="true"></span>
              <button class="icon" onclick={() => (sheetOpen = false)} aria-label={t('common.close')}>×</button>
            </div>
            <div class="sheetrow">
              <button class="play" onclick={toggle} aria-label={playing ? t('tr.pause') : t('tr.play')}><Icon name={playing ? 'pause' : 'play'} size={22} /></button>
              <span class="time">{fmt(position)}</span>
              <input class="scrub" type="range" min="0" max={opened.duration} step="0.1" value={position} onchange={scrub} aria-label={t('tr.position')} />
              <span class="time">{fmt(opened.duration)}</span>
            </div>
            <div class="sheetrow wrap">
              <label class="tempo"
                >{t('tr.tempo')} {tempo}%
                <input type="range" min="25" max="200" step="5" value={tempo} oninput={setTempo} />
              </label>
              <button
                class="chip"
                class:on={loopPick !== 'off' || loopB !== null}
                aria-pressed={loopPick !== 'off' || loopB !== null}
                onclick={toggleLoop}
                ><Icon name="loop" size={18} />
                {#if loopPick === 'a'}{t('tr.loopA')}{:else if loopPick === 'b'}{t('tr.loopB')}{:else if loopA !== null && loopB !== null}{t('tr.bars', { a: loopA + 1, b: loopB + 1 })}{:else}{t('tr.loop')}{/if}</button
              >
              <button class="chip" class:on={metronome} aria-pressed={metronome} onclick={toggleMetronome}><Icon name="metronome" size={18} /> {t('tr.click')}</button>
              <button class="chip" class:on={countIn} aria-pressed={countIn} onclick={toggleCountIn}>{t('tr.countIn')}</button>
              <button class="chip" onclick={() => api.pitchPipe()}>♪ {t('tr.pipe')}</button>
              <label class="follow"><input type="checkbox" bind:checked={follow} /> {t('tr.follow')}</label>
            </div>
            <div class="seg modeswitch" role="group" aria-label={t('mode.label')}>
              <button class:on={!performance} aria-pressed={!performance} onclick={() => setPerformance(false)}>{t('mode.practice')}</button>
              <button class:on={performance} aria-pressed={performance} onclick={() => { sheetOpen = false; setPerformance(true) }}>{t('mode.performance')}</button>
            </div>
            <h4 class="sheetlbl">{t('phone.voices')}</h4>
          {/if}
          <div class="presets">
            <button onclick={() => preset('my_part')} disabled={mine === null}>{t('mix.myPart')}</button>
            <button onclick={() => preset('without_me')} disabled={mine === null}>{t('mix.withoutMe')}</button>
            <button onclick={() => preset('balanced')}>{t('mix.balanced')}</button>
          </div>
          <div class="presets custom">
            {#each settings?.presets ?? [] as p, i}
              <span class="cp"
                ><button onclick={() => applyCustom(i)}>{p.name}</button><button class="x" onclick={() => removePreset(i)} aria-label="{t('common.delete')} {p.name}">×</button></span
              >
            {/each}
            <button onclick={savePreset}>{t('mix.savePreset')}</button>
          </div>
          {#each opened.channels as c, i (i)}
            {#if strips[i]}
            <div class="strip {roleClass(c)}" class:mine={mine === i} class:hinted={hintedPart === i}>
              <button class="name" aria-pressed={mine === i} onclick={() => { mine = mine === i ? null : i; persist() }} title={t('mix.hint')}>
                <span class="label">{c.label}</span>
              </button>
              {#if c.role === 'Track'}
                <span class="inst">{c.instrument}</span>
              {:else}
                <button class="inst" aria-haspopup="dialog" aria-label={t('inst.change', { name: c.instrument, label: c.label })} onclick={(e) => { e.currentTarget.focus(); instFor = i }}>
                  <span class="instname">{c.instrument}</span>
                  <svg class="chev" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
                </button>
              {/if}
              <input
                type="range"
                min="-40"
                max="6"
                step="1"
                value={strips[i].volume_db === -Infinity ? -40 : strips[i].volume_db}
                oninput={(e) => setVolume(i, e)}
                aria-label={t('mix.volume', { label: c.label })}
              />
              <button class="m" class:on={strips[i].mute} aria-pressed={strips[i].mute} aria-label="{t('mix.mute')} {c.label}" onclick={() => setMute(i)}>M</button>
              <button class="s" class:on={strips[i].solo} aria-pressed={strips[i].solo} aria-label="{t('mix.solo')} {c.label}" onclick={() => setSolo(i)}>S</button>
              <button class="pipe" onclick={() => api.pitchPipe(i)} aria-label="{t('mix.pipe')} {c.label}">♪</button>
            </div>
            {/if}
          {/each}
          <button class="chip vstoggle" aria-expanded={voicesOpen} onclick={() => (voicesOpen = !voicesOpen)}>{t('vs.edit')}</button>
          {#if voicesOpen && currentEntry}
            {#key currentEntry.file}
              <VoicePanel
                file={currentEntry.file}
                channels={opened.channels}
                choir={opened.voice_choir ?? opened.choir}
                onreload={() => currentEntry && open(currentEntry, undefined, setCtx ?? undefined)}
              />
            {/key}
          {/if}
          <p class="hint">{t('mix.hint')}</p>
        </aside>
        {#if instFor !== null && currentEntry && opened.channels[instFor]}
          <InstrumentPicker file={currentEntry.file} index={instFor} bind:channel={opened.channels[instFor]} {playing} onclose={() => (instFor = null)} />
        {/if}
      {/if}
    </div>

    {#if !opened.channels.length}
      <footer class="transport glass silent">
        <span>{t('read.pdfOnly')}</span>
        {#if conv.available && currentEntry?.file.startsWith('1:') && opened.pdf_url}
          {#if conv.busy[currentEntry.file]}
            <span class="convprog" role="status">{conv.busy[currentEntry.file]}</span>
          {:else}
            <button class="chip conv" onclick={startConvert} title={t('conv.startHint')}>{t('conv.start')}</button>
          {/if}
        {/if}
        {#if opened.pdf_url && currentEntry}
          <button class="chip" onclick={() => shareItem('pdf')}>{t('share.pdf')}</button>
          <button class="chip" onclick={() => shareItem('4sc')}>{t('share.4sc')}</button>
        {/if}
        {#if exporting}<span class="exporting">{exporting}</span>{/if}
        <div class="seg modeswitch" role="group" aria-label={t('mode.label')}>
          <button class:on={!performance} aria-pressed={!performance} onclick={() => setPerformance(false)}>{t('mode.practice')}</button>
          <button class:on={performance} aria-pressed={performance} onclick={() => setPerformance(true)}>{t('mode.performance')}</button>
        </div>
      </footer>
    {:else}
    <footer class="transport glass">
      <button class="icon" onclick={toStart} aria-label={t('tr.start')}><Icon name="start" /></button>
      <button class="play" onclick={toggle} aria-label={playing ? t('tr.pause') : t('tr.play')}><Icon name={playing ? 'pause' : 'play'} size={24} /></button>
      <span class="time">{fmt(position)}</span>
      <input class="scrub" type="range" min="0" max={opened.duration} step="0.1" value={position} onchange={scrub} aria-label={t('tr.position')} />
      <span class="time">{fmt(opened.duration)}</span>
      <label class="tempo"
        >{t('tr.tempo')} {tempo}%
        <input type="range" min="25" max="200" step="5" value={tempo} oninput={setTempo} />
      </label>
      <button class="chip" onclick={() => api.pitchPipe()} title={t('tr.pipeHint')}>♪ {t('tr.pipe')}</button>
      <button
        class="chip"
        class:on={loopPick !== 'off' || loopB !== null}
        aria-pressed={loopPick !== 'off' || loopB !== null}
        onclick={toggleLoop}
        aria-label={t('tr.loop')}
        ><Icon name="loop" size={18} />
        {#if loopPick === 'a'}{t('tr.loopA')}{:else if loopPick === 'b'}{t('tr.loopB')}{:else if loopA !== null && loopB !== null}{t('tr.bars', { a: loopA + 1, b: loopB + 1 })}{:else}{t('tr.loop')}{/if}</button
      >
      <button class="chip" class:on={metronome} aria-pressed={metronome} onclick={toggleMetronome} aria-label={t('tr.click')}
        ><Icon name="metronome" size={18} /> {t('tr.click')}</button
      >
      <button class="chip" class:on={countIn} aria-pressed={countIn} onclick={toggleCountIn}>{t('tr.countIn')}</button>
      <span class="exportwrap">
        <button class="chip" onclick={() => (exportOpen = !exportOpen)} aria-haspopup="menu" aria-expanded={exportOpen}>{t('tr.export')}</button>
        {#if exportOpen}
          <span class="menu glass" role="menu">
            <button role="menuitem" onclick={() => exportAudio('mix')}>{t('tr.exportMix')}</button>
            <button role="menuitem" onclick={() => exportAudio('parts')}>{t('tr.exportParts')}</button>
            <span class="fmt" role="group" aria-label={t('tr.format')}>
              {#each formats as f}
                <button
                  role="menuitemradio"
                  class:on={audioFormat === f}
                  aria-checked={audioFormat === f}
                  onclick={() => {
                    audioFormat = f
                    localStorage.setItem('cantor.audioFormat', f)
                  }}>{f === 'm4a' ? t('tr.formatM4a') : t('tr.formatWav')}</button
                >
              {/each}
            </span>
            {#if opened.pdf_url && currentEntry}
              <button role="menuitem" onclick={() => shareItem('pdf')}>{t('share.pdf')}</button>
              <button role="menuitem" onclick={() => shareItem('4sc')}>{t('share.4sc')}</button>
            {/if}
          </span>
        {/if}
      </span>
      {#if exporting}<span class="exporting">{exporting}</span>{/if}
      <!-- PERF-07: Practice (these rehearsal controls) or Performance
           (only the music and a small bar). -->
      <div class="seg modeswitch" role="group" aria-label={t('mode.label')}>
        <button class:on={!performance} aria-pressed={!performance} onclick={() => setPerformance(false)}>{t('mode.practice')}</button>
        <button class:on={performance} aria-pressed={performance} onclick={() => setPerformance(true)}>{t('mode.performance')}</button>
      </div>
      <label class="follow"><input type="checkbox" bind:checked={follow} /> {t('tr.follow')}</label>
      {#if engraved && view === 'notation'}<span class="page">{page}/{engraved.pages}</span>{/if}
    </footer>
    {/if}
    {#if phone && !performance}
      <!-- VIEW-08: one row on a phone; everything else is in the sheet. -->
      <footer class="minibar glass">
        {#if landscape}<button class="icon" onclick={close} aria-label={t('read.library')}><Icon name="back" size={18} /></button>{/if}
        {#if opened.channels.length}
          <button class="play" onclick={toggle} aria-label={playing ? t('tr.pause') : t('tr.play')}><Icon name={playing ? 'pause' : 'play'} size={20} /></button>
          <span class="time">{fmt(position)}</span>
          <span class="prog" aria-hidden="true"><i style="transform:scaleX({opened.duration ? position / opened.duration : 0})"></i></span>
          {#if mine !== null && opened.channels[mine]}<span class="chip mine">{opened.channels[mine].label}</span>{/if}
          <button class="icon" onclick={() => (sheetOpen = true)} aria-label={t('phone.sheet')} aria-expanded={sheetOpen}>⌃</button>
        {:else}
          <!-- A PDF without notes: nothing to play; the mode toggle and, where
               the device can read notes, "Read the notes". -->
          <span class="spacer"></span>
          {#if conv.available && currentEntry?.file.startsWith('1:') && opened.pdf_url}
          {#if conv.busy[currentEntry.file]}
            <span class="convprog" role="status">{conv.busy[currentEntry.file]}</span>
          {:else}
            <button class="chip conv" onclick={startConvert} title={t('conv.startHint')}>{t('conv.start')}</button>
          {/if}
        {/if}
          <div class="seg modeswitch" role="group" aria-label={t('mode.label')}>
            <button class:on={!performance} aria-pressed={!performance} onclick={() => setPerformance(false)}>{t('mode.practice')}</button>
            <button class:on={performance} aria-pressed={performance} onclick={() => setPerformance(true)}>{t('mode.performance')}</button>
          </div>
          <span class="spacer"></span>
        {/if}
      </footer>
    {/if}
    {#if readerHint && !performance}
      <div class="hintbg" role="presentation" onclick={dismissHint}></div>
      <div class="readerhint glass" role="dialog" aria-modal="true" aria-labelledby="hint-title">
        <h3 id="hint-title">{t('hint.title')}</h3>
        <ul>
          <li>{t('hint.tap')}</li>
          <li>{t('hint.mixer')}</li>
          <li>{t('hint.turn')}</li>
        </ul>
        <label class="never"><input type="checkbox" bind:checked={hintNever} /> {t('hint.never')}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <button class="primary" autofocus onclick={dismissHint}>{t('hint.ok')}</button>
      </div>
    {/if}
  </main>
{/if}

{#if convNote}
  <div class="convnote glass" role="status">
    <span>{convNote.text}</span>
    {#if convNote.file && !opened}<button class="chip" onclick={openConverted}>{t('conv.open')}</button>{/if}
    {#if convNote.staves}{@const f = convNote.staves}<button class="chip" onclick={() => openStaves(f)}>{t('staves.change')}</button>{/if}
    <button class="icon" onclick={() => (convNote = null)} aria-label={t('conv.dismiss')}>✕</button>
  </div>
{/if}

<Dialog />
{#if stavesFor}
  {@const sf = stavesFor}
  <StaffDialog
    staves={sf.staves}
    preset={sf.preset}
    kinds={sf.kinds}
    onapply={(p, k) => applyStaves(sf.file, sf.staves, p, k)}
    onclose={() => (stavesFor = null)}
    systems={(() => {
      const l = sf.layout
      const per = l?.per_system ?? []
      const ch = changesAt(per)
      return (l?.systems ?? []).map((s, i) => ({
        bar: s.first_measure + 1,
        what: per[i] ? describe(per[i]) : '',
        changes: ch[i] ?? false,
        chosen: (l?.choices ?? []).some((c) => c.system === i),
      }))
    })()}
    onsystem={(i) => sf.layout && openSystem(sf.file, sf.layout.systems?.[i]?.first_measure ?? 0)}
    onresetall={sf.layout?.editable === false ? undefined : () => saveArrangement(sf.file, [])}
  />
{/if}
{#if systemFor}
  {@const sy = systemFor}
  {@const sys = sy.layout.systems?.[sy.index]}
  {@const here = (sy.layout.choices ?? []).find((c) => c.system === sy.index) ?? null}
  <SystemDialog
    index={sy.index}
    bar={(sys?.first_measure ?? 0) + 1}
    staves={sys?.clefs ?? sy.layout.staves}
    kinds={sy.layout.per_system?.[sy.index]?.map((r) => r.kind) ?? here?.roles.map((r) => r.kind) ?? sy.layout.roles?.map((r) => r.kind) ?? null}
    chosen={here}
    editable={sy.layout.editable !== false}
    onapply={(only, p, k) =>
      saveArrangement(sy.file, withChoice(sy.layout.choices ?? [], sy.index, only, p, staffRoles(sys?.clefs ?? sy.layout.staves, k)))}
    onreset={() => saveArrangement(sy.file, withChoice(sy.layout.choices ?? [], sy.index, false, '', null))}
    onclose={() => (systemFor = null)}
  />
{/if}
<Splash ready={started} />

<style>
  /* LIB-10: progress of on-device note reading, and the notice when done. */
  .convprog {
    font-size: 0.85rem;
    color: var(--muted);
    white-space: nowrap;
  }
  .convnote {
    position: fixed;
    left: 50%;
    bottom: calc(var(--sai-bottom) + 5rem);
    transform: translateX(-50%);
    z-index: 60;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    max-width: min(36rem, calc(100vw - 2rem));
    padding: 0.6rem 0.8rem 0.6rem 1rem;
    border-radius: 0.9rem;
    font-size: 0.95rem;
  }
  /* SET-03: the part the director gave this member, and a marker on the
     instructions button when there is something to read. */
  :global(.strip.hinted) {
    box-shadow: inset 0.25rem 0 0 var(--accent);
  }
  .dot {
    display: inline-block;
    width: 0.5rem;
    height: 0.5rem;
    margin-left: 0.25rem;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
