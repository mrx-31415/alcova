<script module lang="ts">
  import { api, type Schemas } from './lib/api'
  import type { Field } from './lib/conditions'
  let asked: Promise<Field[]> | null = null
  /** Asked again each time a new condition is begun, as a database can have been added. */
  const load = (again = false) => ((again ? (asked = null) : asked) ?? (asked = api.get<Field[]>('/fields').catch(e => { asked = null; throw e })))
</script>
<script lang="ts">
  import { untrack } from 'svelte'
  import { find, input, look, make, ready, step, taken, unit, ways, word } from './lib/conditions'
  import { question, target, type Cond, type View } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'

  let fields = $state<Field[]>([]), failed = $state(false), open = $state(false), typed = $state('')
  let field = $state<Field | null>(null), w = $state(0), vals = $state<unknown[]>(['', '']), count = $state<number | null>(null)
  const way = $derived(field ? ways(field)[w] : null), ok = $derived(!!field && !!way && ready(field, way, vals))
  const found = $derived(find(fields, typed))

  function start() { open = true; failed = false; load(true).then(f => (fields = f)).catch(() => (failed = true)) }
  // The condition that is being changed, and whether what fits it is left out.
  let was = $state.raw<Cond | null>(null), not = $state(false)
  const made = () => ({ ...make(field!, way!, vals), ...(was && not ? { not: true } : {}), ...(was?.off ? { off: true } : {}) })
  /** The conditions with this one among them: in the place of the one being changed, else after the others. */
  const placed = (all: Cond[] = [], at: number, c?: Cond) => (at < 0 ? [...all, ...(c ? [c] : [])] : all.flatMap((x, i) => (i === at ? (c ? [c] : []) : [x])))
  const place = () => (was ? (app.set.conds ?? []).indexOf(was) : -1)
  function change(at: number) {
    const c = app.set.conds?.[at]; if (!c) return
    field = null; open = true; failed = false
    load().then(l => {
      fields = l; const f = l.find(x => x.field === c.field); if (!f || !app.set.conds?.includes(c)) return close()
      was = c; not = !!c.not; pick(f); const t = taken(f, c); if (t) { w = t.way; if (t.values.length) vals = t.values }
    }).catch(() => (failed = true))
  }
  $effect(() => { const k = app.editing; if (k.startsWith('cond:')) untrack(() => { app.editing = ''; change(+k.slice(5)) }) })
  // Taken away meanwhile, or another filter was opened: there is nothing left to change.
  $effect(() => { if (was && !app.set.conds?.includes(was)) untrack(close) })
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
    const s = app.set
    const at = place(), c = made(); close(); s.conds = placed(s.conds, at, c)
    app.changed()
  }

  // How many would be left, asked a moment after the typing stops.
  let turn = 0
  $effect(() => {
    const me = ++turn
    if (!field || !way || !ok) { count = null; return }
    const v = $state.snapshot(app.view) as View
    const s = target(v); s.conds = placed(s.conds, untrack(place), made())
    const t = setTimeout(() => api.post<{ total: number }>(app.page === 'moments' ? '/moments/query' : '/scenes/query', { ...question(v), limit: 0 })
      .then(r => { if (me === turn) count = r.total }).catch(() => { if (me === turn) count = null }), 250)
    return () => clearTimeout(t)
  })
  const focus = (el: HTMLElement) => { el.focus() }
  const keys = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); close() } }
</script>

<section class="cnd" aria-label={was ? 'Change a condition' : 'Add a condition'}>
  {#if !open}
    <button class="cnd-add" onclick={start}><Icon name="plus" />Add a condition</button>
  {:else if !field}
    <h4>Add a condition</h4>
    <input type="search" placeholder="Find a field, like length or codec" aria-label="Find a field" bind:value={typed} use:focus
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
    <h4 class="cnd-head">{#if !was}<button aria-label="Another field" onclick={() => (field = null)}><Icon name="back" /></button>{/if}{look(field).name}{#if unit(field)}<small>in {unit(field)}</small>{/if}</h4>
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
  .cnd-how { grid-template-columns: 1fr; }
  .cnd-how:not(.alone):has(input + input) { grid-template-columns: 1fr 1fr; }
  .cnd-how:not(.alone):has(input + input) select { grid-column: 1 / -1; }
  .cnd-do { display: flex; justify-content: flex-end; align-items: center; gap: 12px; }
  .cnd-ok { height: 40px; padding: 0 22px; border-radius: calc(12px * var(--rs)); background: var(--accent); color: var(--on); font-weight: 650; }
  .cnd-ok:disabled { opacity: .45; cursor: default; }
</style>
