<script lang="ts">
  import SavedFilters from './SavedFilters.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { clear, keep, look, store } from './lib/tags.svelte'
  import { ONLY, USES, type Uses } from './lib/tag-filter'
  import TagPick from './TagPick.svelte'
  import { tagParts } from './lib/picked.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Icon from './Icon.svelte'
  /** The filters of the tags: which kind of tag, where in the tree, how much used, and which categories. */
  let { total }: { total: number | null } = $props()
  let all = $state(false)
  const flip = (k: 'cats' | 'only', v: string) => { look[k] = look[k].includes(v) ? look[k].filter(x => x !== v) : [...look[k], v]; keep() }
  const add = (k: 'under' | 'above', id: number) => { if (!look[k].includes(id)) look[k] = [...look[k], id]; keep() }
  function put(k: Uses, end: 'from' | 'to', v: string) {
    const r = { ...look.uses[k] }
    if (v.trim() === '' || !Number.isFinite(+v)) delete r[end]; else r[end] = +v
    look.uses = { ...look.uses, [k]: r }; keep()
  }
  const cats = $derived(store.all?.categories.filter(c => c.count > 0) ?? [])
</script>
<div class="top"><div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>{#if tagParts().length}<button onclick={e => { const it = e.currentTarget; clear(); onwards(it) }}>Clear</button>{/if}<button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if tagParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={tagParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="tags" />
<section><h4>Show only</h4><div class="only1">{#each Object.entries(ONLY) as [k, [t]] (k)}<label class="tick"><input type="checkbox" checked={look.only.includes(k)} onchange={() => flip('only', k)} />{t}</label>{/each}</div></section>
<section><h4>Anywhere below</h4><TagPick label="Anywhere below a tag" not={look.under} pick={id => add('under', id)} /></section>
<section><h4>Anywhere above</h4><TagPick label="Anywhere above a tag" not={look.above} pick={id => add('above', id)} /></section>
{#each Object.entries(USES) as [k, [name]] (k)}<section><h4>{name}</h4><div class="two" data-edit={k}>{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<input type="number" min="0" step="1" inputmode="numeric" placeholder={l} aria-label="{name} {l.toLowerCase()}" value={look.uses[k as Uses]?.[end] ?? ''} oninput={e => put(k as Uses, end, e.currentTarget.value)} />{/each}</div></section>{/each}
{#if cats.length}<section><h4>Category</h4><div class="pchips" role="group" aria-label="Category">{#each all ? cats : cats.slice(0, 16) as c (c.id)}<button aria-pressed={look.cats.includes(c.name)} onclick={() => flip('cats', c.name)}>{c.name}<i>{num(c.count)}</i></button>{/each}<button aria-pressed={look.cats.includes('')} onclick={() => flip('cats', '')}>None</button>{#if cats.length > 16 && !all}<button class="every" onclick={() => (all = true)}>All {cats.length}</button>{/if}</div></section>{/if}
