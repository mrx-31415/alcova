<script lang="ts">
  import Empty from './Empty.svelte'
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { chosen, parts, question } from './lib/filter'
  import { num } from './lib/format'
  import { row, type Place } from './lib/places'
  import { between, holds, portions } from './lib/stretch'
  import { trouble, type Trouble } from './lib/trouble'
  import { app } from './lib/state.svelte'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import { close, closed } from './lib/seen'
  import { steady } from './lib/steady'
  import Collect from './Collect.svelte'
  import Did from './Did.svelte'
  import FindMany from './FindMany.svelte'
  import ImproveMany from './ImproveMany.svelte'
  import ScanMany from './ScanMany.svelte'
  import Scanning from './Scanning.svelte'
  import SceneCard from './SceneCard.svelte'
  import JumpStrip from './JumpStrip.svelte'
  let { total = $bindable(), why = $bindable(null) }: { total: number | null; /** Why the last question has no answer */ why?: Trouble | null } = $props()
  const SORTS = [['date', 'Release date'], ['created_at', 'Date added'], ['my.rating', 'My rating'], ['my.last_played', 'Last watched'], ['duration', 'Length'], ['title', 'Title'], ['random', 'Shuffled']]
  let descending = $derived(question(app.scenes).desc)
  let items = $state.raw<Schemas['Card'][]>([]), problem = $state(''), end: HTMLElement
  // What is loaded begins at this number of the list: not always the first, as one can go to its middle.
  let base = $state(0), grid: HTMLElement
  let turn = 0, busy = false, asked = '', shown = 0, tried = 0
  async function more() {
    if (busy || (total != null && base + items.length >= total)) return
    busy = true
    const me = turn
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(asked), offset: base + items.length, limit: 60 })
      if (me !== turn) return
      // One that moved while scrolling would otherwise come twice.
      const have = new Set(items.map(s => s.id))
      items = [...items, ...r.items.filter(s => !have.has(s.id))]; total = r.items.length ? r.total : base + items.length; problem = ''
    } catch (e) { if (me === turn) problem = (e as Error).message }
    finally { if (me === turn) busy = false }
    await tick()
    if (me === turn && !problem) near()
  }
  /** Loads more when the end is near. Hidden behind another page, the list has no place and loads nothing. */
  const near = () => { if (items.length && end.offsetParent && end.getBoundingClientRect().top < innerHeight + 1200) more(); else early() }
  /** What comes before, when the list was entered further down. What is in sight stays where it is. */
  const early = () => { if (base && !busy && grid.offsetParent && grid.getBoundingClientRect().top > -1200) before() }
  const columns = () => getComputedStyle(grid).gridTemplateColumns.split(' ').length
  async function before() {
    busy = true
    const me = turn, start = row(base - 60, columns())
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(asked), offset: start, limit: base - start })
      if (me !== turn) return
      const have = new Set(items.map(s => s.id)), old = grid.querySelector<HTMLElement>('.card[data-id]'), y = old?.getBoundingClientRect().top ?? 0
      // Some browsers make up for it themselves; not all, so none should.
      grid.style.overflowAnchor = 'none'
      items = [...r.items.filter(s => !have.has(s.id)), ...items]; base = start; total = r.total; problem = ''
      await tick()
      if (old?.isConnected) scrollBy({ top: old.getBoundingClientRect().top - y, behavior: 'instant' })
      if (aim != null) aimed = scrollY
      requestAnimationFrame(() => requestAnimationFrame(() => (grid.style.overflowAnchor = '')))
    } catch (e) { if (me === turn) problem = (e as Error).message }
    finally { if (me === turn) busy = false }
    if (me === turn && !problem) near()
  }
  /** To any number of the list, loading only what is there. */
  async function go(i: number) {
    if (i < base || i >= base + items.length) {
      const me = ++turn, q = asked, start = row(i, columns())
      busy = true
      try {
        const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(q), offset: start, limit: 60 })
        if (me !== turn) return
        items = r.items; base = start; total = r.total; problem = ''
      } catch (e) { if (me === turn) problem = (e as Error).message; return }
      finally { if (me === turn) busy = false }
      await tick()
    }
    const c = grid.querySelectorAll<HTMLElement>('.card[data-id]')[i - base]
    if (i === 0) scrollTo({ top: 0, behavior: 'instant' }); else if (c) scrollBy({ top: c.getBoundingClientRect().top - TOP, behavior: 'instant' })
    aim = i; aimed = scrollY; look(); near()
  }
  // Where one is, and where each year or letter begins. That is only asked for once someone goes down the list.
  const TOP = 96
  // The one gone to counts until someone scrolls: it can be anywhere in its row, or too near the end to be at the top.
  let aim: number | null = null, aimed = 0
  let at = $state(0), places = $state.raw<Place[]>([]), placed = ''
  function look() {
    if (!grid.offsetParent) return
    if (aim != null && Math.abs(scrollY - aimed) < 4) { at = aim; return }
    aim = null
    const l = grid.querySelectorAll<HTMLElement>('.card[data-id]'); let a = 0, b = l.length
    while (a < b) { const m = (a + b) >> 1; if (l[m].getBoundingClientRect().bottom > TOP + 20) b = m; else a = m + 1 }
    at = scrollY < 10 && !base ? 0 : Math.min(base + a, Math.max(0, (total ?? 1) - 1))
  }
  $effect(() => { let f = 0; const s = () => { cancelAnimationFrame(f); f = requestAnimationFrame(look) }; addEventListener('scroll', s, { passive: true }); return () => { cancelAnimationFrame(f); removeEventListener('scroll', s) } })
  function wanted() {
    const q = asked, key = q + shown
    if (!q || placed === key) return
    placed = key
    api.post<Schemas['Places']>('/scenes/places', JSON.parse(q)).then(r => { if (q === asked) places = r.places }, () => { if (placed === key) placed = '' })
  }
  async function first(q: string) {
    const me = ++turn
    busy = true; asked = q
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(q), limit: 60 })
      // The old ones stay until the new ones are here, so nothing blinks while typing.
      if (me === turn) { if (base) { base = 0; scrollTo({ top: 0, behavior: 'instant' }) } items = r.items; total = r.total; shown = r.revision; places = []; placed = ''; at = 0; aim = null; problem = ''; why = null }
    } catch (e) { if (me === turn) { problem = (e as Error).message; why = trouble(e); items = []; total = null } }
    finally { if (me === turn) busy = false }
    again()
  }
  $effect(() => { const q = JSON.stringify(question(app.scenes)); untrack(() => { if (q !== asked) first(q) }) })
  // New files show up by themselves, but never push away what someone is looking at: further down it waits until they are back at the top.
  async function again() {
    const now = app.revision
    if (app.page !== 'scenes' || !now || now === shown || now === tried || scrollY > 300 || base || busy || !asked || document.hidden) return
    const me = turn
    tried = now
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(asked), limit: Math.min(Math.max(items.length, 60), 500) })
      if (me === turn && !busy) { shown = r.revision; items = r.items; total = r.total; problem = '' }
    } catch { tried = 0 }
  }
  $effect(() => { void app.revision; void app.page; untrack(again) })
  $effect(() => { addEventListener('scroll', again, { passive: true }); return () => removeEventListener('scroll', again) })
  const empty = $derived(total === 0 && !problem && !app.scenes.q && !chosen(app.scenes).length)
  // An observer alone isn't enough: with fast scrolling the end can leave and come back between two looks, and it then says nothing.
  $effect(() => { const w = new IntersectionObserver(near, { rootMargin: '1200px' }); w.observe(end); addEventListener('scroll', near, { passive: true }); return () => { w.disconnect(); removeEventListener('scroll', near) } })
  // What was watched or rated on a scene's own page shows when coming back.
  let was = ''
  $effect(() => { const p = app.page, id = app.path[1]; untrack(() => { if (p === 'scene') was = id; else if (was) { const i = was; was = ''; api.get<Schemas['Scene']>('/scenes/' + i).then(s => { items = items.map(x => (x.id === s.id ? { ...x, my: s.my } : x)) }).catch(() => {}) } }) })
  // Choosing several, and finding their details together.
  let choosing = $state(false), picked = $state<number[]>([]), whole = $state(false), finding = $state(false), collecting = $state(false), scanning = $state(false), scans = $state(0)
  const scanner = $derived(app.me?.made_by.find(m => m.kind === 'moments')?.name)
  const improver = $derived(app.me?.made_by.some(m => m.kind === 'better-picture'))
  let improving = $state(false), improved = $state(0)
  let shut = $state(false), run = $state<Schemas['FindState'] | null>(null), said = $state('')
  $effect(() => { document.documentElement.toggleAttribute('data-choosing', choosing); return () => document.documentElement.removeAttribute('data-choosing') })
  $effect(() => { if (app.page !== 'scenes') untrack(stop) })
  function stop() { choosing = false; picked = []; whole = false; last = null; some = false; none = '' }
  // The one tapped last, from which holding another, or Shift, takes all between.
  let last: number | null = null
  const finger = !matchMedia('(hover:hover)').matches
  function reach(id: number) {
    if (whole) { whole = false; picked = [] }
    picked = [...new Set([...picked, ...between(items.map(s => s.id), last, id)])]; last = id
  }
  const held = holds(() => choosing, c => { navigator.vibrate?.(10); reach(+c.dataset.id!) })
  // So many of the list from any number on. The next time it goes on after them, as long as the list asks the same.
  let some = $state(false), count = $state<number | null>(40), from = $state<number | null>(1), taking = $state(false), none = $state(''), of = ''
  function askSome() { if (of !== asked) { of = asked; from = 1 } some = true; none = '' }
  async function take(e: SubmitEvent) {
    e.preventDefault()
    if (taking || !count || !from) return
    const n = count, start = from, q = asked, me = turn, ids: number[] = []
    if (start > (total ?? 0)) { none = `There are only ${num(total ?? 0)}`; return }
    taking = true; none = ''
    try {
      for (const p of portions(start, n, total ?? 0)) ids.push(...(await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(q), ...p })).items.map(s => s.id))
      if (me !== turn || !choosing) return
      picked = [...new Set([...(whole ? [] : picked), ...ids])]; whole = false; last = ids.at(-1) ?? null; from = start + ids.length; some = false
    } catch (x) { none = (x as Error).message } finally { taking = false }
  }
  function pick(e: MouseEvent) {
    if (!choosing) return
    const c = (e.target as HTMLElement).closest<HTMLElement>('.card[data-id]')
    if (!c) return
    e.preventDefault(); e.stopPropagation()
    const id = +c.dataset.id!
    if (e.shiftKey) return reach(id)
    last = id
    if (whole) { whole = false; picked = [] }
    picked = picked.includes(id) ? picked.filter(i => i !== id) : [...picked, id]
  }
  $effect(() => { for (const c of document.querySelectorAll<HTMLElement>('main .card[data-id]')) c.classList.toggle('picked1', choosing && (whole || picked.includes(+c.dataset.id!))) ; void items })
  const many = $derived(whole ? (total ?? 0) : picked.length)
  const ask = $derived(whole ? (() => { const q = JSON.parse(asked || '{}'); return { filter: q.filter, q: q.q ?? '' } })() : { scenes: picked })
  // Added as a list shows them: in its order, else in the order they were tapped.
  const covers = $derived(whole ? { scenes: JSON.parse(asked || '{}') } : { ids: picked })
  const collect = $derived(whole ? { query: JSON.parse(asked || '{}') } : { scenes: picked })
  async function refresh() { if (!app.me?.can_edit) return; try { const was = run?.last?.run; run = await api.get<Schemas['FindState']>('/scenes/find-details'); if (run?.last?.run !== was) shut = false } catch { /* shown again with the next change */ } }
  $effect(() => { void app.work; untrack(refresh) })
  $effect(() => { if (!run?.now) return; const t = setInterval(refresh, 1500); return () => clearInterval(t) })
  async function undoFind(id: number) { await api.post(`/runs/${id}/undo`, {}); said = ''; await refresh(); first(asked) }
  async function stopFind() { await api.delete('/scenes/find-details'); await refresh() }
