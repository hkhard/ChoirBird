<script lang="ts">
  // COND-04..08: the choir dialog. ChoirBird: join a choir from the emailed
  // link plus the password or rehearsal code, see joined choirs, fetch new
  // sets, leave. ConductorBird: register, create choirs, show the rehearsal
  // code, invite members (email with the link), manage members, set the
  // shared Dropbox / Google Drive folder.
  import { api, type ConductorInfo, type Membership, type RoomCode, type Roster } from './api'
  import { isConductor, appName } from './edition.svelte'
  import { t, i18n, android } from './i18n.svelte'
  import { choirError } from './choirError'
  import { roomText } from './roomError'
  import { confirmBox } from './prompts.svelte'
  import { invoke } from '@tauri-apps/api/core'

  let {
    onclose,
    onsynced,
    initialLink = '',
    onsettings,
  }: {
    onclose: () => void
    onsynced?: (setlists: string[]) => void
    initialLink?: string
    /** COND-12: open ConductorBird's Settings at a pane. */
    onsettings?: (pane: 'account' | 'choirs' | 'code') => void
  } = $props()

  let msg = $state('')
  let busy = $state(false)

  async function run(f: () => Promise<void>) {
    busy = true
    msg = ''
    try {
      await f()
    } catch (e) {
      msg = choirError(e)
    }
    busy = false
  }

  // ------------------------------------------------------------- member
  let memberships: Membership[] = $state([])
  // svelte-ignore state_referenced_locally
  let link = $state(initialLink)
  let secret = $state('')
  const refresh = () => api.choirMemberships().then((m) => (memberships = m))
  refresh().catch(() => {})

  function deviceName() {
    const ua = navigator.userAgent
    return /iPad/.test(ua) ? 'iPad' : /iPhone/.test(ua) ? 'iPhone' : /Android/.test(ua) ? 'Android' : /Mac/.test(ua) ? 'Mac' : 'ChoirBird'
  }

  // COND-11: a scanned room QR code asks for the singer's name instead.
  let passFor: { server: string; pass: string } | null = $state(null)
  let pj = $state({ name: '', part: '' })
  $effect(() => {
    const l = link.trim()
    if (!l || isConductor()) {
      passFor = null
      return
    }
    api
      .choirParsePass(l)
      .then((p) => (passFor = p))
      .catch(() => (passFor = null))
  })
  const passJoin = () =>
    run(async () => {
      const m = await api.choirPassJoin(link.trim(), pj.name.trim(), pj.part.trim(), deviceName())
      link = ''
      pj = { name: '', part: '' }
      await refresh()
      await sync()
      msg = t('choir.joined', { choir: m.choir_name, part: m.part || '–' }) + ' ' + msg
    })

  const join = () =>
    run(async () => {
      const m = await api.choirJoin(link.trim(), secret.trim(), deviceName())
      link = ''
      secret = ''
      await refresh()
      msg = t('choir.joined', { choir: m.choir_name, part: m.part })
      await sync()
    })

  async function sync() {
    const r = await api.choirSync()
    const parts = []
    if (r.imported.length) parts.push(t('choir.synced', { sets: r.imported.join(', ') }))
    if (r.renamed.length) parts.push(t('choir.renamed', { sets: r.renamed.join(', ') }))
    if (r.removed.length) parts.push(t('choir.removed', { sets: r.removed.join(', ') }))
    if (!r.imported.length && !r.renamed.length && !r.removed.length) parts.push(t('choir.nothingNew'))
    if (r.errors.length) parts.push(roomText(r.errors.join('; ')))
    msg = parts.join(' ')
    if (r.setlists.length) onsynced?.(r.setlists)
    await refresh()
  }

  const leave = (m: Membership) =>
    run(async () => {
      if (!(await confirmBox(t('choir.leaveAsk', { choir: m.choir_name })))) return
      await api.choirLeave(m.choir_id)
      await refresh()
    })

  const setMemberFolder = (m: Membership) =>
    run(async () => {
      await api.choirSetFolder(m.choir_id, m.folder ? null : folderInput[m.choir_id] || null)
      await refresh()
    })
  let folderInput: Record<string, string> = $state({})

  // COND-07: join through the choir's shared folder (no server).
  let fj = $state({ folder: '', name: '', part: '' })
  // iOS cannot type paths: the Files picker (Dropbox, Google Drive) instead.
  const touchOS = /iPad|iPhone/.test(navigator.userAgent) || (navigator.maxTouchPoints > 1 && /Macintosh/.test(navigator.userAgent))
  let fjLabel = $state('')
  const pickFolder = () =>
    run(async () => {
      const tok = await api.choirPickFolder()
      if (tok) {
        fj.folder = tok
        fjLabel = t('choir.folderPicked')
      }
    })
  const pickMemberFolder = (m: Membership) =>
    run(async () => {
      const tok = await api.choirPickFolder()
      if (tok) {
        await api.choirSetFolder(m.choir_id, tok)
        await refresh()
        await sync()
      }
    })
  const joinFolder = () =>
    run(async () => {
      const m = await api.choirJoinFolder(fj.folder.trim(), fj.name.trim(), fj.part.trim())
      fj = { folder: '', name: '', part: '' }
      await refresh()
      await sync()
      msg = t('choir.joinedFolder', { choir: m.choir_name, code: m.fingerprint }) + ' ' + msg
    })

  // ----------------------------------------------------------- conductor
  let info: ConductorInfo | null = $state(null)
  let current = $state('')
  let roster: Roster | null = $state(null)
  let code: RoomCode | null = $state(null)
  let showCode = $state(false)
  /** COND-05/11: the code and QR code full screen, for the rehearsal room. */
  let present = $state(false)
  let inv = $state({ name: '', part: '', email: '', method: 'password' as 'password' | 'code', password: '' })
  let made: { code: string; link: string; mailto: string; password: string | null; name: string } | null = $state(null)

  async function loadInfo() {
    info = await api.conductorInfo()
    if (!current && info.choirs.length) current = info.choirs[0].choir_id
  }

  if (isConductor()) loadInfo().catch((e) => (msg = String(e)))

  $effect(() => {
    if (!isConductor() || !current || !info?.registered) return
    roster = null
    if (info.choirs.find((c) => c.choir_id === current)?.local) return
    api
      .conductorRoster(current)
      .then((r) => (roster = r))
      .catch((e) => (msg = t('choir.failed', { e: String(e) })))
  })

  // The rehearsal code (and QR code) is fetched when it changes; between
  // changes only the countdown bar moves, so screen readers hear the new
  // code once, not a number every second.
  let left = $state(0)
  $effect(() => {
    if (!(showCode || present) || !current) return
    let stop = false
    let timer = 0
    const fetchCode = async () => {
      if (stop) return
      try {
        code = await api.conductorRehearsalCode(current)
        left = code.seconds_left
      } catch (e) {
        msg = String(e)
      }
    }
    const tick = async () => {
      if (stop) return
      left -= 1
      if (left <= 0) await fetchCode()
      timer = setTimeout(tick, 1000) as unknown as number
    }
    fetchCode().then(() => (timer = setTimeout(tick, 1000) as unknown as number))
    return () => {
      stop = true
      clearTimeout(timer)
    }
  })
  const stepText = (s: number) => (s === 30 ? t('cfg.step30') : s === 60 ? t('cfg.step60') : t('cfg.step180'))

  let myName = $state('')
  const saveName = () =>
    run(async () => {
      info = await api.conductorSetName(myName.trim())
    })
  const cur = $derived(info?.choirs.find((c) => c.choir_id === current) ?? null)

  const suggest = () =>
    run(async () => {
      inv.password = await api.conductorSuggestPassword()
    })

  const invite = () =>
    run(async () => {
      if (!inv.name.trim() || !inv.email.trim()) {
        msg = t('cond.needNameEmail')
        return
      }
      if (inv.method === 'password' && !inv.password.trim()) inv.password = await api.conductorSuggestPassword()
      const r = await api.conductorInvite(
        current,
        inv.name.trim(),
        inv.part.trim(),
        inv.email.trim(),
        inv.method,
        inv.method === 'password' ? inv.password.trim() : null,
        i18n.lang === 'sv',
      )
      made = { code: r.code, link: r.link, mailto: r.mailto, password: inv.method === 'password' ? inv.password.trim() : null, name: inv.name.trim() }
      inv = { name: '', part: '', email: '', method: inv.method, password: '' }
      roster = await api.conductorRoster(current)
    })

  const openMail = () =>
    run(async () => {
      if (made) await invoke('conductor_open_mail', { url: made.mailto })
    })

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text)
      msg = t('cond.copied')
    } catch {
      msg = text
    }
  }

  const revoke = (id: string, name: string) =>
    run(async () => {
      if (!(await confirmBox(t('cond.revokeAsk', { name })))) return
      await api.conductorRevoke(current, id)
      roster = await api.conductorRoster(current)
    })

  const dropInvite = (id: string) =>
    run(async () => {
      await api.conductorDeleteInvite(current, id)
      roster = await api.conductorRoster(current)
    })
