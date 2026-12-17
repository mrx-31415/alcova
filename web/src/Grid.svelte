<script lang="ts">
  import { untrack } from 'svelte'
  import { api, time, type Card, type Page, type Selection } from './api'
  import { plugins } from './plugins.svelte'
  let { query, revision, open, selection, toggle, total = $bindable(0), took = $bindable(0) }: { query: object; revision: number; open: (id: number) => void; selection: Selection; toggle?: (id: number) => void; total?: number; took?: number } = $props()

  const PAGE = 60, GAP = 12, TEXT = 64
  let box: HTMLDivElement
  let width = $state(0), height = $state(0), top = $state(0)
  let pages = $state.raw(new Map<number, Card[]>())
  let error = $state(''), loaded = $state(false)
  let inflight = new Map<number, AbortController>()
  let hover = $state(0), timer = 0

  const cols = $derived(Math.max(1, Math.floor((width + GAP) / (width < 600 ? 170 : 300))))
  const cell = $derived((width - GAP * (cols + 1)) / cols)
  const row = $derived(Math.round(cell * 9 / 16) + TEXT + GAP)
  const first = $derived(Math.max(0, Math.floor(top / row) - 2) * cols)
  const last = $derived(Math.min(total, (Math.ceil((top + height) / row) + 2) * cols))
  const slots = $derived(Array.from({ length: Math.max(0, last - first) }, (_, i) => first + i))

  // A changed query starts over; a changed library reloads what is visible without moving.
  let key = ''
  $effect(() => {
    const k = JSON.stringify(query); revision
    untrack(() => {
      for (const c of inflight.values()) c.abort()
      inflight.clear()
      if (k !== key) { key = k; loaded = false; if (box) box.scrollTop = 0; top = 0; load(0, true) }
      else { const from = Math.floor(first / PAGE), to = Math.floor(Math.max(first, last - 1) / PAGE); for (let p = from; p <= to; p++) load(p, p === from) }
    })
  })
  $effect(() => {
    const from = Math.floor(first / PAGE), to = Math.floor(Math.max(first, last - 1) / PAGE)
    if (!loaded) return
    // Wait a moment so that dragging the scrollbar doesn't fetch everything it passes.
    const t = setTimeout(() => {
      for (const [p, c] of inflight) if (p < from || p > to + 1) { c.abort(); inflight.delete(p) }
      for (let p = from; p <= to + 1; p++) if (p * PAGE < total && !pages.has(p) && !inflight.has(p)) load(p)
    }, 40)
    return () => clearTimeout(t)
  })

  // Badges come on their own, so a slow plugin never holds up the scenes.
  $effect(() => {
    if (!plugins.wanted) return
    const cards: Card[] = []
    for (let i = first; i < last; i++) { const s = pages.get(Math.floor(i / PAGE))?.[i % PAGE]; if (s) cards.push(s) }
    plugins.list
    const t = setTimeout(() => plugins.ask(cards), 80)
    return () => clearTimeout(t)
  })

  async function load(p: number, reset = false) {
    const c = new AbortController()
    inflight.set(p, c)
    try {
      const r = await api<Page>('/scenes/query', { ...query, offset: p * PAGE, limit: PAGE }, c.signal)
      if (c.signal.aborted) return
      const next = reset ? new Map() : new Map(pages)
      next.set(p, r.items)
      if (next.size > 40) next.delete(next.keys().next().value!)
      pages = next; total = r.total; loaded = true; error = ''
      if (!r.cached) took = r.took_ms
    } catch (e) { if (!c.signal.aborted) error = (e as Error).message }
    finally { if (inflight.get(p) === c) inflight.delete(p) }
  }
  function enter(id: number) { if (touch) return clearTimeout(timer); timer = window.setTimeout(() => hover = id, 120) }
  // Touch screens can't hover, so once scrolling stops, the card nearest the middle plays.
  const touch = matchMedia('(hover: none)').matches
  $effect(() => {
    if (!touch) return
    const middle = Math.max(0, Math.min(total - 1, Math.floor((top + height / 2) / row) * cols)), s = pages.get(Math.floor(middle / PAGE))?.[middle % PAGE]
    hover = 0
    const t = setTimeout(() => hover = s?.id ?? 0, 600)
    return () => clearTimeout(t)
  })
  function leave() { if (touch) return clearTimeout(timer); hover = 0 }
