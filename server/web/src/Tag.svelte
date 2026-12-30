<script lang="ts">
  import Empty from './Empty.svelte'
  import FindDetails from './FindDetails.svelte'
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ask, known, scenesOf } from './lib/pages'
  import { num } from './lib/format'
  import { tagMatches } from './lib/find-details'
  import { app, device } from './lib/state.svelte'
  import { load, store } from './lib/tags.svelte'
  import { steady } from './lib/steady'
  import Examples from './Examples.svelte'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import SceneCard from './SceneCard.svelte'
  import TableHead from './TableHead.svelte'
  import TagEditor from './TagEditor.svelte'
  /** One tag: where it is in the tree, and its scenes. */
  let { id }: { id: number } = $props()
  let finding = $state(false)
  let t = $state<Schemas['Tag'] | null>(null), scenes = $state<Schemas['Card'][]>([]), total = $state(0), counted = $state(false), wrong = $state(''), below = $state(true), editing = $state(false), end = $state<HTMLElement>(), busy = false
  const query = () => ({ filter: { field: 'tags', op: 'any', value: [id], children: below }, sort: 'date', desc: true })
  async function read() { t ??= known<Schemas['Tag']>('/tags/' + id) ?? null; try { t = await ask<Schemas['Tag']>('/tags/' + id); wrong = '' } catch (e) { wrong = (e as Error).message } }
  $effect(() => { void id; untrack(() => { read(); load().catch(() => {}) }) })
  $effect(() => { const me = id, q = scenesOf('tags', me, below), had = known<Schemas['Page']>('/scenes/query', q); if (had && !untrack(() => scenes.length)) { scenes = had.items; counted = true; total = had.total } ask<Schemas['Page']>('/scenes/query', q).then(r => { if (me === id) { scenes = r.items; counted = true; total = r.total } }).catch(() => {}) })
  async function more() {
    if (busy || scenes.length >= total) return
    busy = true
    try { const r = await api.post<Schemas['Page']>('/scenes/query', { ...query(), offset: scenes.length, limit: 60 }); scenes = [...scenes, ...r.items] } finally { busy = false }
  }
  $effect(() => { if (!end) return; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' }); o.observe(end); return () => o.disconnect() })
  async function undo() { if (!store.done?.run) return; await api.post(`/runs/${store.done.run}/undo`, {}); store.done = { run: null, said: 'Put back as it was' }; await load(true); if (location.hash !== `#/tag/${id}`) location.hash = `#/tag/${id}`; read() }
</script>
<div class="head"><a class="back" href="#/tags"><Icon name="back" />Tags</a></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if t}
  <div class="tagtop">
    {#if t.picture}<span class="photo"><Photo name={t.name} hash={t.picture} sizes="120px" /></span>{/if}
    <div class="id">
      {#if t.path.length}<nav class="crumbs" aria-label="Above it">{#each t.path as p (p.id)}<a href="#/tag/{p.id}">{p.name}</a><span>›</span>{/each}</nav>{/if}
      <div class="tline"><h1>{t.name}</h1>{#if t.can_edit}<button class="headb" onclick={() => (editing = true)}><Icon name="pen" /><span class="say">Edit</span></button><button class="do" onclick={() => (finding = true)}><Icon name="search" />Find details</button>{/if}</div>
      {#if t.aliases.length}<p class="aka">Also {t.aliases.join(', ')}</p>{/if}
      <p class="tfacts">{#if t.category}<span class="chip1">{t.category}</span>{/if}<span>{num(t.scenes)} {t.scenes === 1 ? 'scene' : 'scenes'}</span>{#if t.total > t.scenes}<span>{num(t.total)} with those below</span>{/if}{#if t.moments}<span><Icon name="marker" />{num(t.moments)} moments</span>{/if}{#if t.performers}<span>{num(t.performers)} performers</span>{/if}{#each t.links as l}{#if l.page}<a class="ext1" href={l.page} target="_blank" rel="noreferrer">On {l.service}</a>{:else}<span>On {l.service}</span>{/if}{/each}</p>
      {#if t.details}<p class="about1">{t.details}</p>{/if}
    </div>
  </div>
  {#if store.done}<div class="strip" role="status"><span>{store.done.said}</span>{#if store.done.run}<button class="do" onclick={undo}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (store.done = null)}><Icon name="close" /></button></div>{/if}
  {#if t.parent_names.length > 1}<div class="trel"><h3>Above it</h3><div class="pchips">{#each t.parent_names as p (p.id)}<a class="chip1" href="#/tag/{p.id}">{p.name}</a>{/each}</div></div>{/if}
  {#if t.child_names.length}<div class="trel"><h3>Below it <span class="n">{num(t.child_names.length)}</span></h3><div class="pchips">{#each t.child_names as c (c.id)}<a class="chip1" href="#/tag/{c.id}">{c.name}</a>{/each}</div></div>{/if}
  <Examples tag={t.id} name={t.name} />
  <div class="head"><h2>Scenes</h2><span class="n">{num(total)}</span>
    {#if t.children.length}<label class="tick"><input type="checkbox" bind:checked={below} />With the tags below it</label>{/if}
    <button class="do" onclick={() => app.only({ kind: 'tags', id: t!.id, name: t!.name })}>Filter scenes</button></div>
  <div class="grid" {@attach steady}>{#if device.cards === 'table'}<TableHead />{/if}{#each scenes as s (s.id)}<SceneCard scene={s} />{/each}</div>
  <div class="end" bind:this={end}>{#if counted && !total}<Empty text="No scenes have it." />{/if}</div>
{/if}
{#if editing && t}<TagEditor {t} close={() => (editing = false)} done={(run, gone) => { editing = false; store.done = { run, said: gone === undefined ? (run ? 'Saved' : 'Nothing changed') : gone ? 'Merged' : 'Deleted' }; if (gone) location.hash = `#/tag/${gone}`; else if (gone === 0) location.hash = '#/tags'; else read() }} />{/if}
{#if finding && t}<FindDetails wordsOnly search={words => tagMatches(id, words)} close={() => (finding = false)}
  save={async ({ match: _, ...changes }) => {
    const r = await api.change<Schemas['TagsChanged']>(`/tags/${id}`, { ...changes, keep_old_name: true })
    store.all = r.tags
    store.done = { run: r.run ?? null, said: changes.merge_into ? 'Merged' : r.run ? 'Saved' : 'Nothing changed' }
    if (changes.merge_into) location.hash = `#/tag/${changes.merge_into}`
    else await read()
  }} />{/if}

<style>
  .tline { flex-wrap: wrap }
</style>
