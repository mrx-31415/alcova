<script lang="ts">
  import type { Help } from './lib/guides'
  import { offered, startHelp, unhelped, tour } from './lib/tour.svelte'
  /** Offers help with a page the first time there is something to show. It never starts by itself. */
  let { of, title, says }: { of: Help; title: string; says: string } = $props()
</script>
{#if unhelped(of) && tour.at < 0}<div class="help5" role="region" aria-label="Help"><div><b>{title}</b><p>{says}</p></div><span><button class="do" onclick={() => offered(of)}>No thanks</button><button class="do main" onclick={() => startHelp(of)}>Show me</button></span></div>{/if}
<style>
  .help5 { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 18px; margin-bottom: 16px; padding: 16px 18px; border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 55%, transparent); animation: comes .4s both; }
  .help5 > div { flex: 1 1 260px; } p { margin: 2px 0 0; color: var(--dim); text-wrap: pretty; } span { display: flex; gap: 8px; margin-left: auto; }
  @keyframes comes { from { opacity: 0; } } @media (prefers-reduced-motion: reduce) { .help5 { animation: none; } }
</style>