</script>

<div class="scroll" bind:this={box} bind:clientWidth={width} bind:clientHeight={height} onscroll={() => top = box.scrollTop}>
  {#if error}<p class="note">Couldn't load scenes: {error}</p>
  {:else if loaded && !total}<p class="note">No scenes match. Remove a filter to see more.</p>{/if}
  <div style:height="{Math.ceil(total / cols) * row + GAP}px" style:position="relative">
    {#each slots as i (i)}
      {@const s = pages.get(Math.floor(i / PAGE))?.[i % PAGE]}
      {@const on = !!toggle && !!s && selection.all !== selection.ids.has(s.id)}
      <div class="slot" style:width="{cell}px" style:height="{row - GAP}px" style:transform="translate({GAP + (i % cols) * (cell + GAP)}px,{GAP + Math.floor(i / cols) * row}px)">
        {#if s}
          <button class="card" class:chosen={on} aria-pressed={toggle ? on : undefined} onclick={() => toggle ? toggle(s.id) : open(s.id)} onmouseenter={() => enter(s.id)} onmouseleave={leave} onfocus={() => enter(s.id)} onblur={leave}>
            <span class="pic" style:height="{row - GAP - TEXT}px">
              {#key s.thumb}<img src={s.thumb} alt="" decoding="async">{/key}
              {#if hover === s.id && s.has_preview}<!-- svelte-ignore a11y_media_has_caption --><video src="/api/v1/scenes/{s.id}/preview" autoplay muted loop playsinline></video>{/if}
              {#if toggle}<span class="check" class:on>{on ? '✓' : ''}</span>{/if}
              {#if plugins.wanted}<span class="badges" class:below={!!toggle}>{#each plugins.of(s.id) as b}<span class="badge {b.tone}">{b.text}</span>{/each}</span>{/if}
              {#if s.missing}<span class="tag left">File missing</span>{/if}
              <span class="tag num">{s.height && s.height >= 2000 ? '4K · ' : ''}{time(s.duration)}</span>
            </span>
            <span class="title">{s.title ?? 'Untitled'}</span>
            <span class="sub dim">{[s.performers.map(p => p.name).join(', '), s.studio?.name].filter(Boolean).join(' · ')}</span>
          </button>
        {:else}<div class="pic" style:height="{row - GAP - TEXT}px"></div>{/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .scroll { height:100%; overflow-y:scroll; overflow-x:hidden } .note { padding:40px; text-align:center }
  .slot { position:absolute; top:0; left:0; contain:strict }
  .card { display:flex; flex-direction:column; align-items:stretch; justify-content:flex-start; width:100%; height:100%; padding:0; border:0; background:none; text-align:left; border-radius:6px } .card:focus-visible { outline-offset:-2px }
  .pic { display:block; position:relative; background:var(--panel); border-radius:6px; overflow:hidden }
  img,video { position:absolute; inset:0; width:100%; height:100%; object-fit:cover }
  .tag { position:absolute; right:6px; bottom:6px; background:#000a; padding:1px 6px; border-radius:4px; font-size:12px } .tag.left { right:auto; left:6px; color:var(--bad) }
  .badges { position:absolute; left:6px; top:6px; right:6px; display:flex; flex-wrap:wrap; gap:4px } .badges.below { left:36px } .badge { background:#000b; padding:1px 6px; border-radius:4px; font-size:12px; line-height:18px; max-width:100%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap } .badge.accent { color:var(--accent) } .badge.good { color:var(--good) } .badge.bad { color:var(--bad) }
  .check { position:absolute; left:6px; top:6px; width:24px; height:24px; display:grid; place-items:center; border-radius:6px; border:2px solid #fffc; background:#0008 } .check.on { background:var(--accent); border-color:var(--accent); color:#14161a; font-weight:700 } .chosen .pic { box-shadow:inset 0 0 0 3px var(--accent) } .chosen img,.chosen video { opacity:.6 }
  .title,.sub { display:block; white-space:nowrap; overflow:hidden; text-overflow:ellipsis } .title { margin-top:7px; font-weight:550 } .sub { font-size:13px }
</style>
