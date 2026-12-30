<script lang="ts">
  import { between, holds } from './lib/stretch'
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { did, going } from './lib/collections.svelte'
  import { ask, known } from './lib/pages'
  import { num, time } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import CollectionEdit from './CollectionEdit.svelte'
  import CollectionOrder from './CollectionOrder.svelte'
  import Did from './Did.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import ScanMany from './ScanMany.svelte'
  import Scanning from './Scanning.svelte'
  import SceneCard from './SceneCard.svelte'
  import TableHead from './TableHead.svelte'
  import Wash from './Wash.svelte'
  /** One collection: its scenes in order, and where to go on. */
  let { id }: { id: number } = $props()
  const me = untrack(() => id), scenes = `/collections/${me}/scenes`
  let k = $state<Schemas['Collection'] | null>(known<Schemas['Collection']>('/collections/' + me) ?? null), wrong = $state(''), end = $state<HTMLElement>(), busy = false, turn = 0, held = false
  going.id = me
  const had = known<Schemas['Page']>(scenes)
  let items = $state.raw<Schemas['Card'][]>(had?.items ?? []), total = $state<number | null>(had?.total ?? null), editing = $state(false), ordering = $state(false)
  // While its order is being changed here, what was asked before is out of date. It is read again when that is done.
  const hold = () => { held = true; turn++ }
  async function read() {
    if (held) return
    const now = ++turn
    try {
      // As many as were shown stay shown.
      const n = untrack(() => items.length), [x, p] = await Promise.all([ask<Schemas['Collection']>('/collections/' + me), ask<Schemas['Page']>(n > 60 ? `${scenes}?limit=${Math.min(n, 500)}` : scenes)])
      if (now === turn) { k = x; items = p.items; total = p.total; wrong = '' }
    } catch (e) { if (now === turn) wrong = (e as Error).message }
  }
  // Again when it changed elsewhere.
  $effect(() => { void app.revision; untrack(read) })
  async function more() {
    if (busy || total == null || items.length >= total) return
    busy = true
    const now = turn
    try {
      const r = await api.get<Schemas['Page']>(`${scenes}?offset=${items.length}`), have = new Set(items.map(s => s.id))
      if (now === turn) { items = [...items, ...r.items.filter(s => !have.has(s.id))]; total = r.items.length ? r.total : items.length }
    } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  $effect(() => { if (!end) return; void items; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' }); o.observe(end); return () => o.disconnect() })
  // Choosing some, to take them out.
  let choosing = $state(false), picked = $state<number[]>([]), last: number | null = null
  $effect(() => { document.documentElement.toggleAttribute('data-choosing', choosing); return () => document.documentElement.removeAttribute('data-choosing') })
  $effect(() => { void items; for (const c of document.querySelectorAll<HTMLElement>('.kin .card[data-id]')) c.classList.toggle('picked1', choosing && picked.includes(+c.dataset.id!)) })
  function stop() { choosing = false; picked = []; last = null }
  /** All between the one tapped last and this one. */
  function reach(id: number) { picked = [...new Set([...picked, ...between(items.map(s => s.id), last, id)])]; last = id }
  const press = holds(() => choosing, c => { navigator.vibrate?.(10); reach(+c.dataset.id!) }), finger = !matchMedia('(hover:hover)').matches
  function pick(e: MouseEvent) {
    if (!choosing) return
    const c = (e.target as HTMLElement).closest<HTMLElement>('.card[data-id]')
    if (!c) return
    e.preventDefault(); e.stopPropagation()
    const i = +c.dataset.id!
    if (e.shiftKey) return reach(i)
    last = i
    picked = picked.includes(i) ? picked.filter(x => x !== i) : [...picked, i]
  }
  async function usePicture(hash: string) {
    try { const r = await api.change<Schemas['CollectionChanged']>('/collections/' + me, { picture: hash }); stop(); did(r.run, hash ? 'This is its picture now' : 'It has the picture of its first scene again'); read() } catch (e) { wrong = (e as Error).message }
  }
  const one = $derived(picked.length === 1 ? items.find(s => s.id === picked[0]) : undefined)
  async function takeOut() {
    try { const r = await api.post<Schemas['CollectionChanged']>(`/collections/${me}/remove`, { scenes: picked }); stop(); did(r.run, `Took out ${num(r.scenes)} ${r.scenes === 1 ? 'scene' : 'scenes'}`); read() } catch (e) { wrong = (e as Error).message }
  }
  // Letting the plugin that finds moments go through all of it.
  let scanning = $state(false), scans = $state(0)
  const scanner = $derived(app.me?.made_by.find(m => m.kind === 'moments')?.name)
</script>
<div class="head"><a class="back" href="#/collections"><Icon name="back" />Collections</a></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if k}
  <Wash hash={k.picture ?? null} />
  <section class="khead">
    <h1>{k.name}</h1>
    <p class="tfacts"><span>{num(k.scenes)} {k.scenes === 1 ? 'scene' : 'scenes'}</span>{#if k.duration}<span>{time(k.duration)} in all</span>{/if}</p>
    {#if k.details}<p class="about1">{k.details}</p>{/if}
    {#if k.first}<div class="kplay">
      {#if k.next}<a class="do main" href="#/scene/{k.next.scene}/{Math.floor(k.next.at)}/play"><Icon name="play" />Continue with {num(k.next.part)}{k.next.at ? ` from ${time(k.next.at)}` : ''}</a>{/if}
      <a class="do" class:main={!k.next} href="#/scene/{k.first}/0/play">{#if !k.next}<Icon name="play" />{/if}Play from the start</a>
    </div>{/if}
    {#if app.me?.can_edit}<div class="ktools" role="group" aria-label="Change this collection">
      {#if k.scenes}<button aria-pressed={choosing} onclick={() => { ordering = false; choosing ? stop() : (choosing = true) }}><Icon name="check" />Select</button>{/if}
      {#if k.scenes > 1}<button aria-pressed={ordering} onclick={() => { stop(); ordering = !ordering }}><Icon name="sort" />{ordering ? 'Done' : 'Order'}</button>{/if}
      <button onclick={() => (editing = true)}><Icon name="pen" />Edit</button>
      {#if k.scenes && scanner}<button onclick={() => (scanning = true)}><Icon name="marker" />Run {scanner}</button>{/if}
    </div>{/if}
  </section>
  <Did changed={read} />
  <Scanning turn={scans} />
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  {#if ordering}<CollectionOrder collection={me} {items} total={total ?? items.length} put={l => (items = l)} {hold} done={() => { held = false; read() }} />
  {:else}<div class="grid kin" {@attach steady} {@attach press} onclickcapture={pick}>{#if device.cards === 'table'}<TableHead />{/if}{#each items as x, i (x.id)}<SceneCard scene={x} part={i + 1} />{/each}</div>{/if}
  <div class="end" bind:this={end}>{#if total === 0}<Empty text="No scenes in it yet. Add them from a scene’s own page, or choose several under Scenes with Select."><a class="do main start" href="#/scenes">Go to Scenes</a></Empty>{/if}</div>
{/if}
{#if choosing}<div id="bulk" role="region" aria-label="Selected"><b>{picked.length ? `${num(picked.length)} selected` : 'Tap the scenes you want'}{#if picked.length === 1}<small>{finger ? 'Hold' : 'Shift-click'} another for all between</small>{/if}</b>
  <div>{#if one?.cover}<button class="do" onclick={() => usePicture(one!.cover!)}>Use as picture</button>{/if}{#if picked.length}<button class="do main" onclick={takeOut}><Icon name="minus" />Take out</button>{/if}</div>
  <button class="ex" aria-label="Stop selecting" onclick={stop}><Icon name="close" /></button></div>{/if}
{#if scanning && k}<ScanMany n={k.scenes} what={{ collection: k.id }} close={() => (scanning = false)} started={() => { scanning = false; scans++ }} />{/if}
{#if editing && k}<CollectionEdit {k} close={() => (editing = false)} done={read} plain={() => { editing = false; usePicture('') }} />{/if}
<style>
  .khead { margin: 4px 0 24px; }
  .khead h1 { font-stretch: var(--tight); font-weight: 800; font-size: clamp(32px, 5vw, 52px); line-height: 1.05; overflow-wrap: anywhere; }
  .kplay { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; } .kplay .do { display: inline-flex; align-items: center; justify-content: center; gap: 8px; min-height: 44px; }
  /* Playing is what one comes for. What changes the collection is one quiet bar below it. */
  .ktools { display: inline-flex; max-width: 100%; margin-top: 10px; padding: 3px; border-radius: calc(14px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); }
  .ktools button { display: flex; align-items: center; justify-content: center; gap: 8px; min-width: 0; min-height: 40px; padding: 0 16px; border-radius: calc(11px * var(--rs)); color: var(--dim); font-weight: 600; }
  .ktools button:hover { color: var(--ink); } .ktools [aria-pressed=true] { background: var(--ink); color: var(--bg); } .ktools [aria-pressed=true]:hover { color: var(--bg); }
  .kplay :global(svg), .ktools :global(svg) { flex: none; width: 18px; height: 18px; }
  @media (max-width: 760px) {
    .khead { margin-bottom: 16px; } .kplay .do { flex: 1 1 auto; }
    .ktools { display: flex; } .ktools button { flex: 1 1 auto; flex-direction: column; gap: 3px; min-height: 52px; padding: 4px 8px; font-size: 13px; line-height: 1.2; }
  }
</style>
