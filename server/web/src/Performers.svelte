<script lang="ts">
  import Empty from './Empty.svelte'
  import { since, saved } from './lib/pages'
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { body, keep, people, SORTS } from './lib/people.svelte'
  import { peopleParts } from './lib/picked.svelte'
  import Chips from './Chips.svelte'
  import { device, app } from './lib/state.svelte'
  import FindPeople from './FindPeople.svelte'
  import ImproveMany from './ImproveMany.svelte'
  import Icon from './Icon.svelte'
  import { close, closed } from './lib/seen'
  import { steady } from './lib/steady'
  import Photo from './Photo.svelte'
  import { selection } from './lib/selection.svelte'
  import SelectionBar from './SelectionBar.svelte'
  /** Everyone in the library, as cards with their photo. The choices are in the filter panel beside it. */
  let { total = $bindable(null), visible = true }: { total?: number | null; visible?: boolean } = $props()
  let items = $state<Schemas['PersonCard'][] | null>(null), wrong = $state(''), end = $state<HTMLElement>()
  let descending = $derived(people.desc ?? !['name', 'age'].includes(people.sort))
  let words = people.q, turn = 0, loadingTurn = 0, shownQuery = '', shownTurn = $state(0)
  async function read() {
    const me = ++turn
    words = people.q
    keep()
    const query = JSON.stringify(body())
    try { const r = await api.post<Schemas['People']>('/performers/query', { ...JSON.parse(query), limit: 60 }); if (me === turn) { items = r.items; total = r.total; shownQuery = query; shownTurn = me; wrong = '' } } catch (e) { wrong = (e as Error).message }
  }
  let wait: ReturnType<typeof setTimeout>
  $effect(() => { void people.sort; void people.desc; void people.loved; void people.who; void people.f; void JSON.stringify(people.scene); untrack(read) })
  // Typing, in the bar, is asked once it pauses.
  $effect(() => { if (people.q === words) return; wait = setTimeout(read, 200); return () => clearTimeout(wait) })
  async function more() {
    if (loadingTurn === turn || shownTurn !== turn || !items || items.length >= (total ?? 0)) return
    const me = loadingTurn = turn
    try { const r = await api.post<Schemas['People']>('/performers/query', { ...JSON.parse(shownQuery), offset: items.length, limit: 60 }); if (me === turn) items = [...items, ...r.items] } finally { if (loadingTurn === me) loadingTurn = 0 }
  }
  $effect(() => {
    if (!end || !shownTurn) return
    const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' })
    o.observe(end); return () => o.disconnect()
  })
  // Choosing several, and finding their details together, as for scenes.
  const picks = selection('performers', () => items ?? [], () => total, () => shownTurn && shownTurn === turn ? { query: shownQuery, turn } : null)
  const { state: selected, held, pick, stop } = picks
  let finding = $state(false)
  let shut = $state(false), run = $state<Schemas['PeopleFindState'] | null>(null), said = $state('')
  $effect(() => { if (!visible) untrack(stop) })
  // Kept behind the other pages: back in view, it is asked again only if something changed meanwhile.
  const changed = since(() => app.revision)
  $effect(() => { if (!visible) return; untrack(() => { if (changed()) saved().then(() => { read() }) }) })

  const many = $derived(picks.many)
  // As wide as a card is at each size, so the picture it loads is sharp on a dense screen too, and no larger than it has to be.
  const wide = $derived({ small: '(max-width:760px) 30vw, 150px', medium: '(max-width:760px) 46vw, 220px', large: '(max-width:760px) 80vw, 300px' }[device.size])
  const improver = $derived(app.me?.made_by.some(m => m.kind === 'better-picture'))
  let improving = $state(false), improved = $state(0)
  const ask = $derived(selected.whole ? { query: body() } : { performers: selected.picked })
  async function refresh() { if (!app.me?.can_edit) return; try { const was = run?.last?.run; run = await api.get<Schemas['PeopleFindState']>('/performers/find-details'); if (run?.last?.run !== was) shut = false } catch { /* shown again with the next change */ } }
  $effect(() => { void app.work; untrack(refresh) })
  $effect(() => { if (!run?.now) return; const t = setInterval(refresh, 1500); return () => clearInterval(t) })
  // What it filled in shows as it comes.
  let shown: string | null = null
  $effect(() => { const k = `${run?.now?.filled}/${run?.last?.run}/${run?.last?.filled}`; if (shown !== null && k !== shown) untrack(read); shown = k })
  async function undoFind(id: number) { await api.post(`/runs/${id}/undo`, {}); said = ''; await refresh(); read() }
  async function stopFind() { await api.delete('/performers/find-details'); await refresh() }
  const sub = (p: Schemas['PersonCard']) => [p.age != null && (p.died ? `died at ${p.age}` : String(p.age)), `${num(p.scenes)} ${p.scenes === 1 ? 'scene' : 'scenes'}`].filter(Boolean).join(' · ')
