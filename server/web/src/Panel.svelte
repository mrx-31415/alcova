<script lang="ts">
  import { edits } from './lib/pages'
  import SavedFilters from './SavedFilters.svelte'
  import { api, type Schemas } from './lib/api'
  import { around, cleared, CUPS, isAny, LACKS, MOMENT_HAS, none, parts, RANGES, say, type RangeKey } from './lib/filter'
  import { find, inPart, partOf, type Field } from './lib/conditions'
  import { fold } from './lib/folds.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Chooser from './Chooser.svelte'
  import Condition, { load } from './Condition.svelte'
  import Fold from './Fold.svelte'
  import Group from './Group.svelte'
  import Icon from './Icon.svelte'
  import type { Trouble } from './lib/trouble'
  import { named, type Folder } from './lib/folders'
  import Why from './Why.svelte'
  let { total, trouble }: { total: number | null; trouble: Trouble | null } = $props()
  type Counts = Schemas['Facets']
  let tags = $state<Counts['tags']>([]), performers = $state<Counts['performers']>([]), studios = $state<Counts['studios']>([]), folders = $state<ReturnType<typeof named>>([])
  const view = $derived(app.view), set = $derived(app.set), some = $derived(view.sets.some(s => parts(s).length || s.groups?.length)), many = $derived(view.sets.length > 1)
  // The last counts of each page, so coming back to it shows them at once.
  let turn = 0
  const counted = new Map<string, { key: string; got?: [Counts['tags'], Counts['performers'], Counts['studios'], ReturnType<typeof named>] }>()
  // Counts follow what is chosen. In a list where any one is enough, the others are counted as if nothing in it was chosen.
  $effect(() => {
    const page = app.page, revision = app.revision
    const ask = (skip?: 'tags' | 'performers' | 'studio' | 'folder') => JSON.stringify({ filter: around(view, skip), q: view.q, limit: 5000 })
    const want = { tags: ask(isAny(set, 'tags') ? 'tags' : undefined), performers: ask(isAny(set, 'performers') ? 'performers' : undefined), studio: ask('studio'), folder: ask('folder').replace(/5000}$/, '10000}') }
    // Counting is the heaviest question: only while the counts can be seen, and only again when something changed.
    if (page !== 'scenes' && page !== 'moments') return
    const key = JSON.stringify([revision, edits(), want]), was = counted.get(page)
    if (was?.key === key) { if (was.got) [tags, performers, studios, folders] = was.got; return }
    const it: { key: string; got?: [Counts['tags'], Counts['performers'], Counts['studios'], ReturnType<typeof named>] } = { key }
    counted.set(page, it)
    const me = ++turn
    const made = new Map<string, Promise<Counts>>()
    const get = (q: string) => made.get(q) ?? made.set(q, api.post<Counts>(app.page === 'moments' ? '/moments/facets' : '/scenes/facets', JSON.parse(q))).get(q)!
    Promise.all([get(want.tags), get(want.performers), get(want.studio), api.post<Folder[]>(page === 'moments' ? '/moments/folders' : '/scenes/folders', JSON.parse(want.folder))]).then(([t, p, s, f]) => { it.got = [t.tags, p.performers, s.studios, named(f)]; if (me === turn) [tags, performers, studios, folders] = it.got }).catch(() => { if (counted.get(page) === it) counted.delete(page) })
  })
  const put = (k: RangeKey, i: 0 | 1, v: string) => { const r: [string, string] = [...(set.r[k] ?? ['', ''])]; r[i] = v; set.r[k] = r; app.changed() }
  const count = (kind: string) => set.chips.filter(c => c.kind.startsWith(kind)).length, ranges = (...of: RangeKey[]) => of.filter(k => set.r[k]?.some(v => v !== '')).length
  // Every field the server knows is in one of the parts, or found by name.
  let fields = $state.raw<Field[]>([]), typed = $state(''), panel = $state<HTMLElement>()
  $effect(() => { load().then(l => (fields = l)).catch(() => {}) })
  const words = $derived(typed.trim()), hits = $derived(words ? find(fields, words).flatMap(([, l]) => l) : [])
  /** Fields that have a control of their own, for how they are mostly asked for. */
  const OWN = ['date', 'duration', 'height', 'my.rating']
  const conds = (name: string) => (set.conds ?? []).filter(c => { const f = fields.find(f => f.field === c.field); return f && partOf(f) === name }).length
  const quicks = (name: string) => (name === 'Scene' ? ranges('year') : name === 'Video' ? ranges('min') + (set.height ? 1 : 0) : name === 'Watching' ? ranges('stars') : 0)
  // To change something the list of parts is needed, not what was searched for.
  $effect(() => { if (app.editing) typed = '' })
  const lists = $derived<{ kind: 'tags' | 'performers' | 'studio' | 'folder' | 'missing'; name: string; items: { id: number | string; name: string; count?: number }[] }[]>([
    { kind: 'tags', name: app.page === 'moments' ? 'Moment tags' : 'Tags', items: tags }, { kind: 'performers', name: 'Performers', items: performers }, { kind: 'studio', name: 'Studios', items: studios }, { kind: 'folder', name: 'Folders', items: folders }, { kind: 'missing', name: 'Details missing', items: LACKS },
  ])
  const nothing = $derived(!!words && !hits.length && !lists.some(l => l.items.some(x => x.name.toLowerCase().includes(words.toLowerCase()))))
  /** What was started at the end of the panel is shown at its top. */
  const above = (f: () => void) => { f(); panel?.closest('#side')?.scrollTo({ top: 0 }) }
