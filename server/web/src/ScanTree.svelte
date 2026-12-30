<script lang="ts">
  import { untrack } from 'svelte'
  import type { Schemas } from './lib/api'
  import { grow, type Limb } from './lib/tree'
  /** The folders a look goes through, as a tree that grows with what is found in them. */
  let { trees, below }: { trees: Schemas['ScanTree'][]; /** Room kept free under it, in pixels */ below: number } = $props()
  let w = $state(0), h = $state(0), limbs = $state.raw<Limb[]>([])
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  const wanted = $derived(w && h ? grow(trees, w, h, below) : [])
  // Each limb moves to its place, and a new one grows out of the one it is on.
  $effect(() => {
    const to = wanted
    let frame = 0, last = performance.now()
    const step = (t: number) => {
      const was = new Map(limbs.map(l => [l.key, l])), near = still ? 1 : 1 - Math.exp(-(t - last) / 190); last = t
      let moves = false
      const next: Limb[] = [], placed = new Map<string, Limb>()
      for (const l of to) {
        const on = placed.get(l.on), old = was.get(l.key) ?? { ...l, x: on?.x ?? l.x1, y: on?.y ?? l.y1, thick: 0, leaf: 0 }
        const go = (a: number, b: number) => { const d = b - a; if (Math.abs(d) < .15) return b; moves = true; return a + d * near }
        const now = { ...l, x: go(old.x, l.x), y: go(old.y, l.y), thick: go(old.thick, l.thick), leaf: go(old.leaf, l.leaf), x1: on?.x ?? l.x1, y1: on?.y ?? l.y1 }
        now.near = Math.hypot(l.x - now.x, l.y - now.y) < 24
        placed.set(l.key, now); next.push(now)
      }
      limbs = next
      if (moves) frame = requestAnimationFrame(step)
    }
    untrack(() => step(performance.now()))
    return () => cancelAnimationFrame(frame)
  })
  // It leaves the limb below in that one's direction, and bends to its own place.
  const line = (l: Limb) => { const d = Math.hypot(l.x - l.x1, l.y - l.y1) * .45; return `M${l.x1} ${l.y1}C${l.x1 + Math.sin(l.from) * d} ${l.y1 - Math.cos(l.from) * d} ${l.x - Math.sin(l.to) * d * .6} ${l.y + Math.cos(l.to) * d * .6} ${l.x} ${l.y}` }
</script>
<div class="tree4" bind:clientWidth={w} bind:clientHeight={h}>
  <svg viewBox="0 0 {w || 1} {h || 1}">
    {#each limbs as l (l.key)}<path d={line(l)} stroke-width={l.thick} class:reads={l.reading} class:bare={l.bare} class:bad={l.bad} />{/each}
    {#each limbs as l (l.key)}{#if l.leaf > .3}<circle cx={l.x} cy={l.y} r={l.leaf} class:reads={l.reading} />{:else if l.bad}<path class="bad x4" d="M{l.x - 4} {l.y - 4}l8 8m0-8l-8 8" />{/if}{/each}
    {#each limbs as l (l.key)}{#if l.label && l.near}<text x={l.x} y={l.y - l.leaf - 6} text-anchor="middle">{l.label}</text>{/if}{/each}
  </svg>
</div>
<style>
  .tree4 { position: absolute; inset: 0; background: radial-gradient(circle at 50% 62%, color-mix(in srgb, var(--accent) 13%, var(--bg2)), var(--bg2) 72%); }
  svg { width: 100%; height: 100%; display: block; }
  path { fill: none; stroke: color-mix(in srgb, var(--accent) 58%, var(--bg2)); stroke-linecap: round; transition: stroke .5s; }
  circle { stroke: none; fill: color-mix(in srgb, var(--accent) 86%, var(--bg2)); transition: fill .5s; }
  path.reads { stroke: var(--accent); } circle.reads { fill: var(--accent); filter: drop-shadow(0 0 5px var(--accent)); }
  path.bare { stroke: var(--line); } path.bad { stroke: var(--bad); stroke-dasharray: 3 5; } .x4 { stroke-width: 2; stroke-dasharray: none !important; }
  text { fill: var(--ink); font-size: 11.5px; font-weight: 640; paint-order: stroke; stroke: var(--bg2); stroke-width: 3.5px; stroke-linejoin: round; animation: named .4s both; } @keyframes named { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { text { animation: none; } }
  :global([data-sfw][data-words]) text { filter: blur(.5em); }
</style>
