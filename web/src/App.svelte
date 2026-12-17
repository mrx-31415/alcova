<script lang="ts">
  import { untrack } from 'svelte'
  import { api, fromHash, toHash, toQuery, type Jobs, type Kind, type Selection, type View } from './api'
  import Browse from './Browse.svelte'
  import EditBar from './EditBar.svelte'
  import Filters from './Filters.svelte'
  import Grid from './Grid.svelte'
  import JobsPanel from './JobsPanel.svelte'
  import PluginsPanel from './PluginsPanel.svelte'
  import { plugins } from './plugins.svelte'
  import SceneView from './SceneView.svelte'

  let view = $state.raw<View>(fromHash()), scene = $state(Number(new URLSearchParams(location.search).get('scene')) || 0), panel = $state<'' | 'jobs' | 'plugins'>(''), browse = $state(false), jobs = $state.raw<Jobs>()
  let total = $state(0), took = $state(0), revision = $state(0), offline = $state(false)
  const query = $derived(toQuery(view))
  const none: Selection = { all: false, ids: new Set() }
  let selecting = $state(false), selection = $state.raw(none)
  const selected = $derived(selection.all ? total - selection.ids.size : selection.ids.size)
  function toggle(id: number) { const ids = new Set(selection.ids); if (!ids.delete(id)) ids.add(id); selection = { ...selection, ids } }
  // "All" means all of what was on screen, so it ends when the filter changes. Picked scenes stay.
  const filter = $derived(JSON.stringify([query.filter, query.q]))
  $effect(() => { filter; untrack(() => { if (selection.all) selection = none }) })
  const active = $derived((jobs?.running.length ?? 0) + (jobs?.queued.reduce((n, q) => n + (q.paused ? 0 : q.count), 0) ?? 0))

  function change(v: Partial<View>) {
    const typing = Object.keys(v).length === 1 && 'q' in v
    // Picking a suggestion ends the search that found it, so Back shouldn't return to that text.
    if (v.chips && view.q && v.q === '') history.replaceState(null, '', toHash({ ...view, q: '' }))
    view = { ...view, ...v }
    // Typing shouldn't leave one history entry per letter.
    history[typing ? 'replaceState' : 'pushState'](null, '', toHash(view))
  }
  function pick(kind: Kind, id: number, name: string) { scene = 0; browse = false; change({ q: '', chips: [...view.chips.filter(c => c.kind !== kind || c.id !== id), { kind, id, name }] }) }

  // Bookmarked filters only hold ids, so look their names up.
  $effect(() => {
    const unnamed = view.chips.filter(c => !c.name)
    if (unnamed.length) api<{ kind: Kind; id: number; name: string | null }[]>('/names', unnamed.map(c => [c.kind, c.id])).then(r => {
      view = { ...view, chips: view.chips.map(c => c.name ? c : { ...c, name: r.find(x => x.kind === c.kind && x.id === c.id)?.name ?? 'Deleted' }) }
    }, () => {})
  })

  // Events only say that something changed; fetch at most once a second, however many arrive.
  const throttled = (f: () => void, ms: number) => { let t = 0; return () => { if (!t) t = window.setTimeout(() => { t = 0; f() }, ms) } }
  $effect(() => {
    const load = () => api<Jobs>('/jobs').then(j => jobs = j, () => {})
    const soon = throttled(load, 1000), plugs = throttled(plugins.load, 300), library = throttled(() => revision++, 3000)
    const es = new EventSource('/api/v1/events')
    es.onopen = () => { offline = false; load(); plugins.load() }
    es.onerror = () => offline = true
    es.onmessage = e => { const m = JSON.parse(e.data); if (m.type === 'badges') plugins.add(m.scenes); else if (m.type === 'plugins') plugs(); else if (m.type === 'library') library(); else soon() }
    return () => es.close()
  })
</script>

<svelte:window onpopstate={() => view = fromHash()} />
<main>
  <nav>
    <Filters {view} {change} />
    <button class:on={browse} aria-pressed={browse} onclick={() => browse = !browse}>Browse</button>
    <button class:on={selecting} aria-pressed={selecting} onclick={() => { selecting = !selecting; selection = none }}>Select</button>
    <button class:on={panel === 'plugins'} aria-expanded={panel === 'plugins'} onclick={() => panel = panel === 'plugins' ? '' : 'plugins'}>Plugins</button>
    <button class:on={panel === 'jobs'} aria-expanded={panel === 'jobs'} onclick={() => panel = panel === 'jobs' ? '' : 'jobs'}>Jobs{#if active}<span class="num">&nbsp;{active.toLocaleString()}</span>{/if}</button>
  </nav>
  <div class="status dim num">{total.toLocaleString()} scenes{#if took}&nbsp;· {took.toFixed(0)} ms{/if}{#if offline}<span class="off"> · Lost contact with the server, retrying</span>{/if}</div>
  <section><div class="grid"><Grid {query} {revision} open={id => scene = id} {selection} toggle={selecting ? toggle : undefined} bind:total bind:took />{#if browse}<div class="over"><Browse {query} {revision} {pick} /></div>{/if}</div>{#if panel === 'jobs'}<JobsPanel {jobs} close={() => panel = ''} />{:else if panel === 'plugins'}<PluginsPanel close={() => panel = ''} />{/if}</section>
  {#if selecting}<EditBar {selection} count={selected} {total} {query} all={() => selection = { all: true, ids: new Set() }} clear={() => selection = none} close={() => { selecting = false; selection = none }} edited={() => { if (selection.all) selection = none; revision++ }} />{/if}
</main>
{#if scene}{#key scene}<SceneView id={scene} close={() => scene = 0} {pick} />{/key}{/if}

<style>
  main { height:100%; display:flex; flex-direction:column } nav { display:flex; flex-wrap:wrap; gap:8px; padding:10px 12px 6px; align-items:start } .status { padding:0 14px 6px; font-size:13px } .off { color:var(--bad) }
  section { flex:1; min-height:0; display:flex } .grid { flex:1; min-width:0; position:relative } .over { position:absolute; inset:0; background:var(--bg) }
  @media (max-width:600px) { section { position:relative } section > :global(aside) { position:absolute; inset:0; z-index:2; width:100% } }
</style>