</script>

<svelte:window onkeydown={(e) => present && e.key === 'Escape' && (present = false)} />
<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="choir glass" role="dialog" aria-label={t('choir.title')}>
  <h3>{isConductor() ? t('cond.title') : t('choir.title')}</h3>

  {#if isConductor()}
    {#if info}
      {#if info.choirs.length}
        <p class="hint">
          {info.registered ? t('cond.signedIn', { name: info.name, server: info.server }) : t('cond.noServer', { name: info.name })}
        </p>
        <div class="row">
          <label
            >{t('cond.choir')}
            <select bind:value={current} aria-label={t('cond.choir')}>
              {#each info.choirs as c (c.choir_id)}<option value={c.choir_id}>{c.local ? t('cond.choirFolder', { name: c.name }) : c.name}</option>{/each}
            </select>
          </label>
          <button onclick={() => onsettings?.('choirs')}>{t('cfg.manageChoirs')}</button>
        </div>
        <!-- A folder choir has no invitations; say how to get them. -->
        {#if info.registered && (!cur || cur.local)}
          <p class="hint" role="note">{t('cond.serverChoirHint')}</p>
        {/if}
      {:else}
        <p>{t('cond.startIntro')}</p>
        <label>{t('cond.name')} <input bind:value={myName} autocomplete="name" onblur={() => myName.trim() && myName.trim() !== info?.name && saveName()} /></label>
        <div class="row">
          <button class="primary" onclick={() => onsettings?.('choirs')}>{t('cfg.makeChoir')}</button>
          {#if !info.registered}<button onclick={() => onsettings?.('account')}>{t('cfg.connect')}</button>{/if}
        </div>
      {/if}
      {#if info.choirs.length && !info.registered}
        <p class="hint">{t('cfg.connectHint')} <button class="link" onclick={() => onsettings?.('account')}>{t('cfg.connect')}</button></p>
      {/if}

      {#if cur?.local}
        <h4>{t('cond.localJoinTitle')}</h4>
        <p class="hint">{t('cond.localJoinHint', { folder: cur.folder ?? '' })}</p>
        <p class="fp">{t('cond.checkCode')} <b class="pw">{info.fingerprint}</b></p>
      {/if}
      {#if current && cur && !cur.local}
        <h4>{t('cond.codeTitle')}</h4>
        <p class="hint">{t('cond.codeHint')}</p>
        <div class="row">
          <button aria-pressed={showCode} onclick={() => (showCode = !showCode)}>{showCode ? t('cond.hideCode') : t('cond.showCode')}</button>
          <button onclick={() => (present = true)}>{t('cond.present')}</button>
          <button class="link" onclick={() => onsettings?.('code')}>{t('cfg.codeSettings')}</button>
        </div>
        {#if showCode && code}
          <div class="codebox">
            <div>
              <p class="bigcode" aria-live="polite" aria-label={t('cond.codeNow', { code: code.code.split('').join(' ') })}>
                {code.code.slice(0, 3)}&nbsp;{code.code.slice(3)}
              </p>
              <div class="bar" aria-hidden="true"><span style="transform: scaleX({Math.max(0, left) / code.step})"></span></div>
              <p class="hint">{t('cond.codeEvery', { step: stepText(code.step) })}</p>
            </div>
            {#if code.qr_svg}
              <figure class="qr">
                <!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG made by our own Rust QR encoder -->
                <div class="qrimg" role="img" aria-label={t('cond.qrLabel')}>{@html code.qr_svg}</div>
                <figcaption class="hint">{t('cond.qrCaption')}</figcaption>
              </figure>
            {/if}
          </div>
        {/if}

        <h4>{t('cond.invite')}</h4>
        <div class="grid">
          <label>{t('cond.memberName')} <input bind:value={inv.name} /></label>
          <label>{t('cond.part')} <input bind:value={inv.part} placeholder="Alt 1" /></label>
          <label>{t('cond.email')} <input bind:value={inv.email} type="email" /></label>
          <fieldset>
            <legend>{t('cond.factor')}</legend>
            <label><input type="radio" bind:group={inv.method} value="password" /> {t('cond.byPassword')}</label>
            <label><input type="radio" bind:group={inv.method} value="code" /> {t('cond.byCode')}</label>
          </fieldset>
          {#if inv.method === 'password'}
            <label
              >{t('cond.password')} <input bind:value={inv.password} autocomplete="off" />
              <button onclick={suggest} disabled={busy}>{t('cond.suggest')}</button></label
            >
          {/if}
        </div>
        <div class="row"><button class="primary" disabled={busy} onclick={invite}>{t('cond.makeInvite')}</button></div>
        {#if made}
          <div class="made glass" role="status">
            <p>{t('cond.inviteMade', { name: made.name })}</p>
            <p>{t('cond.inviteCode')} <b class="pw">{made.code}</b></p>
            {#if made.password}<p>{t('cond.tellPassword')} <b class="pw">{made.password}</b></p>{/if}
            <div class="row">
              <button onclick={openMail}>{t('cond.openMail')}</button>
              <button onclick={() => copy(made!.link)}>{t('cond.copyLink')}</button>
            </div>
          </div>
        {/if}

        <h4>{t('cond.members')}</h4>
        {#if roster}
          {#if roster.members.length}
            <ul class="people">
              {#each roster.members as m (m.member_id)}
                <li>
                  <span><b>{m.name}</b> · {m.part || '–'} · {m.device_name}{m.via === 'qr' ? ` · ${t('cond.viaQr')}` : ''}{m.revoked ? ` · ${t('cond.revoked')}` : ''}</span>
                  {#if !m.revoked}<button onclick={() => revoke(m.member_id, m.name)} aria-label={t('cond.revokeOne', { name: m.name })}
                      >{t('cond.revoke')}</button
                    >{/if}
                </li>
              {/each}
            </ul>
          {:else}<p class="hint">{t('cond.noMembers')}</p>{/if}
          {#if roster.invites.some((i) => !i.used)}
            <h4>{t('cond.pending')}</h4>
            <ul class="people">
              {#each roster.invites.filter((i) => !i.used) as i (i.invite_id)}
                <li>
                  <span>{i.name} · {i.email} · {i.method === 'code' ? t('cond.byCode') : t('cond.byPassword')}{i.locked ? ` · ${t('cond.locked')}` : ''}</span>
                  <button onclick={() => dropInvite(i.invite_id)} aria-label={t('cond.dropInvite', { name: i.name })}>{t('common.delete')}</button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}

      {/if}
    {/if}
  {:else}
    <p class="hint">{t('choir.intro', { app: appName() })}</p>
    {#each memberships as m (m.choir_id)}
      <div class="member glass">
        <p><b>{m.choir_name}</b> · {t('choir.conductor', { name: m.conductor_name })}</p>
        <p class="hint">{t('choir.you', { name: m.name, part: m.part || '–' })}</p>
        {#if m.folder}<p class="hint">{t('choir.folder', { folder: m.folder })}</p>{/if}
        <p class="hint">{t('cond.checkCode')} <b>{m.fingerprint}</b></p>
        <div class="row">
          {#if touchOS}
            <button onclick={() => pickMemberFolder(m)} disabled={busy}>{t('choir.chooseFolder')}</button>
            {#if m.server && m.folder}<button onclick={() => setMemberFolder(m)} disabled={busy}>{t('choir.folderOff')}</button>{/if}
          {:else if m.server && !android}
            <!-- Android has no folder picker yet and cannot read Drive by path: the server brings the sets. -->
            <input bind:value={folderInput[m.choir_id]} placeholder={t('choir.folderPh')} aria-label={t('choir.folderLabel')} />
            <button onclick={() => setMemberFolder(m)} disabled={busy}>{m.folder ? t('choir.folderOff') : t('choir.folderOn')}</button>
          {/if}
          <button onclick={() => leave(m)} disabled={busy}>{t('choir.leave')}</button>
        </div>
      </div>
    {/each}
    {#if memberships.length}
      <div class="row"><button class="primary" disabled={busy} onclick={() => run(sync)}>{t('choir.syncNow')}</button></div>
    {/if}
    <h4>{t('choir.join')}</h4>
    <label class="col"
      >{t('choir.link')}
      <input bind:value={link} placeholder="KQ7M-2XPA" autocapitalize="characters" autocomplete="off" spellcheck="false" />
    </label>
    {#if passFor}
      <!-- COND-11: the room's QR code: just your name and part. -->
      <p class="hint" role="note">{t('choir.passHint')}</p>
      <label>{t('cond.memberName')} <input bind:value={pj.name} autocomplete="name" /></label>
      <label>{t('cond.part')} <input bind:value={pj.part} placeholder="Alt 1" /></label>
      <div class="row"><button class="primary" disabled={busy || !pj.name.trim()} onclick={passJoin}>{t('choir.joinBtn')}</button></div>
    {:else}
      <label>{t('choir.secret')} <input bind:value={secret} autocomplete="one-time-code" /></label>
      <p class="hint">{t('choir.secretHint')}</p>
      <div class="row"><button class="primary" disabled={busy || !link.trim() || !secret.trim()} onclick={join}>{t('choir.joinBtn')}</button></div>
    {/if}
    {#if !android}
    <details>
      <summary>{t('choir.folderJoinTitle')}</summary>
      <p class="hint">{t('choir.folderJoinHint')}</p>
      <div class="grid">
        {#if touchOS}
          <div class="row">
            <button onclick={pickFolder} disabled={busy}>{t('choir.chooseFolder')}</button>
            {#if fjLabel}<span class="hint">{fjLabel}</span>{/if}
          </div>
        {:else}
          <label>{t('choir.folderLabel')} <input bind:value={fj.folder} placeholder={t('choir.folderPh')} class="wide" /></label>
        {/if}
        <label>{t('cond.memberName')} <input bind:value={fj.name} autocomplete="name" /></label>
        <label>{t('cond.part')} <input bind:value={fj.part} placeholder="Alt 1" /></label>
      </div>
      <div class="row">
        <button class="primary" disabled={busy || !fj.folder.trim() || !fj.name.trim()} onclick={joinFolder}>{t('choir.folderJoinBtn')}</button>
      </div>
    </details>
    {/if}
  {/if}

  {#if msg}<p role="status" class="msg">{msg}</p>{/if}
  <button class="close" onclick={onclose}>{t('common.close')}</button>
</div>

{#if present && code && cur}
  <!-- COND-05/11: the rehearsal screen: code and QR code, big. -->
  <div class="present" role="dialog" aria-modal="true" aria-label={t('cond.presentTitle', { choir: cur.name })}>
    <h2>{t('cond.presentTitle', { choir: cur.name })}</h2>
    <div class="pbody">
      {#if code.qr_svg}
        <div class="pqr" role="img" aria-label={t('cond.qrLabel')}>
          <!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG made by our own Rust QR encoder -->
          {@html code.qr_svg}
        </div>
      {/if}
      <div class="pcode">
        <p class="hint">{code.qr_svg ? t('cond.presentScan') : t('cond.presentType')}</p>
        <p class="huge" aria-live="polite" aria-label={t('cond.codeNow', { code: code.code.split('').join(' ') })}>
          {code.code.slice(0, 3)}&nbsp;{code.code.slice(3)}
        </p>
        <div class="bar" aria-hidden="true"><span style="transform: scaleX({Math.max(0, left) / code.step})"></span></div>
        <p class="hint">{t('cond.codeEvery', { step: stepText(code.step) })}</p>
      </div>
    </div>
    <button class="close" onclick={() => (present = false)}>{t('common.close')}</button>
  </div>
{/if}

<style>
  .codebox {
    display: flex;
    gap: 1rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .bar {
    height: 0.25rem;
    border-radius: 0.125rem;
    background: color-mix(in srgb, currentColor 15%, transparent);
    overflow: hidden;
    width: 100%;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 1s linear;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span {
      transition: none;
    }
  }
  .qr {
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.25rem;
  }
  .qrimg {
    width: 10rem;
    height: 10rem;
  }
  .qrimg :global(svg),
  .pqr :global(svg) {
    width: 100%;
    height: 100%;
  }
  .link {
    background: none;
    border: 0;
    color: var(--accent);
    text-decoration: underline;
    font: inherit;
    padding: 0;
    cursor: pointer;
  }
  .present {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: var(--bg, #fff);
    color: var(--fg, #000);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1.5rem;
    padding: 2rem;
  }
  .present h2 {
    margin: 0;
  }
  .pbody {
    display: flex;
    gap: 3rem;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
  }
  .pqr {
    width: min(60vh, 80vw);
    height: min(60vh, 80vw);
  }
  .pcode {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    align-items: center;
    min-width: 16rem;
  }
  .huge {
    font-size: 6rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    font-variant-numeric: tabular-nums;
    margin: 0;
  }
  .sheetbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 40;
  }
  .choir {
    position: fixed;
    z-index: 41;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(40rem, 92vw);
    max-height: 88vh;
    overflow: auto;
    padding: 1.25rem 1.375rem;
    border-radius: 1.125rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  h3,
  h4 {
    margin: 0.25rem 0 0;
  }
  p {
    margin: 0;
  }
  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  label.col {
    flex-direction: column;
    align-items: stretch;
  }
  input,
  select,
  textarea {
    font: inherit;
  }
  .wide {
    flex: 1;
    min-width: 12rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .grid {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 0;
    display: flex;
    gap: 1rem;
    flex-wrap: wrap;
  }
  legend {
    padding: 0;
    margin-bottom: 0.25rem;
  }
  .hint {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  details {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
    min-height: 2.75rem;
    display: flex;
    align-items: center;
  }
  .fp {
    font-size: 1.125rem;
  }
  .bigcode {
    font-size: 4rem;
    font-weight: 700;
    letter-spacing: 0.1em;
    font-variant-numeric: tabular-nums;
    color: var(--accent);
  }
  .made,
  .member {
    padding: 0.625rem 0.75rem;
    border-radius: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }
  .pw {
    font-family: ui-monospace, monospace;
  }
  .people {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .people li {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    justify-content: space-between;
  }
  .msg {
    font-size: 0.875rem;
  }
  button.primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .close {
    align-self: flex-end;
  }
</style>
