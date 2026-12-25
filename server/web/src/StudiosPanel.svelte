<script lang="ts">
  import SavedFilters from './SavedFilters.svelte'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { clear, keep, look } from './lib/studios.svelte'
  import { ONLY, USES, type Uses } from './lib/studio-filter'
  import { studioParts } from './lib/picked.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Fold from './Fold.svelte'
  import TheirScenes from './TheirScenes.svelte'
  import Icon from './Icon.svelte'
  /** The filters of the studios: what they lack, where they are, and how many scenes they have. */
  let { total }: { total: number | null } = $props()
  const flip = (v: string) => { look.only = look.only.includes(v) ? look.only.filter(x => x !== v) : [...look.only, v]; keep() }
  function put(k: Uses, end: 'from' | 'to', v: string) {
    const r = { ...look.uses[k] }
    if (v.trim() === '' || !Number.isFinite(+v)) delete r[end]; else r[end] = +v
    look.uses = { ...look.uses, [k]: r }; keep()
  }
  const n = (...keys: string[]) => studioParts().filter(p => keys.includes(p.key)).length, only = (l: string[]) => l.map(k => 'only:' + k)
  const TREE = ['top', 'over'], NAMES = ['alias'], LACKS = ['unlinked', 'nopicture', 'nodetails']
</script>
{#snippet ticks(l: string[])}<div class="only1">{#each l as k (k)}<label class="tick" data-edit="only:{k}"><input type="checkbox" checked={look.only.includes(k)} onchange={() => flip(k)} />{ONLY[k][0]}</label>{/each}</div>{/snippet}
<div class="top"><div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>{#if studioParts().length}<button onclick={e => { const it = e.currentTarget; clear(); onwards(it) }}>Clear</button>{/if}<button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if studioParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={studioParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="studios" />
<section><Fold name="How many scenes" n={n(...Object.keys(USES), ...only(['once']))}>
  {#each Object.entries(USES) as [k, [name]] (k)}<section><h4>{name}</h4><div class="two" data-edit={k}>{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<input type="number" min="0" step="1" inputmode="numeric" placeholder={l} aria-label="{name} {l.toLowerCase()}" value={look.uses[k as Uses]?.[end] ?? ''} oninput={e => put(k as Uses, end, e.currentTarget.value)} />{/each}</div></section>{/each}
  {@render ticks(['once'])}
</Fold></section>
<TheirScenes set={look.scene} changed={keep} lists={['performers', 'tags']} />
<section><Fold name="Place in the tree" n={n(...only(TREE))}>{@render ticks(TREE)}</Fold></section>
<section><Fold name="Other names" n={n(...only(NAMES))}>{@render ticks(NAMES)}</Fold></section>
<section><Fold name="Details missing" n={n(...only(LACKS))}>{@render ticks(LACKS)}</Fold></section>
