<script module lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ADDED, type Field } from './lib/conditions'
  let asked: Promise<Field[]> | null = null
  /** Asked again when the filters are opened, as a database can have been added. */
  export const load = (again = false) => ((again ? (asked = null) : asked) ?? (asked = api.get<Field[]>('/fields').then(l => [...l, ADDED]).catch(e => { asked = null; throw e })))
  /** Custom fields come and go, so they are asked for each time. */
  export const owned = (kind: 'scene' | 'performer') => api.get<Schemas['CustomName'][]>('/custom/' + kind).then(l => l.filter(n => !n.hidden).map(n => custom(n.field, n.numbers, n.label ?? undefined)))
  /** Where the conditions are kept, for another page than the scenes and moments. */
  export type Place = { load: () => Promise<Field[]>; list: () => Cond[]; put: (l: Cond[]) => void; count: (l: Cond[]) => Promise<number>; /** Before the number in `app.editing` */ key: string }
</script>
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { find, input, look, lost, make, own as custom, ready, step, taken, unit, ways, word } from './lib/conditions'
  import { question, target, type Cond, type View } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'

  const scenes: Place = {
    load: () => Promise.all([load(), owned('scene').catch(() => [])]).then(l => l.flat()), key: 'cond:',
    list: () => app.set.conds ?? [], put: l => { app.set.conds = l; app.changed() },
    count: l => { const v = $state.snapshot(app.view) as View; target(v).conds = l; return api.post<{ total: number }>(app.page === 'moments' ? '/moments/query' : '/scenes/query', { ...question(v), limit: 0 }).then(r => r.total) },
  }
  /** With `rows` it is a list of these fields, each opening where it stands, instead of one button for all of them. A field with
      a control of its own shows that, with the other ways to ask for it beside it. */
  let { at: spot = scenes, rows, own = [], quick, few = 99, opens, done }: { at?: Place; rows?: Field[]; /** Fields that have a control of their own */ own?: string[]; quick?: Snippet<[Field]>; /** How many show before More */ few?: number; /** One is about to be changed here */ opens?: () => void; /** One was added */ done?: () => void } = $props()
  let all = $state(false)
  const shown = $derived(rows && (all ? rows : rows.slice(0, few)))
  const same = (a: Field | null, b: Field) => a?.field === b.field && a.kind === b.kind
  let fields = $state<Field[]>([]), failed = $state(false), open = $state(false), typed = $state('')
  let field = $state.raw<Field | null>(null), w = $state(0), vals = $state<unknown[]>(['', '']), count = $state<number | null>(null)
  const way = $derived(field ? ways(field)[w] : null), ok = $derived(!!field && !!way && ready(field, way, vals))
  const found = $derived(find(fields, typed))

  function start() { open = true; failed = false; spot.load().then(f => (fields = f)).catch(() => (failed = true)) }
  // The condition that is being changed, and whether what fits it is left out.
  let was = $state.raw<Cond | null>(null), not = $state(false)
  const made = () => ({ ...make(field!, way!, vals), ...(was && not ? { not: true } : {}), ...(was?.off ? { off: true } : {}) })
  /** The conditions with this one among them: in the place of the one being changed, else after the others. */
  const placed = (all: Cond[] = [], at: number, c?: Cond) => (at < 0 ? [...all, ...(c ? [c] : [])] : all.flatMap((x, i) => (i === at ? (c ? [c] : []) : [x])))
  const place = () => (was ? spot.list().indexOf(was) : -1)
  function change(at: number) {
    const c = spot.list()[at]; if (!c) return
    if (rows) { let i = rows.findIndex(f => f.field === c.field && taken(f, c)); if (i < 0) i = rows.findIndex(f => f.field === c.field); if (i < 0) return; if (i >= few) all = true; opens?.() }
    app.editing = ''; field = null; open = true; failed = false
    spot.load().then(l => {
      fields = l; const f = l.find(x => x.field === c.field && taken(x, c)) ?? lost(c) ?? l.find(x => x.field === c.field); if (!f || !spot.list().includes(c)) return close()
      was = c; not = !!c.not; pick(f); const t = taken(f, c); if (t) { w = t.way; if (t.values.length) vals = t.values }
    }).catch(() => (failed = true))
  }
  $effect(() => { const k = app.editing; if (k.startsWith(spot.key)) { void rows; untrack(() => change(+k.slice(spot.key.length))) } })
  // Taken away meanwhile, or another filter was opened: there is nothing left to change.
  $effect(() => { if (was && !spot.list().includes(was)) untrack(close) })
  function close() { was = null; not = false; open = false; field = null; typed = ''; vals = ['', '']; w = 0 }
  // The values of a field with a short list, with how many of what is shown have each.
  let choices = $state<{ value: string; count: number }[] | null>(null)
  /** The filter without the condition being changed, so that its other values are offered too. */
  function around(): View { const v = $state.snapshot(app.view) as View, at = place(); if (at >= 0) { const s = target(v); s.conds = placed(s.conds, at) } return v }
  function pick(f: Field) {
    field = f; w = 0; vals = f.kind === 'choice' ? [] : ['', '']; choices = null
    if (f.kind === 'choice') api.post<Schemas['Facets']>(app.page === 'moments' ? '/moments/facets' : '/scenes/facets', { ...question(around()), limit: 1 }).then(r => { if (field === f) choices = r.choices[f.field] ?? [] }).catch(() => { if (field === f) { failed = true; field = null } })
  }
  function add() {
    if (!field || !way || !ok) return
    const at = place(), c = made(); close(); spot.put(placed(spot.list(), at, c)); done?.()
  }

  // How many would be left, asked a moment after the typing stops.
  let turn = 0
  $effect(() => {
    const me = ++turn
    if (!field || !way || !ok) { count = null; return }
    const all = $state.snapshot(placed(spot.list(), untrack(place), made())) as Cond[]
    const t = setTimeout(() => spot.count(all)
      .then(n => { if (me === turn) count = n }).catch(() => { if (me === turn) count = null }), 250)
    return () => clearTimeout(t)
  })
  const focus = (el: HTMLElement) => { el.focus() }
  const keys = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); close() } }
