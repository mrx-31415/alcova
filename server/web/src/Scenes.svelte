<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { chosen, question } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import SceneCard from './SceneCard.svelte'
  let { total = $bindable() }: { total: number | null } = $props()
  const SORTS = [['date', 'Release date'], ['created_at', 'Newest added'], ['my.rating', 'My rating'], ['my.last_played', 'Last watched'], ['duration', 'Length'], ['title', 'Title'], ['random', 'Shuffled']]
  let items = $state.raw<Schemas['Card'][]>([]), problem = $state(''), end: HTMLElement
  let turn = 0, busy = false, asked = '', shown = 0, tried = 0
  async function more() {
    if (busy || (total != null && items.length >= total)) return
    busy = true
    const me = turn
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(asked), offset: items.length, limit: 60 })
      if (me !== turn) return
      // One that moved while scrolling would otherwise come twice.
      const have = new Set(items.map(s => s.id))
      items = [...items, ...r.items.filter(s => !have.has(s.id))]; total = r.items.length ? r.total : items.length; problem = ''
    } catch (e) { if (me === turn) problem = (e as Error).message }
    finally { if (me === turn) busy = false }
    await tick()
    if (me === turn && !problem) near()
  }
  /** Loads more when the end is near. Hidden behind another page, the list has no place and loads nothing. */
  const near = () => { if (items.length && end.offsetParent && end.getBoundingClientRect().top < innerHeight + 1200) more() }
  async function first(q: string) {
    const me = ++turn
    busy = true; asked = q
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(q), limit: 60 })
      // The old ones stay until the new ones are here, so nothing blinks while typing.
      if (me === turn) { items = r.items; total = r.total; shown = r.revision; problem = '' }
    } catch (e) { if (me === turn) { problem = (e as Error).message; items = []; total = 0 } }
    finally { if (me === turn) busy = false }
    again()
  }
  $effect(() => { const q = JSON.stringify(question(app.view)); untrack(() => { if (q !== asked) first(q) }) })
  // New files show up by themselves, but never push away what someone is looking at: further down it waits until they are back at the top.
  async function again() {
    const now = app.revision
    if (app.page !== 'scenes' || !now || now === shown || now === tried || scrollY > 300 || busy || !asked || document.hidden) return
    const me = turn
    tried = now
    try {
      const r = await api.post<Schemas['Page']>('/scenes/query', { ...JSON.parse(asked), limit: Math.min(Math.max(items.length, 60), 500) })
      if (me === turn && !busy) { shown = r.revision; items = r.items; total = r.total; problem = '' }
    } catch { tried = 0 }
  }
  $effect(() => { void app.revision; void app.page; untrack(again) })
  $effect(() => { addEventListener('scroll', again, { passive: true }); return () => removeEventListener('scroll', again) })
  const empty = $derived(total === 0 && !problem && !app.view.q && !chosen(app.view).length)
  // An observer alone isn't enough: with fast scrolling the end can leave and come back between two looks, and it then says nothing.
  $effect(() => { const w = new IntersectionObserver(near, { rootMargin: '1200px' }); w.observe(end); addEventListener('scroll', near, { passive: true }); return () => { w.disconnect(); removeEventListener('scroll', near) } })
  // What was watched or rated on a scene's own page shows when coming back.
  let was = ''
  $effect(() => { const p = app.page, id = app.path[1]; untrack(() => { if (p === 'scene') was = id; else if (was) { const i = was; was = ''; api.get<Schemas['Scene']>('/scenes/' + i).then(s => { items = items.map(x => (x.id === s.id ? { ...x, my: s.my } : x)) }).catch(() => {}) } }) })
</script>
<div class="head">
  <h1>Scenes <span class="n">{total == null ? '' : num(total)}</span></h1>
  <div class="chips">{#each chosen(app.view) as s, i (s)}{#if i}<span class="or">or</span>{/if}<Chips set={s} />{/each}</div>
  <label class="sel"><span>Sort</span><Icon name="sort" /><select value={app.view.sort} onchange={e => { app.view.sort = e.currentTarget.value; if (app.view.sort === 'random') app.view.seed = Math.floor(Math.random() * 1e9); app.changed() }}>{#each SORTS as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
</div>
<div class="box">
  <div class="grid">{#each items as s (s.id)}<SceneCard scene={s} />{/each}</div>
  <div class="end" bind:this={end}>{#if problem}Couldn't load this: {problem}{:else if empty}{#if app.me?.administrator}<p>There are no videos here yet.</p><a class="do main start" href="#/settings/libraries">Choose a folder</a>{:else}There are no videos here yet.{/if}{:else if total === 0}Nothing matches. Remove a filter to see more.{/if}</div>
</div>
