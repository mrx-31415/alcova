<script lang="ts">
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { clear, keep, look } from './lib/studios.svelte'
  import { ONLY, USES, type Uses } from './lib/studio-filter'
  import { studioParts } from './lib/picked.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Icon from './Icon.svelte'
  /** The filters of the studios: what they lack, where they are, and how many scenes they have. */
  let { total }: { total: number | null } = $props()
  const flip = (v: string) => { look.only = look.only.includes(v) ? look.only.filter(x => x !== v) : [...look.only, v]; keep() }
  function put(k: Uses, end: 'from' | 'to', v: string) {
    const r = { ...look.uses[k] }
    if (v.trim() === '' || !Number.isFinite(+v)) delete r[end]; else r[end] = +v
    look.uses = { ...look.uses, [k]: r }; keep()
  }
</script>
<div class="top"><div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>{#if studioParts().length}<button onclick={e => { const it = e.currentTarget; clear(); onwards(it) }}>Clear</button>{/if}<button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if studioParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={studioParts()} /></div></div></div>{/if}
</div>
<section><h4>Show only</h4><div class="only1">{#each Object.entries(ONLY) as [k, [t]] (k)}<label class="tick"><input type="checkbox" checked={look.only.includes(k)} onchange={() => flip(k)} />{t}</label>{/each}</div></section>
{#each Object.entries(USES) as [k, [name]] (k)}<section><h4>{name}</h4><div class="two" data-edit={k}>{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<input type="number" min="0" step="1" inputmode="numeric" placeholder={l} aria-label="{name} {l.toLowerCase()}" value={look.uses[k as Uses]?.[end] ?? ''} oninput={e => put(k as Uses, end, e.currentTarget.value)} />{/each}</div></section>{/each}
