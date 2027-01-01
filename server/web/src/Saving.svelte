<script lang="ts">
  import Icon from './Icon.svelte'
  import { saving, watch } from './lib/saving.svelte'
  $effect(watch)
  let me = $state<HTMLElement>()
  const there = $derived(!!saving.wrong || saving.slow > 0 || saving.away > 0)
  // Shown anew each time, as only what was shown last is above a window that is open.
  $effect(() => { if (there) me?.showPopover(); else me?.hidePopover() })
</script>
<div class="saving" class:wrong={!!saving.wrong} popover="manual" bind:this={me}>
  <span role="status">{#if saving.wrong}{:else if saving.away > 0}<i></i>Alcova doesn’t answer right now. Trying again…{:else if saving.slow > 0}<i></i>Saving…{/if}</span>
  <span role="alert">{saving.wrong}</span>
  {#if saving.wrong}<button class="icon" aria-label="Close" onclick={() => saving.close()}><Icon name="x" /></button>{/if}
</div>

<style>
  .saving { position: fixed; inset: auto; left: 50%; bottom: calc(22px + env(safe-area-inset-bottom)); translate: -50%; align-items: center; gap: 8px; width: max-content; max-width: calc(100vw - 24px); margin: 0; padding: 9px 16px; border: 0; border-radius: calc(20px * var(--rs)); background: var(--bg2); color: var(--ink); box-shadow: 0 6px 24px rgb(0 0 0 / .35); font-size: 14px; pointer-events: none; }
  .saving:popover-open { display: flex; }
  .wrong { padding-block: 4px; padding-right: 4px; pointer-events: auto; }
  span { display: flex; align-items: center; gap: 8px; } span:empty { display: none; }
  i { flex: none; width: 9px; height: 9px; border-radius: 50%; background: var(--accent); animation: saving 1s ease-in-out infinite alternate; }
  @keyframes saving { to { opacity: .3; } }
  @media (prefers-reduced-motion: reduce) { i { animation: none; } }
  @media (max-width: 760px) { .saving { bottom: calc(88px + env(safe-area-inset-bottom)); } }
</style>
