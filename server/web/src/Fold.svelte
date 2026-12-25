<script lang="ts">
  import type { Snippet } from 'svelte'
  import { fold, isOpen } from './lib/folds.svelte'
  import { num } from './lib/format'
  /** A part of the filter panel that is one line until it is opened. How much is chosen in it shows either way. */
  let { name, n = 0, children }: { name: string; /** How much is chosen in it */ n?: number; children: Snippet } = $props()
</script>
<details class="whobox" open={isOpen(name)} ontoggle={e => fold(name, e.currentTarget.open)}>
  <summary><h4>{name}</h4>{#if n}<small aria-label="{num(n)} chosen">{num(n)}</small>{/if}</summary>
  {@render children()}
</details>
<style>
  details { margin-block: 0; }
  summary h4 { margin: 0 !important; }
  small { margin-left: 8px; min-width: 20px; padding: 1px 6px; border-radius: 10px; background: var(--accent); color: var(--on); text-align: center; font-size: 12px; font-weight: 700; font-variant-numeric: tabular-nums; }
  summary::after { flex: none; }
</style>
