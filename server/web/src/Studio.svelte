<script lang="ts">
  import Empty from './Empty.svelte'
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ask, known, mostOften, scenesOf } from './lib/pages'
  import { num } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  import ScanMany from './ScanMany.svelte'
  import Scanning from './Scanning.svelte'
  import SceneCard from './SceneCard.svelte'
  import TableHead from './TableHead.svelte'
  /** One studio: where it is among the others, who and what it is known for, and its scenes. */
  let { id }: { id: number } = $props()
  type Card = Schemas['Card']
  let s = $state<Schemas['Studio'] | null>(null), wrong = $state(''), scenes = $state<Card[]>([]), total = $state(0), counted = $state(false), below = $state(true), end = $state<HTMLElement>(), busy = false
  let people = $state<Schemas['Facet'][]>([]), faces = $state<Record<number, string | null>>({})
  const of = (i: number, children = true) => ({ field: 'studio', op: 'any', value: [i], children })
  const query = () => ({ filter: of(id, below), sort: 'date', desc: true })
  async function faces1(me: number) {
    const f = await ask<Schemas['Facets']>('/scenes/facets', mostOften(me))
    if (me !== id) return
    people = f.performers
    for (const p of f.performers) {
      const was = known<Schemas['Performer']>('/performers/' + p.id)
      if (was) faces[p.id] = was.picture ?? null
      ask<Schemas['Performer']>('/performers/' + p.id).then(x => { if (me === id) faces[p.id] = x.picture ?? null }).catch(() => {})
    }
  }
  async function read() {
    try {
      const me = id
      s ??= known<Schemas['Studio']>('/studios/' + id) ?? null
      // Who is most often in it is asked alongside, not after.
      const f = known<Schemas['Facets']>('/scenes/facets', mostOften(id))
      if (f) people = f.performers
      faces1(me).catch(() => {})
      const got = await ask<Schemas['Studio']>('/studios/' + id)
      if (me !== id) return
      s = got; wrong = ''
    } catch (e) { wrong = (e as Error).message }
  }
  $effect(() => { void id; untrack(read) })
  $effect(() => { const me = id, q = scenesOf('studio', me, below), had = known<Schemas['Page']>('/scenes/query', q); if (had && !untrack(() => scenes.length)) { scenes = had.items; counted = true; total = had.total } ask<Schemas['Page']>('/scenes/query', q).then(r => { if (me === id) { scenes = r.items; counted = true; total = r.total } }).catch(() => {}) })
  async function more() {
    if (busy || scenes.length >= total) return
    busy = true
    try { const r = await api.post<Schemas['Page']>('/scenes/query', { ...query(), offset: scenes.length, limit: 60 }); scenes = [...scenes, ...r.items] } finally { busy = false }
  }
  $effect(() => { if (!end) return; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' }); o.observe(end); return () => o.disconnect() })
  const back = $derived(scenes.slice(0, 3).flatMap(x => (x.cover ? [x.cover] : [])))
  const is = (n: number, one: string) => `${num(n)} ${n === 1 ? one : one + 's'}`
  // Letting the plugin that finds moments go through the scenes shown here.
  let scanning = $state(false), scans = $state(0)
  const scanner = $derived(app.me?.can_edit ? app.me.made_by.find(m => m.kind === 'moments')?.name : undefined)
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
        <p class="tfacts"><span>{is(s.scenes, 'scene')}</span>{#if s.children.length}<span>{num(s.own)} of its own</span>{/if}</p>
        {#if s.children.length}<nav class="sth-below" aria-label="Studios below it"><span>Below it</span>{#each s.children as c (c.id)}<a class="chip1" href="#/studio/{c.id}">{c.name}<i>{num(c.scenes)}</i></a>{/each}</nav>{/if}
        {#if s.details}<p class="about1">{s.details}</p>{/if}
      </div>
    </div>
  </section>
  {#if people.length}<section class="sth-with" aria-label="Most often in its scenes"><h2>Most often in its scenes</h2>
    <div class="sth-people">{#each people as p (p.id)}<a href="#/performer/{p.id}"><span class="sth-face"><Photo name={p.name} hash={faces[p.id]} sizes="140px" /></span><b>{p.name}</b><small>{is(p.count, 'scene')}</small></a>{/each}</div></section>{/if}
  <div class="head"><h2>Scenes</h2><span class="n">{num(total)}</span>
    {#if s.children.length}<label class="tick"><input type="checkbox" bind:checked={below} />With the studios below it</label>{/if}
    <button class="do" onclick={() => app.only({ kind: 'studio', id: s!.id, name: s!.name })}>Filter scenes</button>
    {#if scanner && total}<button class="do" onclick={() => (scanning = true)}>Run {scanner}</button>{/if}</div>
  <Scanning turn={scans} />
  <div class="grid" {@attach steady}>{#if device.cards === 'table'}<TableHead />{/if}{#each scenes as x (x.id)}<SceneCard scene={x} />{/each}</div>
  <div class="end" bind:this={end}>{#if counted && !total}<Empty text="No scenes yet." />{/if}</div>
{/if}
{#if scanning && s}<ScanMany n={total} what={{ query: query() }} close={() => (scanning = false)} started={() => { scanning = false; scans++ }} />{/if}
<style>
  .sth { position: relative; overflow: hidden; border-radius: calc(22px * var(--rs)); margin: 4px 0 22px; background: var(--up); }
  .sth-bg { position: absolute; inset: 0; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; opacity: .35; filter: blur(18px) saturate(1.2); transform: scale(1.15); }
  .sth-bg :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .sth::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, color-mix(in srgb, var(--bg) 70%, transparent), transparent); }
  .sth-in { position: relative; z-index: 1; display: flex; gap: 20px; align-items: flex-end; padding: 34px 26px 24px; }
  .sth-in .photo { flex: none; width: 110px; }
  .sth-id { min-width: 0; }
  .sth h1 { font-size: clamp(32px, 5vw, 52px); line-height: 1.05; overflow-wrap: anywhere; }
  .sth-below { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; margin-top: 12px; }
  .sth-below > span { color: var(--dim); font-size: 14px; margin-right: 2px; }
  .sth-below i { font-style: normal; color: var(--dim); margin-left: 6px; font-size: .9em; }
  .sth-with { margin-bottom: 22px; }
  .sth-with h2 { margin-bottom: 10px; }
  .sth-people { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 14px; max-width: 900px; }
  .sth-people a { display: grid; gap: 2px; min-width: 0; }
  .sth-people b { margin-top: 6px; font-size: 14.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sth-people small { color: var(--dim); font-size: 13px; }
  .sth-people a:hover b { color: var(--accent); }
  .sth-face { display: block; aspect-ratio: 3 / 4; border-radius: calc(14px * var(--rs)); overflow: hidden; background: var(--up); }
  .sth-face :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  @media (max-width: 760px) { .sth-in { padding: 26px 16px 18px; } .sth-in .photo { width: 72px; } .sth-people { grid-template-columns: none; grid-auto-flow: column; grid-auto-columns: 30%; gap: 10px; overflow-x: auto; scroll-snap-type: x mandatory; } .sth-people a { scroll-snap-align: start; } }
</style>
