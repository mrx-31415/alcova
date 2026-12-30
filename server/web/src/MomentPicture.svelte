<script lang="ts">
  import { untrack } from 'svelte'
  /** The picture of a moment on its scene's page. One just added gets its picture a little later, so it is asked for again.
   *  Only without one does `near` stand in: the closest of the timeline's pictures, which can be many seconds away. */
  // One of an example has none, and a number below zero.
  let { id, at, near }: { id: number; at: number; near?: string } = $props()
  const WAITS = [1000, 2000, 4000, 8000]
  let tries = $state(0), none = $state(untrack(() => id < 0)), wait = 0
  $effect(() => { void id; void at; tries = 0; none = id < 0; return () => clearTimeout(wait) })
  function failed() { if (tries < WAITS.length) wait = window.setTimeout(() => tries++, WAITS[tries]); else none = true }
</script>
{#if !none}{#key `${id} ${at} ${tries}`}<img src="/api/v1/moments/{id}/picture?at={at}&w=480{tries ? `&try=${tries}` : ''}" alt="" loading="lazy" decoding="async" onerror={failed} />{/key}{:else if near}<span class="cut9" style={near}></span>{/if}
<style>
  /* It is replaced each time it is asked for again, and a press on something that goes away is no click. */
  img { pointer-events: none; }
</style>
