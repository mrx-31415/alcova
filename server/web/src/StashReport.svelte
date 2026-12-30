<script lang="ts">
  import type { Schemas } from './lib/api'
  import { num } from './lib/format'
  /** What a copy from Stash brought, what stayed there and why, and how much of it was compared. */
  let { copy }: { copy: Schemas['Copying'] } = $props()
  const KINDS = [['scenes', 'Scenes'], ['performers', 'Performers'], ['studios', 'Studios'], ['tags', 'Tags'], ['moments', 'Moments']] as const
  const n = $derived(copy.counts!)
</script>
<div class="tally" role="table" aria-label="What came over">
  <div role="row" class="th"><span role="columnheader"></span><span role="columnheader">New</span><span role="columnheader">Here already</span><span role="columnheader">Left out</span></div>
  {#each KINDS as [k, label] (k)}
    <div role="row"><span role="rowheader">{label}</span><b role="cell">{num(n[k].new)}</b><b role="cell">{num(n[k].existing)}</b><b role="cell">{num(n[k].skipped)}</b></div>
  {/each}
</div>
<p>{num(n.history)} plays and Os, and {num(n.filters)} saved {n.filters === 1 ? 'filter' : 'filters'}, are yours now.{n.scenes.existing ? ' Scenes that were here already only got what they lacked.' : ''}</p>
{#if copy.checks}<p>Every value was compared with Stash, in {num(copy.checks)} comparisons, and nothing differed.</p>{/if}
{#if copy.left_out.length}
  <details><summary>Stayed in Stash ({copy.left_out.length})</summary><ul class="left">{#each copy.left_out as l (l)}<li>{l}</li>{/each}</ul></details>
{/if}
<style>
  .tally { display: grid; gap: 4px; width: 100%; font-size: 14px; }
  .tally > div { display: grid; grid-template-columns: minmax(0, 1.4fr) repeat(3, minmax(0, 1fr)); gap: 6px; align-items: center; }
  .tally b { background: var(--up); border-radius: calc(10px * var(--rs)); padding: 8px; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .tally .th { color: var(--dim); }
  .left { margin: 4px 0 14px; padding-left: 20px; color: var(--dim); }
  .left li { overflow-wrap: anywhere; }
</style>
