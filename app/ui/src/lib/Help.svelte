<script lang="ts">
  // HELP-01: the in-app help. Topics for this platform and edition from
  // helpText.ts, a search over titles, keywords and text, and the
  // introduction to start again. Wide screens show the topics beside the
  // text; narrow ones show the list, then one topic with a way back.
  import { t, i18n, helpTopics } from './i18n.svelte'
  import type { Topic } from './i18n.svelte'
  import { helpCtx } from './helpCtx'

  let { onclose, ontour, start = '' }: { onclose: () => void; ontour: () => void; start?: string } = $props()

  const topics: Topic[] = $derived(helpTopics(i18n.lang, helpCtx()))
  let query = $state('')
  // svelte-ignore state_referenced_locally
  let current = $state(start || (matchMedia('(min-width: 40.01rem)').matches ? 'start' : ''))
  let box: HTMLDivElement | undefined = $state()
  let searchEl: HTMLInputElement | undefined = $state()

  const text = (tp: Topic) =>
    [tp.title, tp.keywords, ...tp.blocks.flatMap((b) => [b.h, b.p, b.tip, ...(b.steps ?? [])])].join(' ').toLowerCase()
  const shown = $derived.by(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
    return words.length ? topics.filter((tp) => words.every((w) => text(tp).includes(w))) : topics
  })
  const topic = $derived(topics.find((tp) => tp.id === current) ?? null)

  $effect(() => {
    // A keyboard pops up on touch screens; there the list comes first.
    if (!matchMedia('(pointer: coarse)').matches) queueMicrotask(() => searchEl?.focus({ preventScroll: true }))
    else queueMicrotask(() => box?.focus({ preventScroll: true }))
  })

  function open(id: string) {
    current = id
    queueMicrotask(() => box?.querySelector<HTMLElement>('article h3')?.focus())
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault()
      onclose()
    }
  }
</script>

<div class="helpbg" role="presentation" onclick={onclose}></div>
<div class="help glass" class:reading={!!topic} role="dialog" aria-modal="true" aria-labelledby="help-h" tabindex="-1" bind:this={box} onkeydown={key}>
  <header>
    <h2 id="help-h">{t('help.title')}</h2>
    <input
      type="search"
      bind:this={searchEl}
      bind:value={query}
      placeholder={t('help.search')}
      aria-label={t('help.search')}
      oninput={() => (current = '')}
    />
    <button class="close" onclick={onclose}>{t('common.close')}</button>
  </header>
  <div class="body">
    <nav aria-label={t('help.topics')}>
      <ul>
        {#each shown as tp (tp.id)}
          <li>
            <button class:on={current === tp.id} aria-current={current === tp.id ? 'page' : undefined} onclick={() => open(tp.id)}
              >{tp.title}</button
            >
          </li>
        {:else}
          <li class="none">{t('help.noHits')}</li>
        {/each}
      </ul>
      <button class="tourbtn" onclick={ontour}>{t('help.tour')}</button>
    </nav>
    {#if topic}
      <article aria-labelledby="topic-h">
        <button class="back" onclick={() => (current = '')}><span aria-hidden="true">‹</span> {t('help.allTopics')}</button>
        <h3 id="topic-h" tabindex="-1">{topic.title}</h3>
        {#each topic.blocks as b, k (k)}
          {#if b.h}<h4>{b.h}</h4>{/if}
          {#if b.p}<p>{b.p}</p>{/if}
          {#if b.steps}
            <ol>
              {#each b.steps as s, n (n)}<li>{s}</li>{/each}
            </ol>
          {/if}
          {#if b.tip}<p class="tip"><b>{t('help.tip')}:</b> {b.tip}</p>{/if}
        {/each}
        {#if topic.id === 'start'}<button class="primary" onclick={ontour}>{t('help.tour')}</button>{/if}
      </article>
    {/if}
  </div>
</div>

<style>
  .helpbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 60;
  }
  .help {
    position: fixed;
    z-index: 61;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(56rem, 94vw);
    height: min(44rem, 90vh);
    border-radius: 1.125rem;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  header {
    display: flex;
    gap: 0.75rem;
    align-items: center;
    padding: 0.875rem 1rem;
    border-bottom: 1px solid var(--glass-border);
  }
  header h2 {
    margin: 0;
    font-size: 1.25rem;
  }
  header input {
    flex: 1;
    min-width: 0;
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  nav {
    width: 16rem;
    flex: none;
    overflow: auto;
    padding: 0.5rem;
    border-right: 1px solid var(--glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  nav ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
  }
  nav li button {
    width: 100%;
    justify-content: flex-start;
    text-align: left;
    background: transparent;
  }
  nav li button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .none {
    padding: 0.5rem;
  }
  .tourbtn {
    margin-top: auto;
  }
  article {
    flex: 1;
    overflow: auto;
    padding: 1rem 1.25rem 1.5rem;
    line-height: 1.5;
    -webkit-user-select: text;
    user-select: text;
  }
  article h3 {
    margin: 0 0 0.5rem;
    font-size: 1.25rem;
  }
  article h4 {
    margin: 1rem 0 0.25rem;
    font-size: 1rem;
  }
  article p {
    margin: 0.5rem 0;
  }
  article ol {
    margin: 0.5rem 0;
    padding-left: 1.5rem;
  }
  article li {
    margin: 0.25rem 0;
  }
  .tip {
    border-left: 0.1875rem solid var(--accent);
    padding-left: 0.75rem;
  }
  .back {
    display: none;
  }
  /* Narrow: the list, or one topic with a way back. */
  @media (max-width: 40rem) {
    nav {
      width: 100%;
      border-right: none;
    }
    .help.reading nav {
      display: none;
    }
    .back {
      display: inline-flex;
      margin-bottom: 0.5rem;
    }
  }
</style>
