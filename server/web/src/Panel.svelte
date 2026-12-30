<script lang="ts">
  import Help from './Help.svelte'
  import { startHelp } from './lib/tour.svelte'
  import { tick, untrack } from 'svelte'
  import { edits } from './lib/pages'
  import SavedFilters from './SavedFilters.svelte'
  import { api, type Schemas } from './lib/api'
  import { alwaysAny, around, cleared, groups, isAny, joined, LACKS, MOMENT_HAS, none, parts, question, RANGES, say, type RangeKey, type Choice, type Joined, type Kind, type Part } from './lib/filter'
  import { ADDED, called, inPart, lost, partOf, search, taken, type Field } from './lib/conditions'
  import { fold } from './lib/folds.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Chooser, { lookedFor, MOST } from './Chooser.svelte'
  import Collect from './Collect.svelte'
  import Condition, { load, owned } from './Condition.svelte'
  import Fold from './Fold.svelte'
  import Group from './Group.svelte'
  import Icon from './Icon.svelte'
  import type { Trouble } from './lib/trouble'
  import Why from './Why.svelte'
  import WithPerformer from './WithPerformer.svelte'
  let { total, trouble }: { total: number | null; trouble: Trouble | null } = $props()
  /** A list as the server cut it, for what was typed then. */
  type Cut = Schemas['FilterList'] & { find: string }
  type Lists = Partial<Record<Schemas['ListKind'], Cut>>
  // The last lists of each page, so coming back to it shows them at once.
  const kept = new Map<string, { keys: Partial<Record<Schemas['ListKind'], string>>; lists: Lists }>()
  let browse = $state.raw<Lists>({}), hunt = $state.raw<{ words: string; lists: Lists }>({ words: '', lists: {} }), collecting = $state(false)
  const view = $derived(app.view), set = $derived(app.set), some = $derived(view.sets.some(s => parts(s).length || s.groups?.length)), many = $derived(view.sets.length > 1)
  // Folders stay in the panel when what is chosen leaves one or none, and an empty list says why once the counts are here.
  let several = $state(false)
  $effect(() => { if ((browse.folder?.all ?? 0) + (browse.folder?.kept.length ?? 0) > 1) several = true })
  const here = $derived(!!browse.tags), empty = $derived(here && some)
  const KINDS = ['tags', 'performers', 'performers.tags', 'studio', 'collections', 'folder'] as const, listed = $derived<Schemas['ListKind'][]>(app.page === 'moments' ? [...KINDS, 'scene.tags'] : [...KINDS])
  /** What a list is counted within. In one where any one is enough, the others are counted as if nothing in it was chosen. */
  const within = (kind: Schemas['ListKind']) => ({ filter: around(view, kind === 'studio' || kind === 'folder' || isAny(set, kind) ? kind : undefined), q: view.q })
  /** Asks for these lists, those within the same in one question. Only what is shown comes over: a list can have thousands. */
  async function cut(page: string, want: Schemas['ListWant'][]): Promise<Lists> {
    const by = new Map<string, Schemas['ListWant'][]>()
    for (const w of want) { const k = JSON.stringify(within(w.list)); by.set(k, [...(by.get(k) ?? []), w]) }
    const got: Lists = {}
    await Promise.all([...by].map(async ([k, lists]) => { const l = await api.post<Schemas['FilterList'][]>(page === 'moments' ? '/moments/filter-lists' : '/scenes/filter-lists', { ...JSON.parse(k), lists }); lists.forEach((w, i) => (got[w.list] = { ...l[i], find: w.find ?? '' })) }))
    return got
  }
  // Counting is the heaviest question: only while the counts can be seen, and only the lists something changed for.
  $effect(() => {
    const page = app.page, state = JSON.stringify([app.revision, edits()])
    if (page !== 'scenes' && page !== 'moments') return
    const was = kept.get(page) ?? { keys: {}, lists: {} }
    kept.set(page, was)
    untrack(() => (browse = was.lists))
    // A few more than are shown, so the next one is there when one is chosen.
    const want = listed.map(list => { const find = lookedFor(list); return { list, find, limit: find ? MOST.typed : MOST.first + 5, keep: set.chips.filter(c => c.kind === list).map(c => c.id) } })
    const asks = want.map(w => ({ w, key: state + JSON.stringify([within(w.list), w]) })).filter(({ w, key }) => was.keys[w.list] !== key)
    if (!asks.length) return
    const ask = () => {
      for (const { w, key } of asks) was.keys[w.list] = key
      cut(page, asks.map(a => a.w)).then(got => {
        was.lists = { ...was.lists, ...Object.fromEntries(asks.filter(({ w, key }) => was.keys[w.list] === key).map(({ w }) => [w.list, got[w.list]])) }
        if (app.page === page) browse = was.lists
      }).catch(() => { for (const { w, key } of asks) if (was.keys[w.list] === key) delete was.keys[w.list] })
    }
    // Not for each letter while someone types.
    if (!asks.some(a => a.w.find)) return ask()
    const t = setTimeout(ask, 100)
    return () => clearTimeout(t)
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
  // Until the answer is here, what was found for the letters before it is looked through.
  let hunting: Promise<unknown> = Promise.resolve(), round = 0
  $effect(() => {
    const page = app.page, find = words; void app.revision; void edits()
    if (!find || page !== 'scenes' && page !== 'moments') { round++; hunt = { words: '', lists: {} }; return }
    const want = listed.map(list => ({ list, find, limit: MOST.found, fill: called(NAMES[list], find) })), me = ++round
    void JSON.stringify(want.map(w => within(w.list)))
    hunting = new Promise(done => setTimeout(done, 60)).then(() => (me === round ? cut(page, want).then(lists => { if (me === round) hunt = { words: find, lists } }) : undefined)).catch(() => {})
  })
  /** Enter goes to the first result. It only presses what was asked for by name: never something that just stands first in a part, or is chosen already. */
  async function first() {
    for (let w; w !== hunting;) { w = hunting; await w }
    await tick()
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
  /** What is chosen in a set, in one line with its groups, also one that is still empty while it is changed. */
  const line = (s: Choice): Joined => { const own = joined(s), all = parts(s), more = (s.groups ?? []).filter(g => parts(g).length || g.id === view.at || groups(g).some(([x]) => x.id === view.at)).map(g => all.find(p => p.group === g) ?? { key: 'group:' + g.id, text: '', not: false, drop: () => {}, group: g }); return more.length ? { by: 'and', all: [...own.all, ...more] } : own }
  /** Presses on the words between: "and" becomes "or" for the two beside it, and back. A scene has one studio, so between those it is always "or". */
  function turn(s: Choice, j: Joined, i: number) {
    if (j.by === 'and') return () => app.either(j.all[i - 1], j.all[i])
    const kind = (j.all[0] as Part).key.split(':')[0] as Kind
    return alwaysAny(kind) ? undefined : () => { s.any[kind] = false; app.changed() }
  }
  // What was chosen last is what one most likely wants another for.
  let latest = $state(''), had = new Set<string>()
  $effect(() => { const keys = line(view.sets[view.cur]).all.flatMap(x => ('all' in x ? x.all.map(y => (y as Part).key) : [x.key])), fresh = keys.filter(k => !had.has(k)); had = new Set(keys); if (fresh.length) untrack(() => (latest = fresh.at(-1)!)) })
  const beside = $derived.by(() => { const all = joined(view.sets[view.cur]).all, has = (x: Part | Joined): boolean => ('all' in x ? x.all.some(has) : x.key === latest); const top = all.find(has) ?? all.at(-1); return top && 'all' in top && top.by === 'and' ? (top.all.find(has) ?? top.all.at(-1)) : top })
  const short = (x: Part | Joined): string => ('all' in x ? x.all.map(short).join(' or ') : (x.not ? 'Not ' : '') + x.text)
  /** Fields that have a control of their own, for how they are mostly asked for. */
  const OWN = ['date', 'duration', 'height', 'my.plays', 'my.favorite', 'my.rating']
  const conds = (name: string) => (set.conds ?? []).filter(c => { const f = fields.find(f => f.field === c.field); return f && partOf(f) === name }).length
  const quicks = (name: string) => (name === 'Scene' ? ranges('year') : name === 'Video' ? ranges('min') + (set.height ? 1 : 0) : name === 'Watched and rated' ? ranges('stars') + (set.unplayed ? 1 : 0) + (set.fav ? 1 : 0) : 0)
  // To change something the list of parts is needed, not what was searched for.
  $effect(() => { if (app.editing) typed = '' })
  const NAMES = $derived<Record<Schemas['ListKind'], string>>({ tags: app.page === 'moments' ? 'Moment tags' : 'Tags', 'scene.tags': 'Tags of the scene', performers: 'Performers', 'performers.tags': 'Tags of performers', studio: 'Studios', collections: 'Collections', folder: 'Folders' })
  const ORDER = ['tags', 'scene.tags', 'performers', 'performers.tags', 'studio', 'collections', 'folder'] as const
  const finds = $derived(ORDER.filter(k => listed.includes(k)).map(kind => ({ kind, name: NAMES[kind], cut: hunt.lists[kind] ?? browse[kind] })))
  const nothing = $derived(!!words && hunt.words === words && !hits.length && !finds.some(l => l.cut?.items.length) && !(called('Details missing', words) || LACKS.some(x => x.name.toLowerCase().includes(words.toLowerCase()))))
</script>
{#snippet group(g: Choice)}{#if view.sets[view.cur].groups?.includes(g)}<Group {g} />{:else}<small class="gsum word">{g.not ? 'Not ' : ''}{say(g)}</small>{/if}{/snippet}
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
    <button class="help6" aria-label="Help with filters" title="Help with filters" onclick={() => startHelp('filters')}>?</button>
    <button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if some || many}
    <div class="picked">
      {#each view.sets as s, i (i)}
        <div class="set" class:on={many && i === view.cur}>
          {#if many}<button class="which" aria-pressed={i === view.cur} onclick={() => { if (app.grouping) app.grouped(true); view.cur = i; app.changed() }}>{i ? 'or' : 'Either'}{#if i !== view.cur}<small>Edit</small>{/if}</button>{/if}
          <div class="chips">{#if line(s).all.length}<Chips joined={line(s)} {group} turn={(j, n) => (many && i !== view.cur || app.grouping ? undefined : turn(s, j, n))} />{:else}<small>Choose filters below</small>{/if}</div>
        </div>
      {/each}
    </div>
  {/if}
  {#if app.grouping}<div class="ging" role="status"><span>Add more below</span><button class="do" onclick={e => { const it = e.currentTarget; app.grouped(false); onwards(it) }}>Cancel</button><button class="do main" onclick={e => { const it = e.currentTarget; app.grouped(true); onwards(it) }}>Done</button></div>{/if}
</div>
{#if some && !app.grouping}<Help of="filters" title="There is more to filters" says="Want a quick look at how to combine and save them?" />{/if}
{#if !app.grouping}<div class="comb">{#if beside}<button class="addor orto" onclick={() => app.or(beside)}><span>{short(beside)}</span> or…</button>{/if}{#if parts(set).length}<button class="addor" onclick={() => { view.sets.push(none()); view.cur = view.sets.length - 1; app.changed() }}>{many ? 'Or another filter…' : 'Or a second filter…'}</button>{/if}</div>{/if}
{#if app.why && some}<Why {total} {trouble} />{:else if some && !app.grouping}<button class="addor" onclick={() => app.explain(true)}>See what each part does…</button>{/if}
{#if app.page === 'scenes' && app.me?.can_edit && total && (some || view.q) && !app.grouping}<button class="do putall" onclick={() => (collecting = true)}><Icon name="plus" />Put {total === 1 ? 'this scene' : `all ${num(total)}`} in a collection…</button>{/if}
{#if collecting && total}<Collect n={total} what={{ query: question(view) }} close={() => (collecting = false)} done={() => { collecting = false; app.panel = false }} />{/if}
<SavedFilters page={app.page === 'moments' ? 'markers' : 'scenes'} />
<input class="ffind" type="search" placeholder="Find a filter: codec, a tag, a name…" aria-label="Find a filter" bind:value={typed}
  onkeydown={e => { if (e.key === 'Escape' && typed) { e.preventDefault(); typed = '' } else if (e.key === 'Enter') { e.preventDefault(); first() } }} />
{#if words}
  <div class="finds">
    {#if hits.length}<section><Condition rows={hits} own={OWN} {quick} done={() => (typed = '')} /></section>{/if}
    {#each finds as l (l.kind)}<Chooser kind={l.kind} name={l.name} items={l.cut?.items ?? []} cut={l.cut} find={words} open={() => show(l.name)} />{/each}
    <Chooser kind="missing" name="Details missing" items={LACKS} find={words} open={() => show('Details missing')} />
    {#if nothing}<p class="hint2" role="status">{some ? 'Nothing among what is shown fits that' : 'No filter, tag or name fits that'}</p>{/if}
  </div>
{:else}
{#if app.page === 'moments'}
  <Chooser kind="tags" name="Moment tags" folds {empty} items={browse.tags?.items ?? []} cut={browse.tags} />
  <section class="mown"><Fold name="The moment" n={count('m.') + ranges('mlen', 'mat') + conds('The moment')}>{@render ranged('mlen', 0, 3600)}{@render ranged('mat', 0, 600)}<Chooser kind="m.has" name="With" items={MOMENT_HAS} /><Condition rows={inPart(fields, 'The moment').rows} opens={() => fold('The moment', true)} /></Fold></section>
  <h3 class="sub1">The scene it is in</h3>
  <Chooser kind="scene.tags" name="Tags of the scene" folds {empty} items={browse['scene.tags']?.items ?? []} cut={browse['scene.tags']} />
{:else}<Chooser kind="tags" name="Tags" folds {empty} items={browse.tags?.items ?? []} cut={browse.tags} />{/if}
<Chooser kind="performers" name="Performers" folds {empty} items={browse.performers?.items ?? []} cut={browse.performers} also={count('w.') + count('performers.tags') + ranges('wage', 'wcm', 'wcup', 'whips') + conds('People')}>
  {#snippet more()}{@const p = inPart(fields, 'People')}
    <Condition rows={p.rows} few={p.few} opens={() => fold('Performers', true)} />
    {#if browse['performers.tags']?.all || lookedFor('performers.tags') || count('performers.tags')}<Chooser kind="performers.tags" name="Tags of performers" folds {empty} items={browse['performers.tags']?.items ?? []} cut={browse['performers.tags']} />{/if}
  <WithPerformer into={{ set, changed: () => app.changed() }} />
  {/snippet}
</Chooser>
<Chooser kind="studio" name="Studios" folds {empty} items={browse.studio?.items ?? []} cut={browse.studio} />
{#if several || set.chips.some(c => c.kind === 'folder')}<Chooser kind="folder" name="Folders" folds {empty} items={browse.folder?.items ?? []} cut={browse.folder} />{/if}
{#if browse.collections?.all || set.chips.some(c => c.kind === 'collections')}<Chooser kind="collections" name="Collections" folds {empty} items={browse.collections?.items ?? []} cut={browse.collections} />{/if}
{@render part('Scene')}{@render part('Video')}{@render part('Watched and rated')}{@render part('Custom fields')}{@render part('Other')}
<Chooser kind="missing" name="Details missing" folds items={LACKS} all />
{/if}
<style>
  .ffind { margin: 10px 0 6px; }
  .orto { display: flex; align-items: center; gap: .3em; max-width: 100%; } .orto span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .set > .chips { padding-top: 5px; }
  .set :global(.grp:not(.simple)) { flex: 1 0 100%; min-width: 0; }
  .comb { display: flex; flex-wrap: wrap; gap: 0 12px; }
  /* What can be done with all that was found is a button, unlike what changes the filter. */
  .putall { width: 100%; min-height: 44px; margin: 6px 0 10px; } .putall :global(svg) { color: var(--accent); } .putall:hover :global(svg) { color: inherit; }
</style>
