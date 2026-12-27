<script lang="ts">
  import { app } from './lib/state.svelte'
  /** When several plugins offer something in the same place: which one. */
  let box = $state<HTMLDialogElement>()
  $effect(() => { if (app.offering && box && !box.open) box.showModal() })
  const close = () => (app.offering = null)
</script>
{#if app.offering}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <dialog class="omenu" bind:this={box} aria-label="What to do with this" onclose={close} onclick={e => { if (e.target === box) close() }}>
    {#each app.offering as o (o.href)}<a class="do" href={o.href} onclick={close}>{o.name}</a>{/each}
    <button class="do" onclick={close}>Close</button>
  </dialog>
{/if}
<style>
  .omenu { width: min(320px, 90vw); padding: 14px; border: 0; border-radius: calc(20px * var(--rs)); background: var(--bg2); color: var(--ink); }
  .omenu[open] { display: grid; gap: 8px; }
  .omenu .do { display: grid; place-items: center; min-height: 48px; }
  .omenu::backdrop { background: rgb(0 0 0 / .5); }
</style>
