<script lang="ts">
  import type { Snippet } from 'svelte'
  /** Tabs over the parts of a page. What is under each is the page's own: it shows the part `at` names, with `tab-` and the key as its labelled-by. */
  export type Tab = { key: string; name: string; /** How many there are */ n?: number; /** Something waits there */ dot?: boolean; /** How far it is, from 0 to 1, while it works */ done?: number | null }
  let { tabs, at, go, label, more }: { tabs: Tab[]; at: string; go: (key: string) => void; label: string; more?: Snippet } = $props()
  let bar = $state<HTMLElement>()
  function keys(e: KeyboardEvent) {
    const i = tabs.findIndex(t => t.key === at), to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key]
    if (to == null) return
    e.preventDefault(); e.stopPropagation()
    const n = (to + tabs.length) % tabs.length
    go(tabs[n].key); bar?.querySelectorAll<HTMLElement>('[role=tab]')[n]?.focus()
  }
  // On a narrow screen the open one is never behind the edge.
  $effect(() => { const b = bar?.querySelector<HTMLElement>(`#tab-${at}`); if (b && bar && bar.scrollWidth > bar.clientWidth) bar.scrollTo({ left: b.offsetLeft - (bar.clientWidth - b.offsetWidth) / 2 }) })
</script>
<div class="tabs"><!-- svelte-ignore a11y_interactive_supports_focus --><div role="tablist" aria-label={label} bind:this={bar} onkeydown={keys}>
  {#each tabs as t (t.key)}<button role="tab" id="tab-{t.key}" aria-selected={t.key === at} aria-controls="part-{t.key}" tabindex={t.key === at ? 0 : -1} onclick={() => go(t.key)}>{t.name}{#if t.done != null}<small>{Math.round(100 * t.done)}%</small>{:else if t.n}<small>{t.n}</small>{/if}{#if t.dot && t.done == null}<i title="Something waits for you"></i>{/if}</button>{/each}
</div>{@render more?.()}</div>
<style>
  .tabs { display: flex; align-items: flex-end; gap: 12px; margin-top: 18px; border-bottom: 1px solid var(--line); }
  [role=tablist] { position: relative; display: flex; flex: 1; gap: 4px; min-width: 0; overflow-x: auto; scrollbar-width: none; }
  [role=tab] { position: relative; flex: none; display: flex; align-items: center; gap: 7px; min-height: 46px; padding: 0 14px; color: var(--dim); font-size: 16px; font-weight: 620; white-space: nowrap; }
  [role=tab]:hover { color: var(--ink); }
  [role=tab][aria-selected=true] { color: var(--ink); }
  [role=tab][aria-selected=true]::after { content: ''; position: absolute; right: 10px; bottom: 0; left: 10px; height: 3px; border-radius: 3px 3px 0 0; background: var(--accent); }
  [role=tab]:focus-visible { outline-offset: -3px; }
  small { color: var(--dim); font-size: 13.5px; font-weight: 550; font-variant-numeric: tabular-nums; }
  i { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  @media (max-width: 520px) { [role=tablist] { gap: 0; } [role=tab] { padding: 0 11px; font-size: 15.5px; } }
</style>
