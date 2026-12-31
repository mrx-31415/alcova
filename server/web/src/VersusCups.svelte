<script lang="ts">
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Trophies, one for each tournament won. */
  let { n }: { n: number } = $props()
  const says = $derived(`${num(n)} ${n === 1 ? 'tournament' : 'tournaments'} won`)
</script>

{#if n}<span class="vscup" role="img" aria-label={says} title={says}><Icon name="cup" />{#if n > 1}{num(n)}{/if}</span>{/if}

<style>
  .vscup { display: inline-flex; flex: none; align-items: center; gap: 2px; color: var(--accent3); font-size: 13px; font-weight: 700; font-variant-numeric: tabular-nums; vertical-align: -3px; } .vscup :global(svg) { width: 18px; height: 18px; fill: color-mix(in srgb, currentColor 40%, transparent); stroke-width: 2; }
</style>
