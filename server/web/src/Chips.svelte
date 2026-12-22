<script module lang="ts">
  import { tick } from 'svelte'
  /** What was pressed goes away with what it removed: the focus moves to the next chip, else to the panel it was in, else to Filter. */
  export async function onwards(from: HTMLElement) {
    const all = [...from.closest('.chips')?.querySelectorAll<HTMLElement>('.chip .rm') ?? []], i = all.indexOf(from), near = i < 0 ? [] : [all[i + 1], all[i - 1]], panel = from.closest('#side')
    await tick()
    const seen = (e?: HTMLElement | null) => !!e?.isConnected && e.checkVisibility()
    const to = [...near, panel?.querySelector<HTMLElement>('.top .x'), panel?.querySelector<HTMLElement>('.saved .toggle'), ...['filter', 'dfilter'].map(x => document.getElementById(x))].find(seen)
    if (!from.isConnected) to?.focus({ preventScroll: true })
  }
</script>
<script lang="ts">
  import type { Part } from './lib/filter'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  let { parts }: { parts: Part[] } = $props()
</script>
{#each parts as p (p.key)}
  <span class="chip" class:not={p.not} class:away={p.off}>
    {#if p.flip}<button title={p.not ? 'Include instead' : 'Exclude instead'} onclick={() => { p.flip!(); app.changed() }}>{p.not ? 'Not ' : ''}{p.text}</button>{:else}<span class="fixed">{p.text}</span>{/if}
    <button class="rm" aria-label="Remove {p.text}" onclick={e => { const it = e.currentTarget; p.drop(); app.changed(); onwards(it) }}><Icon name="close" /></button>
  </span>
{/each}
