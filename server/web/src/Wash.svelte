<script lang="ts">
  /** The page's own picture, blurred far behind it, so each scene and performer page has a colour of its own. */
  import { picture } from './lib/api'
  let { hash }: { hash: string | null | undefined } = $props()
  let shown = $state(false)
  $effect(() => { void hash; shown = false })
</script>
{#if hash}<img class="wash" class:in={shown} src={picture(hash, 480)} alt="" aria-hidden="true" decoding="async" onload={() => (shown = true)} />{/if}
