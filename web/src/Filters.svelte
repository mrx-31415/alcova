<script lang="ts">
  import { api, type Chip, type Kind, type View } from './api'
  let { view, change }: { view: View; change: (v: Partial<View>) => void } = $props()
  type Hit = { kind: Kind; id: number; name: string; count: number }
  let text = $state(''), hits = $state<Hit[]>([]), at = $state(-1), focused = $state(false), timer = 0, ask = 0
  $effect(() => { text = view.q })
  const label = { tags: 'Tag', performers: 'Performer', studio: 'Studio' }

  function typed() {
    clearTimeout(timer); at = -1
    timer = window.setTimeout(async () => {
      change({ q: text.trim() })
      const mine = ++ask
      const r = text.trim().length > 1 ? await api<Hit[]>('/suggest?q=' + encodeURIComponent(text.trim())).catch(() => []) : []
      if (mine === ask) hits = r
    }, 120)
  }
  function add(h: Hit, not: boolean) {
    clearTimeout(timer); ask++
    text = ''; hits = []
    change({ q: '', chips: [...view.chips.filter(c => c.kind !== h.kind || c.id !== h.id), { kind: h.kind, id: h.id, name: h.name, not }] })
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && hits.length) { at = (at + 1) % hits.length; e.preventDefault() }
    else if (e.key === 'ArrowUp' && hits.length) { at = (at - 1 + hits.length) % hits.length; e.preventDefault() }
    else if (e.key === 'Enter') { if (hits[at]) add(hits[at], e.shiftKey); else hits = [] }
    else if (e.key === 'Escape') hits = []
  }
  const flip = (c: Chip) => change({ chips: view.chips.map(x => x === c ? { ...x, not: !x.not } : x) })
</script>

<div class="bar">
  <div class="search">
    <input type="search" placeholder="Search, or pick a tag, performer or studio" aria-label="Search" bind:value={text} oninput={typed} onkeydown={key} onfocus={() => focused = true} onblur={() => setTimeout(() => focused = false, 150)}>
    {#if focused && hits.length}
      <ul>{#each hits as h, i (h.kind + h.id)}<li class:at={i === at}>
        <button class="plain hit" onclick={() => add(h, false)}><span class="dim k">{label[h.kind]}</span>{h.name}<span class="dim num n">{h.count}</span></button>
        <button class="plain" onclick={() => add(h, true)}>Exclude</button></li>{/each}</ul>
    {/if}
  </div>
  <select aria-label="Rating" value={view.rating} onchange={e => change({ rating: +e.currentTarget.value })}><option value={0}>Any rating</option>{#each [1, 2, 3, 4, 5] as n}<option value={n}>{n}★ and up</option>{/each}</select>
  <select aria-label="Length" value={view.minutes} onchange={e => change({ minutes: +e.currentTarget.value })}><option value={0}>Any length</option>{#each [10, 20, 30, 45, 60] as n}<option value={n}>{n}+ min</option>{/each}</select>
  <select aria-label="Resolution" value={view.height} onchange={e => change({ height: +e.currentTarget.value })}><option value={0}>Any resolution</option><option value={720}>720p+</option><option value={1080}>1080p+</option><option value={2000}>4K</option></select>
  <button class:on={view.unplayed} aria-pressed={view.unplayed} onclick={() => change({ unplayed: !view.unplayed })}>Unplayed</button>
  <select aria-label="Sort by" value={view.sort} onchange={e => change({ sort: e.currentTarget.value, seed: Math.floor(Math.random() * 1e9) })}>
    {#each Object.entries({ created_at: 'Added', date: 'Date', title: 'Title', rating: 'Rating', duration: 'Length', size: 'File size', play_count: 'Plays', last_played: 'Last played', marker_count: 'Markers', random: 'Random' }) as [k, v]}<option value={k}>{v}</option>{/each}
  </select>
  {#if view.sort === 'random'}<button onclick={() => change({ seed: Math.floor(Math.random() * 1e9) })}>Shuffle</button>
  {:else}<button onclick={() => change({ desc: !view.desc })} aria-label={view.desc ? 'Descending' : 'Ascending'}>{view.desc ? '↓' : '↑'}</button>{/if}
</div>
{#if view.chips.length}
  <div class="chips">{#each view.chips as c (c.kind + c.id)}<span class="chip" class:not={c.not}>
    <button class="plain" title={c.not ? 'Include instead' : 'Exclude instead'} onclick={() => flip(c)}>{c.not ? 'Not ' : ''}{c.name ?? '…'}</button>
    <button class="plain" aria-label="Remove {c.name}" onclick={() => change({ chips: view.chips.filter(x => x !== c) })}>×</button></span>{/each}
    {#if view.chips.length > 1}<button class="plain dim" onclick={() => change({ chips: [] })}>Clear</button>{/if}
  </div>
{/if}

<style>
  .bar { display:flex; gap:8px; flex-wrap:wrap; flex:1 } @media (max-width:600px) { .bar { flex-basis:100% } .bar select { flex:1 1 30% } } .search { position:relative; flex:1 1 280px } .search input { width:100% }
  ul { position:absolute; z-index:5; top:100%; left:0; right:0; min-width:300px; margin:4px 0 0; padding:4px; list-style:none; background:var(--raised); border:1px solid var(--line); border-radius:8px; box-shadow:0 8px 24px #0008; max-height:70vh; overflow:auto }
  li { display:flex; border-radius:6px } li:hover,li.at { background:var(--line) } .hit { flex:1; text-align:left; display:flex; gap:10px; min-width:0 } .k { width:75px } .n { margin-left:auto }
  .chips { display:flex; flex-wrap:wrap; gap:6px; flex-basis:100% } .chip { display:inline-flex; background:var(--raised); border:1px solid var(--accent); border-radius:6px } .chip.not { border-color:var(--bad) } .chip button { min-height:28px; padding:2px 8px }
</style>
