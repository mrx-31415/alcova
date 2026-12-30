<script lang="ts">
  import { lengths, time } from './lib/format'
  import Icon from './Icon.svelte'
  /** The length of one's own file beside that of a match, so that another video stands out. */
  let { ours, theirs }: { ours?: number | null; theirs?: number | null } = $props()
  const l = $derived(lengths(ours, theirs))
</script>
{#if l}<small class="lens" class:off={!l.fits}><span>Your file <b>{time(ours)}</b></span><span>This match <b>{time(theirs)}</b></span><span class="so">{#if l.fits}<Icon name="check" />{/if}{l.says}</span></small>{/if}
<style>
  .lens { display: flex; flex-wrap: wrap; gap: 0 14px; color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; }
  .lens b { display: inline; color: var(--ink); font-weight: 650; }
  .so { color: var(--good); font-weight: 600; } .off .so { color: var(--warn); }
  .so :global(svg) { width: 15px; height: 15px; margin-right: 4px; stroke-width: 2.6; vertical-align: -3px; }
</style>
