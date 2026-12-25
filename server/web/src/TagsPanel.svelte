<script lang="ts">
  import SavedFilters from './SavedFilters.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { clear, keep, look, store } from './lib/tags.svelte'
  import { ONLY, USES, type Uses } from './lib/tag-filter'
  import TagPick from './TagPick.svelte'
  import { tagParts } from './lib/picked.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Fold from './Fold.svelte'
  import TheirScenes from './TheirScenes.svelte'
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
  const n = (...keys: string[]) => tagParts().filter(p => keys.includes(p.key) || keys.includes(p.key.split(':')[0])).length, only = (...l: string[]) => l.map(k => 'only:' + k)
  const TREE = ['top', 'loose', 'many'], USED = ['moments', 'unused', 'once'], NAMES = ['alias', 'noalias']
</script>
{#snippet ticks(l: string[])}<div class="only1">{#each l as k (k)}<label class="tick" data-edit="only:{k}"><input type="checkbox" checked={look.only.includes(k)} onchange={() => flip('only', k)} />{ONLY[k][0]}</label>{/each}</div>{/snippet}
<div class="top"><div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>{#if tagParts().length}<button onclick={e => { const it = e.currentTarget; clear(); onwards(it) }}>Clear</button>{/if}<button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if tagParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={tagParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="tags" />
<section><Fold name="Category" n={n('cats', ...only('nocat'))}>{#if cats.length}<section><div class="pchips" role="group" aria-label="Category" data-edit="cats">{#each cats.filter((c, i) => all || i < 16 || look.cats.includes(c.name)) as c (c.id)}<button data-edit="cats:{c.name}" aria-pressed={look.cats.includes(c.name)} onclick={() => flip('cats', c.name)}>{c.name}<i>{num(c.count)}</i></button>{/each}<button data-edit="cats:" aria-pressed={look.cats.includes('')} onclick={() => flip('cats', '')}>None</button>{#if cats.length > 16 && !all}<button class="every" onclick={() => (all = true)}>All {num(cats.length)}</button>{/if}</div></section>{/if}{@render ticks(['nocat'])}</Fold></section>
<TheirScenes set={look.scene} changed={keep} lists={['performers', 'studio', 'tags']} />
<section><Fold name="Place in the tree" n={n('under', 'above', ...only(...TREE))}>
  <section data-edit="under"><h4>Anywhere below</h4><TagPick label="Anywhere below a tag" not={look.under} pick={id => add('under', id)} /></section>
  <section data-edit="above"><h4>Anywhere above</h4><TagPick label="Anywhere above a tag" not={look.above} pick={id => add('above', id)} /></section>
  {@render ticks(TREE)}
</Fold></section>
<section><Fold name="How much it is used" n={n(...Object.keys(USES), ...only(...USED))}>
  {#each Object.entries(USES) as [k, [name]] (k)}<section><h4>{name}</h4><div class="two" data-edit={k}>{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<input type="number" min="0" step="1" inputmode="numeric" placeholder={l} aria-label="{name} {l.toLowerCase()}" value={look.uses[k as Uses]?.[end] ?? ''} oninput={e => put(k as Uses, end, e.currentTarget.value)} />{/each}</div></section>{/each}
  {@render ticks(USED)}
</Fold></section>
<section><Fold name="Other names" n={n(...only(...NAMES))}>{@render ticks(NAMES)}</Fold></section>
