<script lang="ts">
  import { parts, type Choice } from './lib/filter'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  let { set }: { set: Choice } = $props()
</script>
{#each parts(set) as p (p.text)}
  <span class="chip" class:not={p.not}>
    {#if p.flip}<button title={p.not ? 'Include instead' : 'Exclude instead'} onclick={() => { p.flip!(); app.changed() }}>{p.not ? 'Not ' : ''}{p.text}</button>{:else}<span class="fixed">{p.text}</span>{/if}
    <button aria-label="Remove {p.text}" onclick={() => { p.drop(); app.changed() }}><Icon name="close" /></button>
  </span>
{/each}
