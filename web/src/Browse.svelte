<script lang="ts">
  import { api, type Kind } from './api'
  let { query, revision, pick }: { query: object; revision: number; pick: (kind: Kind, id: number, name: string) => void } = $props()
  type Entry = { id: number; name: string; count: number }
  type Facets = { total: number; tags: Entry[]; performers: Entry[]; studio: Entry[] }
  const tabs: [Kind, string][] = [['performers', 'Performers'], ['tags', 'Tags'], ['studio', 'Studios']]
  let tab = $state<Kind>('performers'), text = $state(''), byName = $state(false), data = $state.raw<Facets>(), error = $state('')
  $effect(() => {
    revision
    const c = new AbortController()
    api<Facets>('/scenes/facets', { ...query, limit: 100000 }, c.signal).then(d => { data = d; error = '' }, e => { if (!c.signal.aborted) error = e.message })
    return () => c.abort()
  })
  const list = $derived.by(() => {
    const t = text.trim().toLowerCase(), l = (data?.[tab] ?? []).filter(e => !t || e.name.toLowerCase().includes(t))
    return byName ? [...l].sort((a, b) => a.name.localeCompare(b.name)) : l
  })
  // Only draw what has been scrolled to: thousands of rows take longer to lay out than to fetch.
  const STEP = 120
  let shown = $state(STEP), box: HTMLDivElement
  $effect(() => { list; shown = STEP; if (box) box.scrollTop = 0 })
  function more() { if (shown < list.length && box.scrollTop + box.clientHeight * 3 > box.scrollHeight) shown += STEP }
</script>

<div class="browse" bind:this={box} onscroll={more}>
  <div class="top" role="tablist">
    {#each tabs as [k, label]}<button role="tab" aria-selected={tab === k} class:on={tab === k} onclick={() => tab = k}>{label} <span class="dim num">{data?.[k].length.toLocaleString() ?? ''}</span></button>{/each}
    <input type="search" placeholder="Find" aria-label="Find in this list" bind:value={text}>
    <button onclick={() => byName = !byName}>{byName ? 'By name' : 'Most scenes'}</button>
  </div>
  {#if error}<p>Couldn't load the list: {error}</p>{:else if data && !list.length}<p class="dim">Nothing matches.</p>{/if}
  <ul>{#each list.slice(0, shown) as e (e.id)}<li><button class="entry" onclick={() => pick(tab, e.id, e.name)}><span>{e.name}</span><span class="dim num">{e.count.toLocaleString()}</span></button></li>{/each}</ul>
</div>

<style>
  .browse { height:100%; overflow-y:auto; padding:0 12px 24px } .top { position:sticky; top:0; z-index:1; display:flex; flex-wrap:wrap; gap:8px; padding:4px 0 10px; background:var(--bg) } input { flex:1 1 140px; min-width:0 }
  ul { list-style:none; margin:0; padding:0; display:grid; grid-template-columns:repeat(auto-fill,minmax(min(100%,230px),1fr)); gap:6px } li { content-visibility:auto; contain-intrinsic-size:auto 40px }
  .entry { width:100%; min-height:40px; display:flex; justify-content:space-between; gap:10px; background:var(--panel); border-color:transparent; text-align:left } .entry span:first-child { overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
</style>
