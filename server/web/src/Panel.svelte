<script lang="ts">
  import { tick } from 'svelte'
  import { edits } from './lib/pages'
  import SavedFilters from './SavedFilters.svelte'
  import { api, type Schemas } from './lib/api'
  import { around, cleared, isAny, LACKS, MOMENT_HAS, none, parts, question, RANGES, say, type RangeKey } from './lib/filter'
  import { ADDED, called, inPart, lost, partOf, search, taken, type Field } from './lib/conditions'
  import { fold } from './lib/folds.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Chooser from './Chooser.svelte'
  import Collect from './Collect.svelte'
  import Condition, { load, owned } from './Condition.svelte'
  import Fold from './Fold.svelte'
  import Group from './Group.svelte'
  import Icon from './Icon.svelte'
  import type { Trouble } from './lib/trouble'
  import { named, type Folder } from './lib/folders'
  import Why from './Why.svelte'
  import WithPerformer from './WithPerformer.svelte'
  let { total, trouble }: { total: number | null; trouble: Trouble | null } = $props()
  type Counts = Schemas['Facets']
  type Got = [Counts['tags'], Counts['performers'], Counts['studios'], ReturnType<typeof named>, Counts['collections'], Counts['tags'], Counts['tags']]
  let tags = $state<Counts['tags']>([]), inScene = $state<Counts['tags']>([]), performers = $state<Counts['performers']>([]), studios = $state<Counts['studios']>([]), folders = $state<ReturnType<typeof named>>([]), theirs = $state<Counts['tags']>([]), collections = $state<Counts['collections']>([]), collecting = $state(false)
  const view = $derived(app.view), set = $derived(app.set), some = $derived(view.sets.some(s => parts(s).length || s.groups?.length)), many = $derived(view.sets.length > 1)
  // The last counts of each page, so coming back to it shows them at once.
  // Folders stay in the panel when what is chosen leaves one or none, and an empty list says why once the counts are here.
  let several = $state(false), here = $state(false)
  $effect(() => { if (folders.length > 1) several = true })
  const empty = $derived(here && some)
  let turn = 0
  const counted = new Map<string, { key: string; got?: Got }>()
  // Counts follow what is chosen. In a list where any one is enough, the others are counted as if nothing in it was chosen.
  $effect(() => {
    const page = app.page, revision = app.revision
    const ask = (skip?: 'tags' | 'scene.tags' | 'performers' | 'performers.tags' | 'studio' | 'folder' | 'collections') => JSON.stringify({ filter: around(view, skip), q: view.q, limit: 5000 })
    const want = { tags: ask(isAny(set, 'tags') ? 'tags' : undefined), performers: ask(isAny(set, 'performers') ? 'performers' : undefined), theirs: ask(isAny(set, 'performers.tags') ? 'performers.tags' : undefined), studio: ask('studio'), collections: ask(isAny(set, 'collections') ? 'collections' : undefined), scene: page === 'moments' ? ask(isAny(set, 'scene.tags') ? 'scene.tags' : undefined) : ask(isAny(set, 'tags') ? 'tags' : undefined), folder: ask('folder').replace(/5000}$/, '10000}') }
    // Counting is the heaviest question: only while the counts can be seen, and only again when something changed.
    if (page !== 'scenes' && page !== 'moments') return
    const key = JSON.stringify([revision, edits(), want]), was = counted.get(page)
    if (was?.key === key) { if (was.got) here = true, [tags, performers, studios, folders, collections, inScene, theirs] = was.got; return }
    const it: { key: string; got?: Got } = { key }
    counted.set(page, it)
    const me = ++turn
    const made = new Map<string, Promise<Counts>>()
    const get = (q: string) => made.get(q) ?? made.set(q, api.post<Counts>(app.page === 'moments' ? '/moments/facets' : '/scenes/facets', JSON.parse(q))).get(q)!
    Promise.all([get(want.tags), get(want.performers), get(want.studio), api.post<Folder[]>(page === 'moments' ? '/moments/folders' : '/scenes/folders', JSON.parse(want.folder)), get(want.collections), get(want.scene), get(want.theirs)]).then(([t, p, s, f, k, x, o]) => { it.got = [t.tags, p.performers, s.studios, named(f), k.collections, x.scene_tags ?? [], o.performer_tags]; if (me === turn) here = true, [tags, performers, studios, folders, collections, inScene, theirs] = it.got }).catch(() => { if (counted.get(page) === it) counted.delete(page) })
  })
  const put = (k: RangeKey, i: 0 | 1, v: string) => { const r: [string, string] = [...(set.r[k] ?? ['', ''])]; r[i] = v; set.r[k] = r; app.changed() }
  const count = (kind: string) => set.chips.filter(c => c.kind.startsWith(kind)).length, ranges = (...of: RangeKey[]) => of.filter(k => set.r[k]?.some(v => v !== '')).length
  // Every field the server knows is in one of the parts, or found by name.
  let every = $state.raw<Field[]>([]), typed = $state(''), asked = -1
  // Only where the panel is, once for each state of the library, and when it is opened, as a database can have been added.
  $effect(() => {
    const revision = app.revision, opened = app.panel
    if (app.page !== 'scenes' && app.page !== 'moments' || revision === asked && !opened) return
    asked = revision
    Promise.all([load(true), owned('scene').catch(() => [])]).then(l => (every = l.flat())).catch(() => { asked = -1 })
  })
  const known = $derived(app.page === 'moments' ? every : every.filter(f => f !== ADDED))
  // A custom field nothing has any more is still there while something is asked about it.
  const fields = $derived([...known, ...(set.conds ?? []).flatMap(c => { const f = lost(c); return f && !known.some(k => k.field === f.field && taken(k, c)) ? [f] : [] }).filter((f, i, l) => l.findIndex(x => x.field === f.field && x.kind === f.kind) === i)])
  const words = $derived(typed.trim()), hits = $derived(words ? search(fields, words) : [])
  /** Enter goes to the first result. It only presses what was asked for by name: never something that just stands first in a part, or is chosen already. */
  function first() {
    const to = document.querySelector<HTMLElement>('#side .finds :is(input, button)'); if (!to) return
    const named = to.closest('li') ? to.getAttribute('aria-pressed') === 'false' && to.querySelector('.what')?.textContent?.toLowerCase().includes(words.toLowerCase()) : !to.closest('.cnd-own')
    if (named) to.click(); else to.focus()
  }
  /** From what was found to the part it is in. */
  async function show(name: string) {
    typed = ''; fold(name, true); await tick()
    const it = [...document.querySelectorAll<HTMLElement>('#side summary')].find(x => x.querySelector('h4')?.textContent === name)
    for (let d = it?.closest('details'); d; d = d.parentElement?.closest('details')) d.open = true
    it?.focus({ preventScroll: true }); it?.scrollIntoView({ block: 'center' })
  }
  /** Fields that have a control of their own, for how they are mostly asked for. */
  const OWN = ['date', 'duration', 'height', 'my.plays', 'my.favorite', 'my.rating']
  const conds = (name: string) => (set.conds ?? []).filter(c => { const f = fields.find(f => f.field === c.field); return f && partOf(f) === name }).length
  const quicks = (name: string) => (name === 'Scene' ? ranges('year') : name === 'Video' ? ranges('min') + (set.height ? 1 : 0) : name === 'Watched and rated' ? ranges('stars') + (set.unplayed ? 1 : 0) + (set.fav ? 1 : 0) : 0)
  // To change something the list of parts is needed, not what was searched for.
  $effect(() => { if (app.editing) typed = '' })
  const lists = $derived<{ kind: 'tags' | 'scene.tags' | 'performers' | 'performers.tags' | 'studio' | 'folder' | 'missing' | 'collections'; name: string; items: { id: number | string; name: string; count?: number }[] }[]>([
    { kind: 'tags', name: app.page === 'moments' ? 'Moment tags' : 'Tags', items: tags }, ...(app.page === 'moments' ? [{ kind: 'scene.tags' as const, name: 'Tags of the scene', items: inScene }] : []), { kind: 'performers', name: 'Performers', items: performers }, { kind: 'performers.tags', name: 'Tags of performers', items: theirs }, { kind: 'studio', name: 'Studios', items: studios }, { kind: 'collections', name: 'Collections', items: collections }, { kind: 'folder', name: 'Folders', items: folders }, { kind: 'missing', name: 'Details missing', items: LACKS },
  ])
  const nothing = $derived(!!words && !hits.length && !lists.some(l => l.items.length && called(l.name, words) || l.items.some(x => x.name.toLowerCase().includes(words.toLowerCase()))))
