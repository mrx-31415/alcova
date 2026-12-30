<script lang="ts">
  import Empty from './Empty.svelte'
  import { since, saved } from './lib/pages'
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { chosen, parts, question } from './lib/filter'
  import { num } from './lib/format'
  import { trouble, type Trouble } from './lib/trouble'
  import { app, device } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import Chips from './Chips.svelte'
  import Icon from './Icon.svelte'
  import MomentCard from './MomentCard.svelte'
  import MomentEditor from './MomentEditor.svelte'
  import Waiting from './Waiting.svelte'
  /** Every moment, filtered like the scenes: tags are the moments' own. */
  let { total = $bindable(), why = $bindable(null), visible = true }: { total: number | null; /** Why the last question has no answer */ why?: Trouble | null; visible?: boolean } = $props()
  const SORTS = [['created_at', 'Date added'], ['date', 'Release date'], ['title', 'Scene title'], ['cover_size', 'Cover size'], ['name', 'Name'], ['seconds', 'Start time'], ['random', 'Shuffled']]
  let descending = $derived(question(app.moments).desc)
  let items = $state.raw<Schemas['MomentCard'][]>([]), problem = $state(''), end: HTMLElement
  let turn = 0, busy = false, asked = ''
  async function more() {
    if (busy || (total != null && items.length >= total)) return
    busy = true
    const me = turn
    try {
      const r = await api.post<Schemas['MomentPage']>('/moments/query', { ...JSON.parse(asked), offset: items.length, limit: 60 })
      if (me !== turn) return
      const have = new Set(items.map(s => s.id))
      items = [...items, ...r.items.filter(s => !have.has(s.id))]; total = r.items.length ? r.total : items.length; problem = ''
    } catch (e) { if (me === turn) problem = (e as Error).message }
    finally { if (me === turn) busy = false }
    await tick()
    if (me === turn && !problem) near()
  }
  const near = () => { if (items.length && end.offsetParent && end.getBoundingClientRect().top < innerHeight + 1200) more() }
  async function first(q: string) {
    const me = ++turn
    busy = true; asked = q
    try {
      const r = await api.post<Schemas['MomentPage']>('/moments/query', { ...JSON.parse(q), limit: 60 })
      // The old ones stay until the new ones are here, so nothing blinks while typing.
      if (me === turn) { items = r.items; total = r.total; problem = ''; why = null }
    } catch (e) { if (me === turn) { problem = (e as Error).message; why = trouble(e); items = []; total = null } }
    finally { if (me === turn) busy = false }
  }
  $effect(() => { const q = JSON.stringify(question(app.moments)); void app.revision; untrack(() => { if (q !== asked) first(q) }) })
  // Kept behind the other pages: back in view, it is asked again only if something changed meanwhile.
  const changed = since(() => app.revision)
  $effect(() => { if (!visible) return; untrack(() => { if (changed()) saved().then(() => { if (asked) first(asked) }) }) })
  $effect(() => { const w = new IntersectionObserver(near, { rootMargin: '1200px' }); w.observe(end); addEventListener('scroll', near, { passive: true }); return () => { w.disconnect(); removeEventListener('scroll', near) } })
  // Changed in place; one removed leaves until Undo puts it back where it was.
  let editing = $state<Schemas['MomentCard'] | null>(null), gone = $state<{ was: Schemas['MomentEdit']; at: number } | null>(null)
  function done(saved: Schemas['MomentSaved'] | null, removed?: Schemas['MomentEdit']) {
    const id = editing?.id
    editing = null
    if (saved) items = items.map(x => (x.id === id ? saved.moment : x))
    else if (removed) { gone = { was: removed, at: items.findIndex(x => x.id === id) }; items = items.filter(x => x.id !== id); if (total) total-- }
  }
  async function putBack() {
    if (!gone) return
    const g = gone; gone = null
    try { const r = await api.post<Schemas['MomentSaved']>('/moments', g.was); items = [...items.slice(0, Math.max(0, g.at)), r.moment, ...items.slice(Math.max(0, g.at))]; if (total != null) total++ } catch (e) { problem = (e as Error).message }
  }
  const sort = (v: string) => { app.moments.desc = undefined; app.moments.sort = v; if (v === 'random') app.moments.seed = Math.floor(Math.random() * 1e9); app.changed() }
</script>
<div class="head">
  <h1>Moments <span class="n">{total == null ? '' : num(total)}</span></h1>
  <div class="chips">{#each chosen(app.moments) as s, i (s)}{#if i}<span class="or">or</span>{/if}<Chips parts={parts(s)} />{/each}</div>
  <button class="plays" aria-label="Play previews" title={device.clips ? 'Show pictures only' : 'Play the moments in view'} aria-pressed={device.clips} disabled={device.sfw} onclick={() => device.set('clips', !device.clips)}><Icon name={device.clips ? 'pause' : 'play'} /><span>Previews</span></button>
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" value={app.moments.sort || 'created_at'} onchange={e => sort(e.currentTarget.value)}>{#each SORTS as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
  {#if app.moments.sort !== 'random'}
    <button class="headb" aria-label={descending ? 'Sort direction: descending' : 'Sort direction: ascending'} title="Reverse sort direction" onclick={() => { app.moments.desc = !descending; app.changed() }}><Icon name={descending ? 'down' : 'up'} /></button>
  {/if}
</div>
{#if app.me?.can_edit && app.me.made_by.some(m => m.kind === 'moments')}<Waiting {visible} />{/if}
{#if gone}<div class="strip" role="status"><span>Moment removed</span><button class="do" onclick={putBack}>Undo</button><button class="ex" aria-label="Close" onclick={() => (gone = null)}><Icon name="close" /></button></div>{/if}
<div class="box">
  <div class="grid mgrid" {@attach steady}>{#each items as m (`${m.id}:${m.seconds}`)}<MomentCard {m} edit={app.me?.can_edit ? id => (editing = items.find(x => x.id === id) ?? null) : undefined} />{/each}</div>
  <div class="end" bind:this={end}>{#if problem}Couldn't load this: {problem}{:else if total === 0}<Empty text={chosen(app.moments).length || app.moments.q ? 'Nothing matches. Remove a filter to see more.' : 'No scene has moments yet.'}>{#if chosen(app.moments).length}<button class="do" onclick={() => app.explain(true)}>See why</button>{/if}</Empty>{/if}</div>
</div>
{#if editing}<MomentEditor scene={editing.scene.id} id={editing.id} length={editing.scene.duration ?? null} close={() => (editing = null)} {done} />{/if}
