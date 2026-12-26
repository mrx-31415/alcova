<script lang="ts">
  import { store, undo } from './lib/collections.svelte'
  import Icon from './Icon.svelte'
  /** What was just done to a collection, and Undo. */
  let { changed = () => {} }: { /** After it was undone */ changed?: () => void } = $props()
  let wrong = $state('')
  async function go() { wrong = ''; try { await undo(); changed() } catch (e) { wrong = (e as Error).message } }
</script>
{#if store.done}<div class="strip did" role="status"><span>{wrong || store.done.said}</span>{#if store.done.run}<button class="do" onclick={go}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (store.done = null)}><Icon name="close" /></button></div>{/if}
<style>
  /* These are short, so Undo fits beside them on a phone too. */
  .strip.did { display: flex; }
</style>
