<script lang="ts">
  import { byId, said, store } from './lib/tags.svelte'
  /** Finds a tag by typing, from those loaded: names and other names. */
  let { label, pick, not = [] }: { label: string; pick: (id: number) => void; not?: number[] } = $props()
  let typed = $state('')
  const hits = $derived.by(() => {
    const q = typed.trim().toLowerCase()
    if (!q) return []
    const all = (store.all?.tags ?? []).filter(t => !not.includes(t.id) && said(t, q))
    // The same name first, then those that start with it, then the most used.
    const rank = (n: string) => (n.toLowerCase() === q ? 0 : n.toLowerCase().startsWith(q) ? 1 : 2)
    return all.sort((a, b) => rank(a.name) - rank(b.name) || b.total - a.total).slice(0, 8)
  })
  const path = (id: number) => { const m = byId(), out: string[] = []; let t = m.get(id); const been = new Set([id]); while (t?.parents.length) { const p = Math.min(...t.parents); if (been.has(p)) break; been.add(p); t = m.get(p); if (t) out.unshift(t.name) } return out.join(' › ') }
</script>
<div class="tpick"><input type="text" aria-label={label} placeholder="Find a tag" autocomplete="off" bind:value={typed} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); if (hits[0]) { pick(hits[0].id); typed = '' } } }} />
  {#if typed.trim()}<div class="sug">{#each hits as h (h.id)}<button type="button" onclick={() => { pick(h.id); typed = '' }}>{h.name}{#if path(h.id)}<i>{path(h.id)}</i>{/if}</button>{:else}<small class="hint2">No tag has that name</small>{/each}</div>{/if}</div>
