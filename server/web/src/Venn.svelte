<script module lang="ts">
  /** One circle. Without `more` it is switched off, or not counted yet. */
  export type Circle = { name: string; off: boolean; alone?: number; more?: number }
</script>
<script lang="ts">
  import { num } from './lib/format'
  import { areas } from './lib/weigh'
  /** Two or three parts of a filter, or of a group in it, as circles with how many are in each area. What fits is coloured: what all of them share, everything in any of them, or what is outside.
   *  The circles are always as large: it is a drawing, and the numbers say how much. `fits` is only for a group that is turned around, and says how many it lets through. */
  let { of, now, any = false, not = false, fits, group = false }: { of: Circle[]; now: number; any?: boolean; not?: boolean; fits?: number; group?: boolean } = $props()
  const id = $props.id(), three = $derived(of.length === 3), ready = $derived(of.every(p => p.off || p.alone != null))
  const found = $derived(ready ? areas(of.map(p => ({ alone: p.alone ?? 0, more: p.more })), now) : {})
  // Two that share nothing stand apart. Three always overlap, as each pair of them can still share some.
  const apart = $derived(found['01'] === 0 && !three)
  const at = $derived(three ? [[90, 56], [150, 56], [120, 106]] : apart ? [[62, 60], [178, 60]] : [[86, 60], [154, 60]]), r = $derived(three ? 52 : apart ? 47 : 57)
  // Where a number stands, by the circles its area is in.
  const spots = $derived<Record<string, [number, number]>>(three ? { 0: [66, 46], 1: [174, 46], 2: [120, 138], '01': [120, 36], '02': [87, 89], 12: [153, 89], '012': [120, 72] } : { 0: [apart ? 62 : 56, 60], 1: [apart ? 178 : 184, 60], '01': [120, 60] })
  const on = $derived(of.map((p, i) => (p.off ? -1 : i)).filter(i => i >= 0)), all = $derived(on.join(''))
  // What all of them share is in the middle of those that count, also when a third one doesn't.
  const spot = (k: string) => (k === all && on.length < 3 ? [0, 1].map(d => on.reduce((n, i) => n + at[i][d], 0) / on.length) : spots[k])
  // Between two that stand apart there is no area to colour, only the outside.
  const lit = (k: string) => (apart && k === all ? not : (any || k === all) !== not)
  /** Neither in one of the circles nor left out by them. */
  const outside = $derived(not && fits != null && ready && on.length ? Math.max(0, fits - Object.entries(found).reduce((n, [k, m]) => n + (lit(k) ? m : 0), 0)) : null)
  const short = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }), say = (n: number) => (n < 10_000 ? num(n) : short.format(n))
  const words = $derived([...Object.entries(found).map(([k, n]) => `${k === all && k.length > 1 ? (k.length === 2 ? 'both' : 'all three') : [...k].map(i => of[+i].name).join(' and ') + (on.length > 1 ? ' only' : '')}: ${num(n)}`), ...(outside == null ? [] : [`none of them: ${num(outside)}`])].join('; '))
  /** The line a name stands on, along the outside of its circle: over the first two, under the third. */
  function rim(i: number) {
    const [x, y] = at[i], low = i === 2, far = r + (low ? 15 : 5), mid = low ? 90 : i ? -40 : -140, p = (deg: number) => { const a = (deg * Math.PI) / 180; return `${(x + far * Math.cos(a)).toFixed(1)} ${(y + far * Math.sin(a)).toFixed(1)}` }
    return `M${p(low ? mid + 88 : mid - 88)}A${far} ${far} 0 0 ${low ? 0 : 1} ${p(low ? mid - 88 : mid + 88)}`
  }
  const fit = (s: string) => { const c = [...s.replace(/^\((.*)\)$/, '$1')]; return c.length > 25 ? c.slice(0, 24).join('').trimEnd() + '…' : c.join('') }
</script>
{#snippet shape(fill: string)}
  {#if any}{#each on as i (i)}<circle cx={at[i][0]} cy={at[i][1]} {r} {fill} />{/each}
  {:else if on.length}<g clip-path="url(#{id}-{on[0]})"><g clip-path={on.length === 3 ? `url(#${id}-${on[1]})` : undefined}><circle cx={at[on.at(-1)!][0]} cy={at[on.at(-1)!][1]} {r} {fill} /></g></g>{/if}
{/snippet}
<svg class="venn" class:small={group} viewBox={three ? '0 -16 240 198' : '0 -16 240 138'} role="img" aria-label="{group ? 'The parts of the group' : 'How the parts overlap'}. {words}">
  <defs>{#each at as [x, y], i (i)}<clipPath id="{id}-{i}"><circle cx={x} cy={y} {r} /></clipPath><path id="{id}-rim{i}" d={rim(i)} />{/each}
    {#if not}<mask id="{id}-out" maskUnits="userSpaceOnUse" x="0" y="-16" width="240" height="198"><rect x="0" y="-16" width="240" height="198" fill="#fff" />{@render shape('#000')}</mask>{/if}</defs>
  {#if not && on.length}<rect class="core" x="1" y="-15" width="238" height={three ? 196 : 136} rx="12" mask="url(#{id}-out)" />{/if}
  {#each at as [x, y], i (i)}<circle class="ring" class:off={of[i].off} class:over={not} cx={x} cy={y} {r} />{/each}
  {#if !not}<g class="core">{@render shape('inherit')}</g>{/if}
  {#if any && !not}{#each on as i (i)}<circle class="edge" cx={at[i][0]} cy={at[i][1]} {r} />{/each}{/if}
  {#each of as p, i (i)}<text class="name word" class:away={p.off} class:lit={not && on.length > 0}><title>{p.name}</title><textPath href="#{id}-rim{i}" startOffset="50%">{fit(p.name)}</textPath></text>{/each}
  {#each Object.entries(found) as [k, n] (k)}<text class="n1" class:main={k === all} class:lit={lit(k)} class:zero={!n && !lit(k)} x={spot(k)[0]} y={spot(k)[1]}>{say(n)}</text>{/each}
  {#if outside != null}<text class="n1 lit" x="232" y={three ? 164 : 110} style:text-anchor="end">{say(outside)}</text>{/if}
</svg>
<style>
  /* The panel's rule for icons would make it as small as one. */
  svg.venn { display: block; width: 100% !important; height: auto !important; max-width: 340px; margin: 6px auto 10px; fill: none; stroke: none; }
  svg.venn.small { max-width: 230px; margin: 0 auto 6px 0; }
  .ring { fill: var(--dim); fill-opacity: .16; stroke: var(--dim); stroke-width: 1.5; } .ring.off { fill: none; stroke-dasharray: 3 4; opacity: .6; } .ring.over { fill: none; }
  .core { fill: var(--accent); } .edge { fill: none; stroke: var(--on); stroke-opacity: .45; stroke-width: 1.5; }
  text { stroke: none; fill: var(--ink); text-anchor: middle; }
  .n1 { font-size: 13px; font-weight: 600; dominant-baseline: central; } .zero { fill: var(--dim); } .main { font-weight: 750; }
  .name { font-size: 12px; font-weight: 600; } .away { fill: var(--dim); } .lit { fill: var(--on); }
</style>
