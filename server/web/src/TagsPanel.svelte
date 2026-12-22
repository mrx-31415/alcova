<script lang="ts">
  import SavedFilters from './SavedFilters.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { clear, keep, look, ONLY, store } from './lib/tags.svelte'
  import { tagParts } from './lib/picked.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Icon from './Icon.svelte'
  /** The filters of the tags: which categories, and which kind of tag. */
  let { total }: { total: number | null } = $props()
  let all = $state(false)
  const flip = (k: 'cats' | 'only', v: string) => { look[k] = look[k].includes(v) ? look[k].filter(x => x !== v) : [...look[k], v]; keep() }
  const cats = $derived(store.all?.categories.filter(c => c.count > 0) ?? [])
</script>
<div class="top"><div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>{#if tagParts().length}<button onclick={e => { const it = e.currentTarget; clear(); onwards(it) }}>Clear</button>{/if}<button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if tagParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={tagParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="tags" />
<section><h4>Show only</h4><div class="only1">{#each ONLY as [k, t] (k)}<label class="tick"><input type="checkbox" checked={look.only.includes(k)} onchange={() => flip('only', k)} />{t}</label>{/each}</div></section>
{#if cats.length}<section><h4>Category</h4><div class="pchips" role="group" aria-label="Category">{#each all ? cats : cats.slice(0, 16) as c (c.id)}<button aria-pressed={look.cats.includes(c.name)} onclick={() => flip('cats', c.name)}>{c.name}<i>{num(c.count)}</i></button>{/each}<button aria-pressed={look.cats.includes('')} onclick={() => flip('cats', '')}>None</button>{#if cats.length > 16 && !all}<button class="every" onclick={() => (all = true)}>All {cats.length}</button>{/if}</div></section>{/if}
