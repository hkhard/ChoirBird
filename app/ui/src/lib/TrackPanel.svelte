<script lang="ts">
  // PERF-04: a backing track (recording) for a score: attach, line up with
  // the score (offset) and page turns on the track timeline.
  import { api, type TrackInfo } from './api'
  import { t, pickerAccept } from './i18n.svelte'
  import { onMount, onDestroy, tick } from 'svelte'

  interface Props {
    file: string
    track: TrackInfo | null
    /** Current page shown (for "turn here"). */
    page: number
    /** Current playback position in score seconds. */
    position: number
    /** Bars in the played order (0: nothing to mark). */
    bars?: number
    /** Where each played bar starts, in score seconds (in the played order). */
    measures?: [number, number][]
    /** Play from this score second (for the check later in the song). */
    onplayfrom?: (sec: number) => void | Promise<void>
    /** Play from the very start, and stop (for marking bars). */
    onstart?: () => void | Promise<void>
    onstop?: () => void | Promise<void>
    onchanged: () => void
  }
  let { file, track, page, position, bars = 0, measures = [], onplayfrom, onstart, onstop, onchanged }: Props = $props()

  let input: HTMLInputElement | undefined = $state()
  let busy = $state(false)
  let msg = $state('')
  // A song from Apple Music can be the recording. iPhone and iPad have the
  // system's song picker; the Mac has none, so the app searches itself.
  let appleMode: 'picker' | 'search' | null = $state(null)
  const appleOk = $derived(appleMode !== null)
  onMount(() => {
    api.appleMusicMode().then((m) => (appleMode = m), () => {})
  })
  const apple = $derived(track?.apple ?? null)
  type Song = NonNullable<TrackInfo['apple']>
  let searching = $state(false)
  let term = $state('')
  let found: Song[] | null = $state(null)
  const appleError = (why: string) =>
    why.includes('apple-music-denied')
      ? t('trk.appleDenied')
      : why.includes('not-apple-music')
        ? t('trk.appleNotCatalogue')
        : why.includes('apple-music-not-set-up')
          ? t('trk.appleNotSetUp')
          : why.includes('apple-music-cannot-play')
            ? t('trk.appleCannotPlay')
            : why

  async function pickApple() {
    msg = ''
    if (appleMode === 'search') {
      searching = true
      found = null
      return
    }
    busy = true
    try {
      if (await api.appleMusicPick(file)) onchanged()
    } catch (err) {
      msg = appleError(String(err))
    }
    busy = false
  }
  async function searchApple(e: Event) {
    e.preventDefault()
    if (!term.trim() || busy) return
    busy = true
    msg = ''
    try {
      found = await api.appleMusicSearch(term)
    } catch (err) {
      found = null
      msg = appleError(String(err))
    }
    busy = false
  }
  async function chooseApple(song: Song) {
    msg = ''
    try {
      await api.appleMusicChoose(file, song)
      searching = false
      onchanged()
    } catch (err) {
      msg = appleError(String(err))
    }
  }
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, '0')}`
  async function removeApple() {
    await api.appleMusicRemove(file)
    onchanged()
  }
  // Editable copies of the saved settings (seeded when the panel opens).
  const seed = () => ({ offset: track?.offset_sec ?? 0, markers: [...(track?.markers ?? [])], anchors: [...(track?.anchors ?? [])] })
  let offset = $state(seed().offset)
  let markers: [number, number][] = $state(seed().markers)
  /** Saved bar marks `(played bar index, track second)`. */
  let anchors: [number, number][] = $state(seed().anchors)
  // Marking bars: the recording plays and each tap says "this bar starts now".
  let tapping = $state(false)
  let taps: [number, number][] = $state([])
  /** The bar the next tap marks (1-based, in the played order). */
  let next = $state(1)

  async function startTaps() {
    taps = []
    next = 1
    msg = ''
    tapping = true
    await onstart?.()
  }
  function tap() {
    if (next < 1 || next > bars) return
    // The recording's second right now (true whatever marks are in force).
    const at = position + offset
    const last = taps[taps.length - 1]
    // A bar cannot start before the one marked before it.
    if (last && (at <= last[1] || next - 1 <= last[0])) return
    taps = [...taps, [next - 1, at]]
    next = Math.min(bars + 1, next + 1)
  }
  async function endTaps(keep: boolean) {
    tapping = false
    await onstop?.()
    if (!keep || !taps.length) return
    anchors = $state.snapshot(taps) as [number, number][]
    await save(anchors)
    // The score clock changes: open the score again.
    onchanged()
  }
  async function clearAnchors() {
    anchors = []
    await save([])
    onchanged()
  }
  // Listening: from the last bar tapped, the app finds the later bars in
  // the recording itself. The taps before it are kept.
  let finding = $state(false)
  async function findRest() {
    const from = taps[taps.length - 1]
    if (!from || finding) return
    finding = true
    msg = ''
    await onstop?.()
    try {
      const found = await api.findTrackBars(file, from[0], from[1])
      const kept = ($state.snapshot(taps) as [number, number][]).slice(0, -1)
      const last = kept[kept.length - 1]
      // Never a bar before the one tapped before it.
      const rest = found.anchors.filter((a) => !last || a[1] > last[1])
      tapping = false
      anchors = [...kept, ...rest]
      await save(anchors)
      onchanged()
    } catch (err) {
      msg = String(err).includes('no-beat') ? t('trk.autoNone') : String(err)
    }
    finding = false
  }

  // Where the music starts in the recording: the recording plays alone and
  // one tap says "the first note is now". Then both play together and the
  // parts can be moved a little, by ear.
  let starting: 'listen' | 'check' | 'late' | null = $state(null)
  // The panel sits at the bottom of a scrolling menu: when its buttons
  // change they must not end up below the edge (they did, in a small window).
  let root: HTMLDivElement | undefined = $state()
  $effect(() => {
    if (!starting) return
    tick().then(() => root?.querySelector('.nudge, .tap')?.scrollIntoView({ block: 'center' }))
  })
  let before = 0
  const STEP = 0.05
  const round = (s: number) => Math.round(s * 100) / 100
  async function startListen() {
    before = offset
    msg = ''
    offset = 0
    await save()
    await api.setPartsSilent(true)
    starting = 'listen'
    await onstart?.()
  }
  async function check(at: number) {
    await onstop?.()
    await api.setPartsSilent(false)
    offset = round(at)
    await save()
    starting = 'check'
    await onstart?.()
  }
  async function markStart() {
    // The recording's second right now, less the rests the score begins with.
    const [st, lead] = await Promise.all([api.status(), api.scoreFirstNote(file).catch(() => 0)])
    await check((st.track_position ?? st.position) - lead)
  }
  async function guessStart() {
    busy = true
    msg = ''
    try {
      await check(await api.findTrackStart(file))
    } catch (err) {
      msg = String(err).includes('no-sound') ? t('trk.startNone') : String(err)
    }
    busy = false
  }
  async function nudge(by: number) {
    offset = round(offset + by)
    await save()
    if (starting === 'late') await onplayfrom?.(measures[lateBar][0])
    else await onstart?.()
  }
  // The recording's tempo: a recording that is a little slower or faster
  // than the score drifts away from the parts. They are matched by ear once
  // more, three quarters into the song; the start and that bar then give
  // the recording's tempo, and the whole score follows it. (A song from
  // Apple Music cannot be listened to by the app, so the ear decides.)
  const lateBar = $derived(measures.length >= 8 ? Math.floor(measures.length * 0.75) : 0)
  /** The marks are a fitted tempo (the start and the later bar), not tapped bars. */
  const fitted = $derived(lateBar > 0 && anchors.length === 2 && anchors[0][0] === 0 && anchors[1][0] === lateBar)
  let lateBase = 0
  // The tempo of the recording as a number. Matching by ear can land a
  // whole beat off in music with a steady groove (it did: Uptown Funk came
  // out as 115.6 for 115), so the tempo is shown while the parts are moved,
  // and it can be typed.
  let printed: { bpm: number; starts: number[] } | null = $state(null)
  onMount(() => {
    api.scoreBars(file).then((p) => (printed = p), () => {})
  })
  /** Seconds of the recording from bar 1 to the later bar, as saved. */
  const span = $derived(
    !printed || !lateBar || printed.starts.length <= lateBar
      ? 0
      : fitted
        ? anchors[1][1] - anchors[0][1]
        : printed.starts[lateBar] - printed.starts[0],
  )
  const bpmOver = (sec: number) => (printed && sec > 0 ? (printed.bpm * (printed.starts[lateBar] - printed.starts[0])) / sec : 0)
  const recBpm = $derived(bpmOver(span))
  /** While the parts are moved in the later check. */
  const liveBpm = $derived(bpmOver(span + (offset - lateBase)))
  async function typeTempo(bpm: number) {
    if (!printed || !(bpm > 0)) return
    msg = ''
    if (Math.abs(bpm - printed.bpm) < 0.05) {
      if (fitted) await clearAnchors()
      return
    }
    try {
      const marks = await api.trackTempoMarks(file, fitted ? anchors[0][1] : offset, bpm)
      anchors = marks
      await save(marks)
      onchanged()
    } catch (err) {
      msg = String(err)
    }
  }
  async function startLate() {
    msg = ''
    lateBase = offset
    starting = 'late'
    await onplayfrom?.(measures[lateBar][0])
  }
  async function endLate(keep: boolean) {
    await onstop?.()
    const moved = offset - lateBase
    offset = lateBase
    starting = null
    if (!keep || Math.abs(moved) < 1e-9) {
      await save()
      return
    }
    const fit: [number, number][] = [
      [0, round(measures[0][0] + lateBase)],
      [lateBar, round(measures[lateBar][0] + lateBase + moved)],
    ]
    anchors = fit
    await save(fit)
    // The score clock changes: open the score again.
    onchanged()
  }
  async function adjustStart() {
    msg = ''
    starting = 'check'
    await onstart?.()
  }
  async function endStart(keep: boolean) {
    await onstop?.()
    if (starting === 'listen') {
      await api.setPartsSilent(false)
      if (!keep) {
        offset = before
        await save()
      }
    }
    starting = null
  }
  // The panel is closed while the recording plays alone: the parts come back.
  onDestroy(() => {
    if (starting === 'listen') {
      api.setPartsSilent(false).catch(() => {})
      api.setTrackInfo(file, before, $state.snapshot(markers) as [number, number][]).catch(() => {})
    }
    // Closed in the middle of the later check: the start stays as it was.
    if (starting === 'late') api.setTrackInfo(file, lateBase, $state.snapshot(markers) as [number, number][]).catch(() => {})
  })

  async function pick(e: Event) {
    const el = e.target as HTMLInputElement
    const f = el.files?.[0]
    el.value = ''
    if (!f) return
    busy = true
    msg = ''
    try {
      await api.attachTrack(file, f)
      onchanged()
    } catch (err) {
      msg = String(err)
    }
    busy = false
  }

  async function save(marks?: [number, number][]) {
    await api.setTrackInfo(file, offset, $state.snapshot(markers) as [number, number][], marks)
  }

  function fmt(s: number) {
    const m = Math.floor(s / 60)
    return `${m}:${(s - m * 60).toFixed(1).padStart(4, '0')}`
  }

  async function addTurn() {
    // A turn to the next page at the current track time.
    const at = Math.max(0, position + offset)
    markers = [...markers.filter((m) => Math.abs(m[0] - at) > 0.05), [at, page + 1]].sort((a, b) => a[0] - b[0])
    await save()
  }

  async function remove() {
    await api.removeTrack(file)
    onchanged()
  }
</script>

{#snippet tempoField()}
  {#if recBpm}
    <label class="row"
      >{t('trk.tempoType')}
      <input type="number" min="20" max="400" step="0.1" value={recBpm.toFixed(1)} onchange={(e) => typeTempo(Number((e.target as HTMLInputElement).value))} />
    </label>
  {/if}
{/snippet}

<div class="col track" bind:this={root}>
  <span>{t('trk.title')}</span>
  {#if track}
    {#if apple}
      <p class="hint apple"><strong>{t('trk.appleSong', { title: apple.title || apple.store_id, artist: apple.artist })}</strong><br />{t('trk.appleHint')}</p>
    {/if}
    {#if tapping}
      <p class="hint">{t('trk.tapHint')}</p>
      <button class="tap" onclick={tap} disabled={next > bars}>{next > bars ? t('trk.tapEnd') : t('trk.tap', { n: next })}</button>
      <label class="row"
        >{t('trk.tapNext')}
        <input type="number" min="1" max={bars} step="1" value={next} onchange={(e) => (next = Math.max(1, Math.min(bars, Math.round(Number((e.target as HTMLInputElement).value)) || 1)))} />
      </label>
      <p class="hint" aria-live="polite">{t('trk.tapped', { n: taps.length })}</p>
      {#if !apple}
        <p class="hint">{t('trk.autoHint')}</p>
        <button onclick={findRest} disabled={!taps.length || finding}>{finding ? t('trk.autoBusy') : t('trk.auto')}</button>
      {/if}
      <div class="row">
        <button onclick={() => endTaps(true)} disabled={!taps.length || finding}>{t('trk.tapDone')}</button>
        <button onclick={() => endTaps(false)}>{t('common.cancel')}</button>
      </div>
    {:else if starting === 'listen'}
      <p class="hint">{t('trk.startListenHint')}</p>
      <button class="tap" onclick={markStart}>{t('trk.startTap')}</button>
      <div class="row">
        {#if !apple}<button onclick={guessStart} disabled={busy}>{t('trk.startGuess')}</button>{/if}
        <button onclick={() => endStart(false)}>{t('common.cancel')}</button>
      </div>
    {:else if starting === 'check'}
      <p class="hint">{t('trk.startCheckHint')}</p>
      <p class="hint" aria-live="polite"><strong>{t('trk.startAt', { s: offset.toFixed(2) })}</strong></p>
      <div class="row">
        <button class="nudge" onclick={() => nudge(-STEP)}>{t('trk.partsEarlier')}</button>
        <button class="nudge" onclick={() => nudge(STEP)}>{t('trk.partsLater')}</button>
      </div>
      <div class="row">
        <button onclick={() => onstart?.()}>{t('trk.startAgain')}</button>
        <button onclick={() => endStart(true)}>{t('trk.tapDone')}</button>
      </div>
    {:else if starting === 'late'}
      <p class="hint">{t('trk.lateHint')}</p>
      {#if liveBpm}<p class="hint" aria-live="polite"><strong>{t('trk.tempoIs', { bpm: liveBpm.toFixed(1) })}</strong></p>{/if}
      <div class="row">
        <button class="nudge" onclick={() => nudge(-STEP)}>{t('trk.partsEarlier')}</button>
        <button class="nudge" onclick={() => nudge(STEP)}>{t('trk.partsLater')}</button>
      </div>
      <div class="row">
        <button onclick={() => onplayfrom?.(measures[lateBar][0])}>{t('trk.lateAgain')}</button>
        <button onclick={() => endLate(true)}>{t('trk.tapDone')}</button>
        <button onclick={() => endLate(false)}>{t('common.cancel')}</button>
      </div>
    {:else}
    {#if fitted}
      <p class="hint synced">{t('trk.fitted')}</p>
      {@render tempoField()}
      <div class="row">
        {#if lateBar}<button onclick={startLate}>{t('trk.lateSet')}</button>{/if}
        <button onclick={clearAnchors}>{t('trk.fitClear')}</button>
      </div>
    {:else if anchors.length}
      <p class="hint synced">{t('trk.synced', { n: anchors.length })}</p>
    {:else}
    <div class="row">
      <button onclick={startListen}>{t('trk.startSet')}</button>
      <button onclick={adjustStart}>{t('trk.startAdjust')}</button>
    </div>
    <label class="row"
      >{t('trk.offset')}
      <input
        type="number"
        step="0.1"
        value={offset}
        onchange={(e) => {
          offset = Number((e.target as HTMLInputElement).value) || 0
          save()
        }}
      />
    </label>
    {#if lateBar}
      <p class="hint">{t('trk.lateWhy')}</p>
      {@render tempoField()}
      <button onclick={startLate}>{t('trk.lateSet')}</button>
    {/if}
    {/if}
    {#if bars > 0}
      <details class="adv" open={anchors.length > 0 && !fitted}>
        <summary>{t('trk.tempoDiffers')}</summary>
        <p class="hint">{t('trk.tempoHint')}</p>
        <div class="row">
          <button onclick={startTaps}>{t(anchors.length ? 'trk.tapAgain' : 'trk.tapStart')}</button>
          {#if anchors.length}<button onclick={clearAnchors}>{t('trk.tapClear')}</button>{/if}
        </div>
      </details>
    {/if}
    {#if !apple}
    <div class="row">
      <button onclick={addTurn}>{t('trk.addTurn', { page: page + 1 })}</button>
    </div>
    {#if markers.length}
      <ul class="markers">
        {#each markers as m, i (i)}
          <li>
            {t('trk.turnAt', { time: fmt(m[0]), page: m[1] })}
            <button
              class="x"
              aria-label={t('common.delete')}
              onclick={() => {
                markers = markers.filter((_, j) => j !== i)
                save()
              }}>×</button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <div class="row">
      <button onclick={() => input?.click()} disabled={busy}>{t('trk.replace')}</button>
      <button onclick={remove}>{t('trk.remove')}</button>
    </div>
    {:else}
      <div class="row">
        <button onclick={pickApple} disabled={busy}>{t('trk.appleReplace')}</button>
        <button onclick={removeApple}>{t('trk.appleRemove')}</button>
      </div>
    {/if}
    {/if}
  {:else}
    <p class="hint">{t('trk.hint')}</p>
    <button onclick={() => input?.click()} disabled={busy}>{busy ? t('lib.importing') : t('trk.add')}</button>
    {#if appleOk && bars > 0}
      <button onclick={pickApple} disabled={busy}>{t('trk.appleAdd')}</button>
      <p class="hint">{t('trk.appleAddHint')}</p>
    {/if}
  {/if}
  {#if searching}
    <form class="row search" onsubmit={searchApple}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="search" bind:value={term} aria-label={t('trk.appleSearch')} placeholder={t('trk.appleSearch')} autofocus />
      <button type="submit" disabled={busy || !term.trim()}>{busy ? t('trk.appleSearching') : t('trk.appleSearchGo')}</button>
    </form>
    <!-- The reason sits right under the field: at the bottom of the panel
         it was easy to miss, and a failed search looked like no answer. -->
    {#if msg}<p class="why" role="alert">{msg}</p>{/if}
    {#if found}
      {#if found.length}
        <ul class="songs" aria-label={t('trk.appleResults')}>
          {#each found as song (song.store_id)}
            <li>
              <button onclick={() => chooseApple(song)}>
                <strong>{song.title}</strong>
                <span>{[song.artist, song.album, song.duration_sec ? clock(song.duration_sec) : ''].filter(Boolean).join(' · ')}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="hint" aria-live="polite">{t('trk.appleNone')}</p>
      {/if}
    {/if}
    <button onclick={() => (searching = false)}>{t('common.cancel')}</button>
  {/if}
  <input bind:this={input} type="file" accept={pickerAccept("audio/*,.m4a,.mp3,.wav,.flac,.aif,.aiff")} style="display:none" onchange={pick} aria-label={t('trk.add')} />
  {#if msg && !searching}<p class="why" role="alert">{msg}</p>{/if}
</div>

<style>
  .track input[type='number'] {
    width: 6em;
    font-size: 1rem;
  }
  .track .tap {
    min-height: 4.5rem;
    font-size: 1.125rem;
    font-weight: 600;
    background: var(--accent);
    color: var(--accent-ink);
    touch-action: manipulation;
  }
  .track .nudge {
    flex: 1;
    min-height: 2.75rem;
    touch-action: manipulation;
  }
  .track .adv summary {
    cursor: pointer;
    min-height: 2.75rem;
    display: flex;
    align-items: center;
    font-size: 0.875rem;
  }
  .track .adv summary::before {
    content: '▸';
    margin-right: 0.4em;
  }
  .track .adv[open] summary::before {
    content: '▾';
  }
  .track .search input {
    flex: 1;
    min-width: 0;
    font-size: 1rem;
    min-height: 2.75rem;
  }
  .why {
    margin: 0;
    padding: 0.5rem 0.625rem;
    border-radius: var(--radius-s, 0.5rem);
    border: 1px solid var(--accent);
    color: var(--ink);
    font-size: 0.875rem;
  }
  .songs {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 18rem;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .songs button {
    width: 100%;
    min-height: 2.75rem;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    gap: 0.1rem;
  }
  .songs span {
    font-size: 0.875rem;
    color: var(--ink-muted);
  }
  .markers {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 0.875rem;
  }
  .markers li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
  }
  .markers .x {
    min-width: 32px;
    padding: 2px 8px;
  }
</style>
