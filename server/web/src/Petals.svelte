<script lang="ts">
  import { num } from './lib/format'
  import { against, petals } from './lib/weigh'
  import type { Circle } from './Venn.svelte'
  /** Four parts or more as circles around what all of them share. Every area between them would be too many to tell apart, so each circle says how many fit that part alone, and the middle what they share.
   *  When nothing fits, the part that keeps the most away stands apart from the others, and the middle is what those share. */
  let { of, now }: { of: Circle[]; now: number } = $props()
  const id = $props.id(), r = 46, ready = $derived(of.every(p => p.off || p.alone != null)), on = $derived(of.filter(p => !p.off))
  const it = $derived(ready && !now ? against(on.map(p => ({ part: p, alone: p.alone!, more: p.more })), now) : null)
  // Without anything in the others either, no single part is the cause, and none stands apart.
  const one = $derived(it && on.length > 2 && it.rest.alone > 0 ? it.one.part : null), rest = $derived(of.filter(p => p !== one)), shared = $derived(one ? it!.rest.alone : now)
  // Less than half a circle, as a longer line would be drawn the other way around.
  const at = $derived([...(one ? [{ x: 60, y: 102, turn: (-130 * Math.PI) / 180, free: 1.5 }] : []), ...petals(rest.length, one ? 214 : 160, 102, r, 30).map(p => ({ ...p, free: Math.min(1.5, p.free) }))]), all = $derived([...(one ? [one] : []), ...rest])
  const inner = $derived(rest.map((p, i) => (p.off ? -1 : i + (one ? 1 : 0))).filter(i => i >= 0))
  const short = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }), say = (n: number) => (n < 10_000 ? num(n) : short.format(n))
  const words = $derived(ready ? [...on.map(p => `${p.name}: ${num(p.alone!)}`), ...(one ? [`all but ${one.name}: ${num(shared)}`] : []), `all of them: ${num(now)}`].join('; ') : '')
  type Place = { x: number; y: number; turn: number; free: number }
  /** The line a name stands on, along the outside of its circle, turned so that it is never upside down. */
  function rim({ x, y, turn, free }: Place) {
    const low = Math.sin(turn) > 0.1, far = r + (low ? 14 : 5), p = (a: number) => `${(x + far * Math.cos(a)).toFixed(1)} ${(y + far * Math.sin(a)).toFixed(1)}`
    return `M${p(low ? turn + free : turn - free)}A${far} ${far} 0 0 ${low ? 0 : 1} ${p(low ? turn - free : turn + free)}`
  }
  const fit = (s: string, p: Place) => { const c = [...s.replace(/^\((.*)\)$/, '$1')], most = Math.min(25, Math.floor((2 * p.free * (r + 5)) / 6.4)); return c.length > most ? c.slice(0, most - 1).join('').trimEnd() + '…' : c.join('') }
  const spot = (i: number) => { const p = at[i], out = one && !i ? 0 : 23; return [p.x + out * Math.cos(p.turn), p.y + out * Math.sin(p.turn)] }
</script>
{#snippet middle(left: number[])}
  {#if left.length > 1}<g clip-path="url(#{id}-{left[0]})">{@render middle(left.slice(1))}</g>{:else}<circle cx={at[left[0]].x} cy={at[left[0]].y} {r} />{/if}
{/snippet}
<svg class="petals" viewBox="0 0 320 204" role="img" aria-label="How the parts overlap. {words}">
  <defs>{#each at as p, i (i)}<clipPath id="{id}-{i}"><circle cx={p.x} cy={p.y} {r} /></clipPath><path id="{id}-rim{i}" d={rim(p)} />{/each}</defs>
  {#each at as p, i (i)}<circle class="ring" class:off={all[i].off} class:one={one && !i} cx={p.x} cy={p.y} {r} />{/each}
  {#if ready && inner.length && shared}<g class="core" class:some={one}>{@render middle(inner)}</g>{/if}
  {#each all as p, i (i)}<text class="name word" class:away={p.off}><title>{p.name}</title><textPath href="#{id}-rim{i}" startOffset="50%">{fit(p.name, at[i])}</textPath></text>
    {#if ready && !p.off && (inner.length > 1 || one)}<text class="n1" class:zero={!p.alone} x={spot(i)[0]} y={spot(i)[1]}>{say(p.alone!)}</text>{/if}{/each}
  {#if ready && inner.length}{@const alone = inner.length === 1 ? at[inner[0]] : { x: one ? 214 : 160, y: 102 }}<text class="n1 main" class:lit={!one && shared} class:zero={!shared} x={alone.x} y={alone.y}>{say(shared)}</text>{/if}
  {#if one}<text class="n1 zero none" x="118" y="102">0</text>{/if}
</svg>
<p class="hint2">{one ? 'Each circle says how many fit it alone, and the middle what the others share. The one that stands apart has none of those.' : 'Each circle says how many fit it alone, and the middle how many fit them all.'}</p>
<style>
  /* The panel's rule for icons would make it as small as one. */
  svg.petals { display: block; width: 100% !important; height: auto !important; max-width: 400px; margin: 6px auto 4px; fill: none; stroke: none; }
  .ring { fill: var(--dim); fill-opacity: .13; stroke: var(--dim); stroke-width: 1.5; } .ring.off { fill: none; stroke-dasharray: 3 4; opacity: .6; }
  .core { fill: var(--accent); } .core.some { fill: var(--dim); fill-opacity: .35; }
  text { stroke: none; fill: var(--ink); text-anchor: middle; }
  .n1 { font-size: 12px; font-weight: 550; dominant-baseline: central; } .main { font-size: 15px; font-weight: 750; } .zero { fill: var(--dim); } .lit { fill: var(--on); }
  .name { font-size: 12px; font-weight: 600; } .away { fill: var(--dim); }
  .hint2 { min-height: 4.5em; margin: 0 0 8px; }
</style>
