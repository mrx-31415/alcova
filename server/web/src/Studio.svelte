<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  import SceneCard from './SceneCard.svelte'
  import StudioTile from './StudioTile.svelte'
  /** One studio: where it is among the others, who and what it is known for, and its scenes. */
  let { id }: { id: number } = $props()
  type Card = Schemas['Card']
  let s = $state<Schemas['Studio'] | null>(null), wrong = $state(''), scenes = $state<Card[]>([]), total = $state(0), below = $state(true), end = $state<HTMLElement>(), busy = false
  let people = $state<Schemas['Facet'][]>([]), cards = $state(new Map<number, Schemas['StudioCard']>())
  const of = (i: number, children = true) => ({ field: 'studio', op: 'any', value: [i], children })
  const query = () => ({ filter: of(id, below), sort: 'date', desc: true })
  async function read() {
    try {
      const me = id, got = await api.get<Schemas['Studio']>('/studios/' + id)
      if (me !== id) return
      s = got; wrong = ''
      const f = await api.post<Schemas['Facets']>('/scenes/facets', { filter: of(id), limit: 3 })
      if (me === id) people = f.performers
      // The tiles below it have the stills the list of studios has.
      if (got.children.length) api.get<Schemas['StudioCard'][]>('/studios').then(l => { if (me === id) cards = new Map(l.map(c => [c.id, c])) }).catch(() => {})
    } catch (e) { wrong = (e as Error).message }
  }
  $effect(() => { void id; untrack(read) })
  $effect(() => { void below; const me = id; api.post<Schemas['Page']>('/scenes/query', { ...query(), limit: 60 }).then(r => { if (me === id) { scenes = r.items; total = r.total } }).catch(() => {}) })
  async function more() {
    if (busy || scenes.length >= total) return
    busy = true
    try { const r = await api.post<Schemas['Page']>('/scenes/query', { ...query(), offset: scenes.length, limit: 60 }); scenes = [...scenes, ...r.items] } finally { busy = false }
  }
  $effect(() => { if (!end) return; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' }); o.observe(end); return () => o.disconnect() })
  const back = $derived(scenes.slice(0, 3).flatMap(x => (x.cover ? [x.cover] : [])))
  const is = (n: number, one: string) => `${num(n)} ${n === 1 ? one : one + 's'}`
</script>
<div class="head"><a class="back" href="#/studios"><Icon name="back" />Studios</a></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if s}
  <section class="sth">
    {#if back.length}<div class="sth-bg" aria-hidden="true">{#each back as h, i (i)}<Picture hash={h} sizes="40vw" />{/each}</div>{/if}
    <div class="sth-in">
      {#if s.picture}<span class="photo"><Photo name={s.name} hash={s.picture} sizes="120px" /></span>{/if}
      <div class="sth-id">
        {#if s.path.length}<nav class="crumbs" aria-label="Above it">{#each s.path as p (p.id)}<a href="#/studio/{p.id}">{p.name}</a><span>›</span>{/each}</nav>{/if}
        <h1>{s.name}</h1>
        {#if s.aliases.length}<p class="aka">Also {s.aliases.join(', ')}</p>{/if}
        <p class="tfacts"><span>{is(s.scenes, 'scene')}</span>{#if s.children.length}<span>{num(s.own)} of its own</span><span>{is(s.children.length, 'studio')} below it</span>{/if}{#if people[0]}<span>Most often {people.slice(0, 3).map(p => p.name).join(', ')}</span>{/if}</p>
        {#if s.details}<p class="about1">{s.details}</p>{/if}
      </div>
    </div>
  </section>
  {#if s.children.length}<section class="sth-below" aria-label="Studios below it"><h2>Below it</h2>
    <div class="sth-tiles">{#each s.children as c (c.id)}<StudioTile s={cards.get(c.id) ?? { id: c.id, name: c.name, picture: c.picture, scenes: c.scenes, own: 0, below: 0, covers: [] }} />{/each}</div></section>{/if}
  <div class="head"><h2>Scenes</h2><span class="n">{num(total)}</span>
    {#if s.children.length}<label class="tick"><input type="checkbox" bind:checked={below} />With the studios below it</label>{/if}
    <button class="do" onclick={() => app.only({ kind: 'studio', id: s!.id, name: s!.name })}>Filter scenes</button></div>
  <div class="grid">{#each scenes as x (x.id)}<SceneCard scene={x} />{/each}</div>
  <div class="end" bind:this={end}>{#if !total}No scenes yet.{/if}</div>
{/if}
<style>
  .sth { position: relative; overflow: hidden; border-radius: 22px; margin: 4px 0 22px; background: var(--up); }
  .sth-bg { position: absolute; inset: 0; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; opacity: .35; filter: blur(18px) saturate(1.2); transform: scale(1.15); }
  .sth-bg :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .sth::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, color-mix(in srgb, var(--bg) 70%, transparent), transparent); }
  .sth-in { position: relative; z-index: 1; display: flex; gap: 20px; align-items: flex-end; padding: 34px 26px 24px; }
  .sth-in .photo { flex: none; width: 110px; }
  .sth-id { min-width: 0; }
  .sth h1 { font-size: clamp(32px, 5vw, 52px); line-height: 1.05; overflow-wrap: anywhere; }
  .sth-below { margin-bottom: 22px; }
  .sth-below h2 { margin-bottom: 10px; }
  .sth-tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 14px; }
  @media (max-width: 760px) { .sth-in { padding: 26px 16px 18px; } .sth-in .photo { width: 72px; } .sth-tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; } }
</style>
