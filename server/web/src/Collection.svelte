<script lang="ts">
  import { between, holds } from './lib/stretch'
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { did } from './lib/collections.svelte'
  import { ask, known } from './lib/pages'
  import { num, time } from './lib/format'
  import { app } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import CollectionEdit from './CollectionEdit.svelte'
  import Did from './Did.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import ScanMany from './ScanMany.svelte'
  import Scanning from './Scanning.svelte'
  import SceneCard from './SceneCard.svelte'
  import Wash from './Wash.svelte'
  /** One collection: its scenes in order, and where to go on. */
  let { id }: { id: number } = $props()
  const me = untrack(() => id), scenes = `/collections/${me}/scenes`
  let k = $state<Schemas['Collection'] | null>(known<Schemas['Collection']>('/collections/' + me) ?? null), wrong = $state(''), end = $state<HTMLElement>(), busy = false, turn = 0
  const had = known<Schemas['Page']>(scenes)
  let items = $state.raw<Schemas['Card'][]>(had?.items ?? []), total = $state<number | null>(had?.total ?? null), editing = $state(false)
  async function read() {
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
    <div class="row2">
      {#if k.next}<a class="do main" href="#/scene/{k.next.scene}/{Math.floor(k.next.at)}/play"><Icon name="play" />Continue with {num(k.next.part)}{k.next.at ? ` from ${time(k.next.at)}` : ''}</a>{/if}
      {#if k.first}<a class="do" class:main={!k.next} href="#/scene/{k.first}/0/play">{#if !k.next}<Icon name="play" />{/if}Play from the start</a>{/if}
      {#if app.me?.can_edit}<button class="do" onclick={() => (editing = true)}><Icon name="pen" />Edit</button>{#if k.scenes}<button class="do" aria-pressed={choosing} onclick={() => (choosing ? stop() : (choosing = true))}><Icon name="check" />Select</button>{#if scanner}<button class="do" onclick={() => (scanning = true)}><Icon name="marker" />Run {scanner}</button>{/if}{/if}{/if}
    </div>
  </section>
  <Did changed={read} />
  <Scanning turn={scans} />
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="grid kin" {@attach steady} {@attach press} onclickcapture={pick}>{#each items as x, i (x.id)}<SceneCard scene={x} part={i + 1} />{/each}</div>
  <div class="end" bind:this={end}>{#if total === 0}<Empty text="No scenes in it yet. Add them from a scene’s own page, or choose several under Scenes with Select."><a class="do main start" href="#/scenes">Go to Scenes</a></Empty>{/if}</div>
{/if}
{#if choosing}<div id="bulk" role="region" aria-label="Selected"><b>{picked.length ? `${num(picked.length)} selected` : 'Tap the scenes you want'}{#if picked.length === 1}<small>{finger ? 'Hold' : 'Shift-click'} another for all between</small>{/if}</b>
  <div>{#if picked.length}<button class="do main" onclick={takeOut}><Icon name="minus" />Take out</button>{/if}</div>
  <button class="ex" aria-label="Stop selecting" onclick={stop}><Icon name="close" /></button></div>{/if}
{#if scanning && k}<ScanMany n={k.scenes} what={{ collection: k.id }} close={() => (scanning = false)} started={() => { scanning = false; scans++ }} />{/if}
{#if editing && k}<CollectionEdit {k} close={() => (editing = false)} done={read} />{/if}
<style>
  .khead { margin: 4px 0 24px; }
  .khead h1 { font-stretch: var(--tight); font-weight: 800; font-size: clamp(32px, 5vw, 52px); line-height: 1.05; overflow-wrap: anywhere; }
  .row2 { margin-top: 18px; }
  .row2 .do { display: inline-flex; align-items: center; gap: 8px; }
  .row2 :global(svg) { width: 18px; height: 18px; }
</style>
