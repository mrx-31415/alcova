<script lang="ts">
  import type { Schemas } from './lib/api'
  /** In place of what a plugin would do, while it stands still: why, and the way to it. */
  let { of, close }: { of: Schemas['NeedsYou']; /** What this stands in goes away first */ close?: () => void } = $props()
</script>
<p class="needs"><span>The new version of {of.name} needs your OK first.</span><a class="do" href="#/settings/plugins/{of.plugin}" onclick={() => close?.()}>Look at it</a></p>
<style>
  .needs { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin: 4px 0; }
</style>
