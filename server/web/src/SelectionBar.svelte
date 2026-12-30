<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import { num } from './lib/format'
  import type { selection } from './lib/selection.svelte'
  let { picks, total, kind, actions }: { picks: ReturnType<typeof selection>; total: number | null; kind: 'scenes' | 'performers'; actions: Snippet } = $props()
  const state = $derived(picks.state)
  const finger = !matchMedia('(hover:hover)').matches
  $effect(() => {
    if (!state.choosing) return
    document.documentElement.setAttribute('data-choosing', '')
    return () => document.documentElement.removeAttribute('data-choosing')
  })
</script>
{#if state.choosing}<div id="bulk" role="region" aria-label="Selected"><b>{picks.many ? `${num(picks.many)} selected` : state.some ? `Some of ${num(total ?? 0)}` : `Tap the ${kind} you want`}{#if state.error}<small class="wrong" role="alert">{state.error}</small>{:else if state.picked.length === 1 && !state.some}<small>{finger ? 'Hold' : 'Shift-click'} another for all between</small>{/if}</b>
  {#if state.some}<form onsubmit={picks.take}><input type="number" inputmode="numeric" min="1" required aria-label="How many" bind:value={state.count} /><span>from number</span><input type="number" inputmode="numeric" min="1" required aria-label="From number" bind:value={state.from} /><button class="do main" disabled={state.taking}>Select</button></form>
  {:else}<div>{#if !state.whole && (total ?? 0) > state.picked.length}<button class="do" onclick={() => (state.whole = true)}>All {num(total ?? 0)}</button><button class="do" onclick={picks.askSome}>Some…</button>{/if}{@render actions()}</div>{/if}
  <button class="ex" aria-label={state.some ? 'Back' : 'Stop selecting'} onclick={state.some ? picks.back : picks.stop}><Icon name="close" /></button></div>{/if}