</script>
{#snippet two(k: RangeKey, min: number, max: number, step = 1)}
  <div class="two" data-edit={k}>{#each ['From', 'To'] as l, i (l)}<input type="number" {min} {max} {step} inputmode={step < 1 ? 'decimal' : 'numeric'} placeholder={l} aria-label="{RANGES[k][0]} {l.toLowerCase()}" value={set.r[k]?.[i] ?? ''} onchange={e => put(k, i as 0 | 1, e.currentTarget.value)} />{/each}</div>
{/snippet}
{#snippet ranged(k: RangeKey, min: number, max: number, step?: number)}<section><h4>{RANGES[k][0]}{RANGES[k][1] && `, ${RANGES[k][1].trim()}`}</h4>{@render two(k, min, max, step)}</section>{/snippet}
{#snippet quick(f: Field)}
  {#if f.field === 'duration'}{@render ranged('min', 0, 999)}{:else if f.field === 'date'}{@render ranged('year', 1950, 2100)}{:else if f.field === 'my.rating'}{@render ranged('stars', 0, 10, 1)}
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
{#if app.why && some}<Why {total} {trouble} />{:else if some && !app.grouping}<button class="addor" onclick={() => app.explain(true)}>See what each part does…</button>{/if}
<SavedFilters page={app.page === 'moments' ? 'markers' : 'scenes'} />
<input class="ffind" type="search" placeholder="Find a filter: codec, a tag, a name…" aria-label="Find a filter" bind:value={typed} bind:this={panel}
  onkeydown={e => { if (e.key === 'Escape' && typed) { e.preventDefault(); e.stopPropagation(); typed = '' } else if (e.key === 'Enter') { e.preventDefault(); document.querySelector<HTMLElement>('#side .finds button')?.click() } }} />
{#if words}
  <div class="finds">
    {#if hits.length}<section><Condition rows={hits} done={() => (typed = '')} /></section>{/if}
    {#each lists as l (l.kind)}<Chooser kind={l.kind} name={l.name} items={l.items} find={words} />{/each}
    {#if nothing}<p class="hint2" role="status">No filter, tag or name fits that</p>{/if}
  </div>
{:else}
<section><label class="tick" data-edit="unplayed"><input type="checkbox" checked={set.unplayed} onchange={e => { set.unplayed = e.currentTarget.checked; app.changed() }} />Not watched yet</label>
  <label class="tick" data-edit="fav"><input type="checkbox" checked={set.fav} onchange={e => { set.fav = e.currentTarget.checked; app.changed() }} />Favourites</label></section>
{#if app.page === 'moments'}
  <Chooser kind="tags" name="Moment tags" folds items={tags} />
  <section class="mown"><Fold name="The moment" n={count('m.') + ranges('mlen', 'mat')}>{@render ranged('mlen', 0, 3600)}{@render ranged('mat', 0, 600)}<Chooser kind="m.has" name="With" items={MOMENT_HAS} /></Fold></section>
  <h3 class="sub1">The scene it is in</h3>
{:else}<Chooser kind="tags" name="Tags" folds items={tags} />{/if}
<Chooser kind="performers" name="Performers" folds items={performers} also={count('w.') + ranges('wage', 'wcm', 'wcup', 'whips') + conds('People')}>
  {#snippet more()}{@const p = inPart(fields, 'People')}
    <Condition rows={p.rows} few={p.few} opens={() => fold('Performers', true)} />
  <Fold name="With a performer who is…" n={count('w.') + ranges('wage', 'wcm', 'wcup', 'whips')}>
      <p class="hint2">One and the same person fits all of this, with the age they had then.</p>
      {@render ranged('wage', 18, 99)}{@render ranged('wcm', 120, 220)}
      <section><h4>Cup</h4><div class="two" data-edit="wcup">{#each ['From', 'To'] as l, i (l)}<select aria-label="{RANGES.wcup[0]} {l.toLowerCase()}" value={set.r.wcup?.[i] ?? ''} onchange={e => put('wcup', i as 0 | 1, e.currentTarget.value)}><option value="">{l}</option>{#each CUPS as c, n (c)}<option value={String(n)}>{c}</option>{/each}</select>{/each}</div></section>
      {@render ranged('whips', 20, 70)}
      <Chooser kind="w.type" name="Breast type" items={['Natural', 'Fake'].map(x => ({ id: x, name: x }))} />
      <Chooser kind="w.butt" name="Butt" items={['Small', 'Medium', 'Large', 'Very large'].map(x => ({ id: x, name: x }))} />
      <Chooser kind="w.shape" name="Shape" items={['Hourglass', 'Bottom hourglass', 'Top hourglass', 'Spoon', 'Triangle', 'Inverted triangle', 'Rectangle'].map(x => ({ id: x, name: x }))} />
    </Fold>
  {/snippet}
</Chooser>
<Chooser kind="studio" name="Studios" folds items={studios} />
{#if folders.length > 1 || set.chips.some(c => c.kind === 'folder')}<Chooser kind="folder" name="Folders" folds items={folders} />{/if}
{@render part('Scene')}{@render part('Video')}{@render part('Watching')}{@render part('Other')}
<Chooser kind="missing" name="Details missing" folds items={LACKS} />
{/if}
{#if !app.grouping}<section class="comb"><h4>Combine</h4>
  <button class="addor" onclick={() => above(() => app.group())}>Add a group…</button>
  {#if parts(set).length}<button class="addor" onclick={() => above(() => { view.sets.push(none()); view.cur = view.sets.length - 1; app.changed() })}>Or something else…</button>{/if}
</section>{/if}
<style>
  .ffind { margin: 10px 0 6px; }
  .comb { display: flex; flex-wrap: wrap; gap: 0 20px; margin-top: 10px; border-top: 1px solid var(--line); }
  .comb h4 { flex: 1 0 100%; }
</style>