</script>
{#snippet two(k: RangeKey, min: number, max: number, step = 1)}
  <div class="two" data-edit={k}>{#each ['From', 'To'] as l, i (l)}<input type="number" {min} {max} {step} inputmode={step < 1 ? 'decimal' : 'numeric'} placeholder={l} aria-label="{RANGES[k][0]} {l.toLowerCase()}" value={set.r[k]?.[i] ?? ''} onchange={e => put(k, i as 0 | 1, e.currentTarget.value)} />{/each}</div>
{/snippet}
{#snippet ranged(k: RangeKey, min: number, max: number, step?: number)}<section><h4>{RANGES[k][0]}{RANGES[k][1] && `, ${RANGES[k][1].trim()}`}</h4>{@render two(k, min, max, step)}</section>{/snippet}
{#snippet quick(f: Field)}
  {#if f.field === 'duration'}{@render ranged('min', 0, 999)}{:else if f.field === 'date'}{@render ranged('year', 1950, 2100)}{:else if f.field === 'my.rating'}{@render ranged('stars', 0, 10, 1)}
  {:else if f.field === 'my.plays'}<label class="tick" data-edit="unplayed"><input type="checkbox" checked={set.unplayed} onchange={e => { set.unplayed = e.currentTarget.checked; app.changed() }} />Not watched yet</label>
  {:else if f.field === 'my.favorite'}<label class="tick" data-edit="fav"><input type="checkbox" checked={set.fav} onchange={e => { set.fav = e.currentTarget.checked; app.changed() }} />{app.page === 'moments' ? 'Favourite scenes' : 'Favourites'}</label>
  {:else}<section><h4>Quality</h4><div class="seg" data-edit="height">{#each [[0, 'Any'], [720, '720p'], [1080, '1080p'], [2000, '4K']] as const as [h, t] (h)}<button aria-pressed={set.height === h} onclick={() => { set.height = h; app.changed() }}>{t}</button>{/each}</div></section>{/if}
{/snippet}
{#snippet part(name: string)}{@const p = inPart(fields, name)}
  {#if p.rows.length}<section><Fold {name} n={conds(name) + quicks(name)}><Condition rows={p.rows} few={p.few} own={OWN} {quick} opens={() => fold(name, true)} /></Fold></section>{/if}
{/snippet}
<div class="top">
  <div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>
    {#if some}<button onclick={e => { const it = e.currentTarget; if (app.grouping) app.grouped(true); app.view = cleared(view); app.changed(); onwards(it) }}>Clear</button>{/if}
    <button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if some || many}
    <div class="picked">
      {#each view.sets as s, i (i)}
        <div class="set" class:on={many && i === view.cur}>
          {#if many}<button class="which" aria-pressed={i === view.cur} onclick={() => { if (app.grouping) app.grouped(true); view.cur = i; app.changed() }}>{i ? 'or' : 'Either'}{#if i !== view.cur}<small>Edit</small>{/if}</button>{/if}
          <div class="chips">{#if parts(s).some(p => !p.group)}<Chips parts={parts(s).filter(p => !p.group)} />{:else if !s.groups?.length}<small>Choose filters below</small>{/if}</div>
          {#each s.groups ?? [] as g (g.id)}{#if !many || i === view.cur}<Group {g} />{:else}<small class="gsum word">{g.not ? 'Not ' : ''}{say(g)}</small>{/if}{/each}
        </div>
      {/each}
    </div>
  {/if}
  {#if app.grouping}<div class="ging" role="status"><span>Choices go into the group</span><button class="do" onclick={e => { const it = e.currentTarget; app.grouped(false); onwards(it) }}>Cancel</button><button class="do main" onclick={e => { const it = e.currentTarget; app.grouped(true); onwards(it) }}>Done</button></div>{/if}
</div>
{#if !app.grouping}<div class="comb"><button class="addor" onclick={() => app.group()}>Add a group…</button>{#if parts(set).length}<button class="addor" onclick={() => { view.sets.push(none()); view.cur = view.sets.length - 1; app.changed() }}>Or something else…</button>{/if}</div>{/if}
{#if app.why && some}<Why {total} {trouble} />{:else if some && !app.grouping}<button class="addor" onclick={() => app.explain(true)}>See what each part does…</button>{/if}
{#if app.page === 'scenes' && app.me?.can_edit && total && (some || view.q) && !app.grouping}<button class="do putall" onclick={() => (collecting = true)}><Icon name="plus" />Put {total === 1 ? 'this scene' : `all ${num(total)}`} in a collection…</button>{/if}
{#if collecting && total}<Collect n={total} what={{ query: question(view) }} close={() => (collecting = false)} done={() => { collecting = false; app.panel = false }} />{/if}
<SavedFilters page={app.page === 'moments' ? 'markers' : 'scenes'} />
<input class="ffind" type="search" placeholder="Find a filter: codec, a tag, a name…" aria-label="Find a filter" bind:value={typed}
  onkeydown={e => { if (e.key === 'Escape' && typed) { e.preventDefault(); typed = '' } else if (e.key === 'Enter') { e.preventDefault(); first() } }} />
{#if words}
  <div class="finds">
    {#if hits.length}<section><Condition rows={hits} own={OWN} {quick} done={() => (typed = '')} /></section>{/if}
    {#each lists as l (l.kind)}<Chooser kind={l.kind} name={l.name} items={l.items} find={words} open={() => show(l.name)} />{/each}
    {#if nothing}<p class="hint2" role="status">{some ? 'Nothing among what is shown fits that' : 'No filter, tag or name fits that'}</p>{/if}
  </div>
{:else}
{#if app.page === 'moments'}
  <Chooser kind="tags" name="Moment tags" folds {empty} items={tags} />
  <section class="mown"><Fold name="The moment" n={count('m.') + ranges('mlen', 'mat') + conds('The moment')}>{@render ranged('mlen', 0, 3600)}{@render ranged('mat', 0, 600)}<Chooser kind="m.has" name="With" items={MOMENT_HAS} /><Condition rows={inPart(fields, 'The moment').rows} opens={() => fold('The moment', true)} /></Fold></section>
  <h3 class="sub1">The scene it is in</h3>
  <Chooser kind="scene.tags" name="Tags of the scene" folds {empty} items={inScene} />
{:else}<Chooser kind="tags" name="Tags" folds {empty} items={tags} />{/if}
<Chooser kind="performers" name="Performers" folds {empty} items={performers} also={count('w.') + count('performers.tags') + ranges('wage', 'wcm', 'wcup', 'whips') + conds('People')}>
  {#snippet more()}{@const p = inPart(fields, 'People')}
    <Condition rows={p.rows} few={p.few} opens={() => fold('Performers', true)} />
    {#if theirs.length || count('performers.tags')}<Chooser kind="performers.tags" name="Tags of performers" folds {empty} items={theirs} />{/if}
  <WithPerformer into={{ set, changed: () => app.changed() }} />
  {/snippet}
</Chooser>
<Chooser kind="studio" name="Studios" folds {empty} items={studios} />
{#if several || set.chips.some(c => c.kind === 'folder')}<Chooser kind="folder" name="Folders" folds {empty} items={folders} />{/if}
{#if collections.length || set.chips.some(c => c.kind === 'collections')}<Chooser kind="collections" name="Collections" folds {empty} items={collections} />{/if}
{@render part('Scene')}{@render part('Video')}{@render part('Watched and rated')}{@render part('Custom fields')}{@render part('Other')}
<Chooser kind="missing" name="Details missing" folds items={LACKS} all />
{/if}
<style>
  .ffind { margin: 10px 0 6px; }
  .comb { display: flex; flex-wrap: wrap; gap: 0 12px; }
  /* What can be done with all that was found is a button, unlike what changes the filter. */
  .putall { width: 100%; min-height: 44px; margin: 6px 0 10px; } .putall :global(svg) { color: var(--accent); } .putall:hover :global(svg) { color: inherit; }
</style>
