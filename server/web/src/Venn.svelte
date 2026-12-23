<script lang="ts">
  import { num } from './lib/format'
  import { areas } from './lib/weigh'
  /** Two or three parts of a filter as circles, with how many are in each area. The circles are always as large: it is a drawing, and the numbers say how much. */
  let { of, now }: { of: { name: string; off: boolean; alone?: number; more?: number }[]; now: number } = $props()
  const id = $props.id(), three = $derived(of.length === 3), ready = $derived(of.every(p => p.off || p.alone != null))
  const at = $derived(three ? [[90, 56], [150, 56], [120, 106]] : [[86, 60], [154, 60]]), r = $derived(three ? 52 : 57)
  // Where a number stands, by the circles its area is in.
  const spots = $derived<Record<string, [number, number]>>(three ? { 0: [66, 46], 1: [174, 46], 2: [120, 138], '01': [120, 36], '02': [87, 89], 12: [153, 89], '012': [120, 72] } : { 0: [56, 60], 1: [184, 60], '01': [120, 60] })
  const found = $derived(ready ? areas(of.map(p => ({ alone: p.alone ?? 0, more: p.more })), now) : {})
  const on = $derived(of.map((p, i) => (p.off ? -1 : i)).filter(i => i >= 0)), all = $derived(on.join(''))
  // What all of them share is in the middle of those that count, also when a third one doesn't.
  const spot = (k: string) => (k === all && on.length < 3 ? [0, 1].map(d => on.reduce((n, i) => n + at[i][d], 0) / on.length) : spots[k])
  const short = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }), say = (n: number) => (n < 10_000 ? num(n) : short.format(n))
  const words = $derived(Object.entries(found).map(([k, n]) => `${k === all && k.length > 1 ? (k.length === 2 ? 'both' : 'all three') : [...k].map(i => of[+i].name).join(' and ') + (on.length > 1 ? ' only' : '')}: ${num(n)}`).join('; '))
</script>
<div class="venn" class:three>
  <div class="names">{#each of.slice(0, 2) as p, i (i)}<span class="word" class:off={p.off} title={p.name}>{p.name}</span>{/each}</div>
  <svg viewBox="0 0 240 {three ? 162 : 120}" role="img" aria-label="How the parts overlap. {words}">
    <defs>{#each at as [x, y], i (i)}<clipPath id="{id}-{i}"><circle cx={x} cy={y} {r} /></clipPath>{/each}</defs>
    {#each at as [x, y], i (i)}<circle class="ring" class:off={of[i].off} cx={x} cy={y} {r} />{/each}
    {#if on.length > 1}<g clip-path="url(#{id}-{on[0]})"><g clip-path={on.length === 3 ? `url(#${id}-${on[1]})` : undefined}><circle class="core" cx={at[on.at(-1)!][0]} cy={at[on.at(-1)!][1]} {r} /></g></g>{/if}
    {#each Object.entries(found) as [k, n] (k)}<text class:main={k === all} class:zero={!n} x={spot(k)[0]} y={spot(k)[1]}>{say(n)}</text>{/each}
  </svg>
  {#if three}<div class="names last"><span class="word" class:off={of[2].off} title={of[2].name}>{of[2].name}</span></div>{/if}
</div>
<style>
  .venn { max-width: 340px; margin: 8px auto 10px; }
  .names { display: flex; justify-content: space-between; align-items: end; gap: 12px; font-size: 13px; font-weight: 600; line-height: 1.3; }
  .names span { min-width: 0; max-width: 50%; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; } .names span:nth-child(2) { text-align: right; }
  .last { justify-content: center; } .last span { max-width: 80%; } .names .off { color: var(--dim); text-decoration: line-through; }
  /* The panel's rule for icons would make it as small as one. */
  .venn svg { display: block; width: 100% !important; height: auto !important; margin: 2px 0; fill: none; stroke: none; }
  .ring { fill: var(--dim); fill-opacity: .16; stroke: var(--dim); stroke-width: 1.5; } .ring.off { fill: none; stroke-dasharray: 3 4; opacity: .6; }
  .core { fill: var(--accent); }
  text { stroke: none; fill: var(--ink); font-size: 13px; font-weight: 600; text-anchor: middle; dominant-baseline: central; } .zero { fill: var(--dim); } .main { fill: var(--on); font-weight: 750; }
</style>