</script>
<div class="head"><h1>Performers {#if items}<span class="n">{num(total ?? 0)}</span>{/if}</h1>
  <div class="chips"><Chips parts={peopleParts()} /></div>
  {#if app.me?.can_edit}<button class="headb" class:on={selected.choosing} title="Select several" aria-label="Select several" aria-pressed={selected.choosing} onclick={() => (selected.choosing ? stop() : (selected.choosing = true))}><Icon name="check" /><span>Select</span></button>{/if}
  <label class="sel"><span>Sort</span><Icon name="sort" /><select aria-label="Sort" value={people.sort} onchange={e => { people.desc = undefined; people.sort = e.currentTarget.value; keep() }}>{#each SORTS as [v, t] (v)}<option value={v}>{t}</option>{/each}</select></label>
  <button class="headb" aria-label={descending ? 'Sort direction: descending' : 'Sort direction: ascending'} title="Reverse sort direction" onclick={() => { people.desc = !descending }}><Icon name={descending ? 'down' : 'up'} /></button>
</div>
{#if improved}<div class="strip" role="status"><span>{num(improved)} {improved === 1 ? 'photo is' : 'photos are'} being made sharper</span><a class="do" href="#/results/sharper">Look through</a><button class="ex" aria-label="Close" onclick={() => (improved = 0)}><Icon name="close" /></button></div>{/if}
{#if run?.now}<div class="strip" role="status"><span>Finding details · {num(run.now.done)} of {num(run.now.of)}{run.now.filled ? ` · ${num(run.now.filled)} filled in` : ''}</span><button class="do" onclick={stopFind}>Stop</button></div>
{:else if run?.last && !closed(run.last.run) && !shut}<div class="strip" role="status"><span>{said || `Details found for ${num(run.last.filled)} of ${num(run.last.performers)} ${run.last.performers === 1 ? 'performer' : 'performers'}`}</span><a class="do" href="#/changes/{run.last.run}">See what changed</a>{#if run.last.filled}<button class="do" onclick={() => undoFind(run!.last!.run)}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => { close(run!.last!.run); shut = true }}><Icon name="close" /></button></div>{:else if said}<div class="strip" role="status"><span>{said}</span></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if items}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="people" {@attach steady} {@attach held} onclickcapture={pick}>{#each items as p (p.id)}<a class="person" class:picked1={selected.choosing && (selected.whole || selected.picked.includes(p.id))} data-id={p.id} href="#/performer/{p.id}"><Photo name={p.name} hash={p.picture} clip={p.clip} sizes={wide} /><span class="name">{p.name}</span><span class="sub">{p.also ? `also ${p.also}` : sub(p)}</span>{#if p.my.rating}<span class="stars">★ {(p.my.rating / 10).toFixed(1).replace(/\.0$/, '')}</span>{/if}</a>{:else}{#if items}<Empty text={people.q || peopleParts().length ? 'Nobody fits.' : 'No performers yet.'} />{/if}{/each}</div>
  <div class="end" bind:this={end}></div>
{/if}
<SelectionBar {picks} {total} kind="performers">
  {#snippet actions()}{#if many}{#if improver}<button class="do" onclick={() => (improving = true)}>Improve photos</button>{/if}<button class="do main" onclick={() => (finding = true)}><Icon name="search" />Find details</button>{/if}{/snippet}
</SelectionBar>
{#if improving}<ImproveMany n={many} of="performer" what={selected.whole ? { performers: body() } : { ids: selected.picked }} close={() => (improving = false)} started={n => { improving = false; improved = n; stop(); scrollTo({ top: 0 }) }} />{/if}
{#if finding}<FindPeople n={many} {ask} close={() => (finding = false)} started={n => { finding = false; stop(); said = n ? '' : 'None of these can be looked up'; refresh() }} />{/if}