</script>
<div class="head">
  <h1>Scenes <span class="n">{total == null ? '' : num(total)}</span></h1>
  <div class="chips">{#each chosen(app.scenes) as s, i (s)}{#if i}<span class="or">or</span>{/if}<Chips parts={parts(s)} />{/each}</div>
  {#if app.me?.can_edit}<button class="headb" class:on={choosing} title="Select several" aria-label="Select several" aria-pressed={choosing} onclick={() => (choosing ? stop() : (choosing = true))}><Icon name="check" /><span>Select</span></button>{/if}
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" value={app.scenes.sort} onchange={e => { app.scenes.desc = undefined; app.scenes.sort = e.currentTarget.value; if (app.scenes.sort === 'random') app.scenes.seed = Math.floor(Math.random() * 1e9); app.changed() }}>{#each SORTS as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
  {#if app.scenes.sort !== 'random'}
    <button class="headb" aria-label={descending ? 'Sort direction: descending' : 'Sort direction: ascending'} title="Reverse sort direction" onclick={() => { app.scenes.desc = !descending; app.changed() }}><Icon name={descending ? 'down' : 'up'} /></button>
  {/if}
</div>
{#if app.page === 'scenes'}<Did /><Scanning turn={scans} />{/if}
{#if improved}<div class="strip" role="status"><span>{num(improved)} {improved === 1 ? 'cover is' : 'covers are'} being made sharper</span><a class="do" href="#/results/sharper">Look through</a><button class="ex" aria-label="Close" onclick={() => (improved = 0)}><Icon name="close" /></button></div>{/if}
{#if run?.now}<div class="strip" role="status"><span>Finding details · {num(run.now.done)} of {num(run.now.of)}{run.now.filled ? ` · ${num(run.now.filled)} filled in` : ''}</span><button class="do" onclick={stopFind}>Stop</button></div>
{:else if run?.last && !closed(run.last.run) && !shut}<div class="strip" role="status"><span>{said || `Details found for ${num(run.last.filled)} of ${num(run.last.scenes)} ${run.last.scenes === 1 ? 'scene' : 'scenes'}`}</span><a class="do" href="#/changes/{run.last.run}">See what changed</a>{#if run.last.filled}<button class="do" onclick={() => undoFind(run!.last!.run)}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => { close(run!.last!.run); shut = true }}><Icon name="close" /></button></div>{/if}
<div class="box">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="grid" bind:this={grid} {@attach steady} {@attach held} onclickcapture={pick}>{#each items as s (s.id)}<SceneCard scene={s} />{/each}{#if !items.length && total == null && !problem}{#each { length: 8 } as _, i (i)}<div class="ghost" aria-hidden="true"><span class="pic"></span><i></i><i></i></div>{/each}{/if}</div>
  <div class="end" bind:this={end}>{#if problem}Couldn't load this: {problem}{:else if empty}<Empty text="There are no videos here yet.">{#if app.me?.administrator}<a class="do main start" href="#/settings/libraries">Choose a folder</a>{/if}</Empty>{:else if total === 0}<Empty text="Nothing matches. Remove a filter to see more.">{#if chosen(app.scenes).length}<button class="do" onclick={() => app.explain(true)}>See why</button>{/if}</Empty>{/if}</div>
</div>
{#if (total ?? 0) > 60}<JumpStrip total={total!} {at} {places} sort={app.scenes.sort} {wanted} {go} />{/if}
{#if choosing}<div id="bulk" role="region" aria-label="Selected"><b>{many ? `${num(many)} selected` : some ? `Some of ${num(total ?? 0)}` : 'Tap the scenes you want'}{#if none}<small class="wrong" role="alert">{none}</small>{:else if picked.length === 1 && !some}<small>{finger ? 'Hold' : 'Shift-click'} another for all between</small>{/if}</b>
  {#if some}<form onsubmit={take}><input type="number" inputmode="numeric" min="1" required aria-label="How many" bind:value={count} /><span>from number</span><input type="number" inputmode="numeric" min="1" required aria-label="From number" bind:value={from} /><button class="do main" disabled={taking}>Select</button></form>
  {:else}<div>{#if !whole && (total ?? 0) > picked.length}<button class="do" onclick={() => (whole = true)}>All {num(total ?? 0)}</button><button class="do" onclick={askSome}>Some…</button>{/if}{#if many}<button class="do" onclick={() => (collecting = true)}><Icon name="collection" />Collect</button>{#if scanner}<button class="do" aria-label="Run {scanner}" onclick={() => (scanning = true)}><Icon name="marker" />Run {scanner}</button>{/if}{#if improver}<button class="do" onclick={() => (improving = true)}>Improve covers</button>{/if}<button class="do main" onclick={() => (finding = true)}><Icon name="search" />Find details</button>{/if}</div>{/if}
  <button class="ex" aria-label={some ? 'Back' : 'Stop selecting'} onclick={() => { if (some) { some = false; none = '' } else stop() }}><Icon name="close" /></button></div>{/if}
{#if collecting}<Collect n={many} what={collect} close={() => (collecting = false)} done={() => { collecting = false; stop() }} />{/if}
{#if scanning}<ScanMany n={many} what={collect} close={() => (scanning = false)} started={() => { scanning = false; scans++; stop(); scrollTo({ top: 0 }) }} />{/if}
{#if improving}<ImproveMany n={many} of="scene" what={covers} close={() => (improving = false)} started={n => { improving = false; improved = n; stop(); scrollTo({ top: 0 }) }} />{/if}
{#if finding}<FindMany n={many} {ask} close={() => (finding = false)} started={n => { finding = false; stop(); said = ''; if (!n) said = 'None of these can be looked up'; refresh() }} />{/if}