</script>

{#snippet editor()}{#if field}
    {#if !rows || own.includes(field.field)}<h4 class="cnd-head">{#if !was && !rows}<button aria-label="Another field" onclick={() => (field = null)}><Icon name="back" /></button>{/if}{look(field).name}{#if unit(field)}<small>in {unit(field)}</small>{/if}</h4>{/if}
    {#if field.field === 'cover_size'}<p class="hint2">Longest side of the original cover, in pixels.</p>{/if}
    <div class="two cnd-how" class:alone={!way?.needs || field.kind === 'choice'}>
      <select aria-label="How" bind:value={w} use:focus onkeydown={keys}>{#each ways(field) as x, i (i)}<option value={i}>{x.label}</option>{/each}</select>
      {#if way && way.needs && field.kind !== 'choice'}
        {#each Array(way.needs) as _, i (i)}
          <input type={input(field)} step={input(field) === 'number' ? step(field) : undefined} inputmode={input(field) === 'number' ? 'decimal' : undefined}
            placeholder={way.needs === 2 ? (i ? 'To' : 'From') : 'Value'} aria-label={way.needs === 2 ? (i ? 'To' : 'From') : 'Value'} bind:value={vals[i]}
            onkeydown={e => { keys(e); if (e.key === 'Enter') { e.preventDefault(); add() } }} />
        {/each}
      {/if}
    </div>
    {#if field.kind === 'choice' && way?.needs}<div class="pchips" role="group" aria-label={look(field).name}>{#each choices ?? [] as c (c.value)}<button aria-pressed={vals.includes(c.value)} onclick={() => (vals = vals.includes(c.value) ? vals.filter(v => v !== c.value) : [...vals, c.value])}>{word(c.value)}<i>{num(c.count)}</i></button>{:else}{#if choices}<p class="none">Not known for anything shown here</p>{/if}{/each}</div>{/if}
    {#if was}<label class="tick"><input type="checkbox" bind:checked={not} />Leave out what fits this</label>{/if}
    <p class="hint2" aria-live="polite">{!ok ? (field.kind === 'choice' ? 'Choose one or more' : way?.needs === 2 ? 'Type both ends' : 'Type a value') : count == null ? 'Counting…' : `${num(count)} would match`}</p>
    <div class="cnd-do"><button class="addor" onclick={close}>Cancel</button><button class="cnd-ok" disabled={!ok} onclick={add}>{was ? 'Change' : 'Add'}</button></div>
{/if}{/snippet}
{#snippet line(f: Field, name = look(f).name)}<button class="cnd-row" aria-label={name === look(f).name ? undefined : `${name}: ${look(f).name}`} aria-expanded={open && same(field, f)} onclick={() => { if (open && same(field, f)) return close(); close(); fields = rows!; open = true; pick(f) }}>{name}{#if name === look(f).name && unit(f)}<small>{unit(f)}</small>{/if}</button>{/snippet}
<section class="cnd" class:rows={!!rows} aria-label={was ? 'Change a condition' : rows ? undefined : 'Add a condition'}>
  {#if rows}
    {#if failed && !field}<p class="none">Something couldn't be loaded. Try again.</p>{/if}
    {#each shown! as f (f.field + f.kind)}
      {#if quick && own.includes(f.field)}<div class="cnd-own">{@render quick(f)}{@render line(f, 'Other ways')}</div>{:else}{@render line(f)}{/if}
      {#if open && same(field, f)}<div class="cnd-in">{@render editor()}</div>{/if}
    {/each}
    {#if rows.length > few}<button class="addor" aria-expanded={all} onclick={() => (all = !all)}>{all ? 'Fewer filters' : 'More filters'}</button>{/if}
  {:else if !open}
    <button class="cnd-add" onclick={start}><Icon name="plus" />Add a condition</button>
  {:else if !field}
    <h4>Add a condition</h4>
    <input type="search" placeholder={spot === scenes ? 'Find a field, like length or codec' : 'Find a field'} aria-label="Find a field" bind:value={typed} use:focus
      onkeydown={e => { keys(e); if (e.key === 'Enter' && found.length) { e.preventDefault(); pick(found[0][1][0]) } }} />
    <div class="cnd-list">
      {#if failed}<p class="none">The fields couldn't be loaded. <button class="addor" onclick={start}>Try again</button></p>
      {:else}
        {#each found as [g, list] (g)}
          <h5>{g}</h5>
          {#each list as f (f.field)}<button onclick={() => pick(f)}>{look(f).name}{#if unit(f)}<small>{unit(f)}</small>{/if}</button>{/each}
        {:else}{#if fields.length}<p class="none">No field by that name</p>{/if}{/each}
      {/if}
    </div>
    <button class="addor" onclick={close}>Cancel</button>
  {:else}
    {@render editor()}
  {/if}
</section>

<style>
  .cnd { display: grid; gap: 8px; }
  .cnd h4 { margin-bottom: 0; }
  .cnd-add { display: flex; align-items: center; gap: 8px; height: 40px; color: var(--accent); font-weight: 600; }
  .cnd-add :global(svg) { width: 18px; height: 18px; }
  .cnd-list { display: grid; max-height: 320px; overflow-y: auto; margin: 0 -8px; }
  .cnd-list h5 { font-size: 12px; text-transform: uppercase; letter-spacing: .06em; color: var(--dim); margin: 10px 8px 2px; font-weight: 650; }
  .cnd-list button { display: flex; justify-content: space-between; align-items: center; min-height: 38px; padding: 0 8px; border-radius: calc(9px * var(--rs)); text-align: left; }
  .cnd-list button:hover, .cnd-list button:focus-visible { background: var(--up); }
  .cnd-list small, .cnd-head small { color: var(--dim); font-size: 13px; font-weight: 450; }
  .cnd-head { display: flex; align-items: center; gap: 6px; }
  .cnd-head button { display: grid; place-items: center; width: 32px; height: 32px; border-radius: calc(9px * var(--rs)); margin-left: -6px; }
  .cnd-head button:hover { background: var(--up); }
  .cnd-head :global(svg) { width: 18px; height: 18px; }
  .cnd.rows { gap: 0; padding: 0; }
  .cnd-row { display: flex; justify-content: space-between; align-items: center; width: calc(100% + 16px); min-height: 38px; margin: 0 -8px; padding: 0 8px; border-radius: calc(9px * var(--rs)); text-align: left; }
  .cnd-row:hover, .cnd-row:focus-visible, .cnd-row[aria-expanded=true] { background: var(--up); }
  .cnd-row small { margin: 0 auto 0 8px; color: var(--dim); font-size: 13px; font-weight: 450; }
  .cnd-row::after { content: ''; flex: none; width: 7px; height: 7px; margin: -4px 5px 0 8px; border: solid var(--dim); border-width: 0 2px 2px 0; transform: rotate(45deg); }
  .cnd-row[aria-expanded=true]::after { margin-top: 4px; transform: rotate(225deg); }
  .cnd-own { position: relative; }
  .cnd-own > :global(section) { margin-top: 0 !important; }
  .cnd-own > .cnd-row::after { display: none; }
  .cnd-own > .cnd-row { position: absolute; top: 3px; right: 0; width: auto; min-height: 34px; margin: 0; color: var(--dim); font-size: 13px; }
  .cnd-own:has(> :global(section)) > .cnd-row { top: 5px; }
  .cnd-in { display: grid; gap: 8px; margin: 4px 0 10px; padding: 10px 12px 12px; border-radius: calc(12px * var(--rs)); background: var(--up); }
  @media (pointer: coarse) { .cnd-row, .cnd-own > .cnd-row, .cnd-own > :global(.tick) { min-height: 44px; } .cnd-own > .cnd-row, .cnd-own:has(> :global(section)) > .cnd-row { top: 0; } }
  .cnd-how { grid-template-columns: 1fr; }
  .cnd-how:not(.alone):has(input + input) { grid-template-columns: 1fr 1fr; }
  .cnd-how:not(.alone):has(input + input) select { grid-column: 1 / -1; }
  .cnd-do { display: flex; justify-content: flex-end; align-items: center; gap: 12px; }
  .cnd-ok { height: 40px; padding: 0 22px; border-radius: calc(12px * var(--rs)); background: var(--accent); color: var(--on); font-weight: 650; }
  .cnd-ok:disabled { opacity: .45; cursor: default; }
</style>
