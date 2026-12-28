<script lang="ts">
  /** What is drawn behind the page, or a small piece of it for the chooser. */
  import { untrack } from 'svelte'
  import { MediaQuery } from 'svelte/reactivity'
  import { innerHeight, innerWidth } from 'svelte/reactivity/window'
  import { DRAWN, FIELD, stars } from './lib/backdrop'
  import { full, type Tune } from './lib/tune'
  import { pace, paint, strip, type Light } from './lib/lights'
  import { scene, shift, view, type Fade } from './lib/planes'
  let { kind, tune, small = false }: { kind: string; tune?: Tune; small?: boolean } = $props()
  const id = $props.id(), less = new MediaQuery('prefers-reduced-motion:reduce')
  const shapes = $derived(DRAWN[kind]?.() ?? []), dots = $derived(kind === 'stars' ? stars() : null), deep = $derived(scene(kind, tune)), set = $derived(full(kind, tune)), far = $derived(set.movement / 100)
  const seen = $derived(small || !deep ? { x: 0, y: 0, ...FIELD } : view(deep.focus, innerWidth.current ?? FIELD.w, innerHeight.current ?? FIELD.h))
  const moves = $derived(!small && !!deep && far > 0 && !less.current && !document.documentElement.classList.contains('tv'))
  let drawings = $state<(HTMLElement | SVGSVGElement)[]>([]), wide = $state(0), high = $state(0), held = $state(false)
  /** The box of the lights: only as large as they need, as all of it is new in every picture. Its round top is the arch. */
  const opening = ({ inside: [x, half, top, low] }: Light) => {
    const w = wide || (innerWidth.current ?? FIELD.w), h = high || (innerHeight.current ?? FIELD.h), k = Math.max(w / seen.w, h / seen.h), r = half * k
    return `left:${((w - seen.w * k) / 2 + (x - half - seen.x) * k).toFixed(1)}px;top:${((h - seen.h * k) / 2 + (top - seen.y) * k).toFixed(1)}px;width:${(2 * r).toFixed(1)}px;height:${((low - top) * k).toFixed(1)}px;border-radius:${r.toFixed(1)}px ${r.toFixed(1)}px 0 0`
  }
  const light = $derived(deep?.planes.find(p => p.light)?.light), lit = $derived(moves && !!light)
  let sky = $state<HTMLCanvasElement>(), clock = 8, painted = $state(0)
  // The canvas has the colours of the theme, which can change under it.
  $effect(() => {
    if (!light) return
    const again = new MutationObserver(() => painted++), root = document.documentElement
    again.observe(root, { attributes: true, attributeFilter: ['data-theme', 'data-mode'] }); again.observe(document.head, { childList: true, subtree: true, characterData: true })
    return () => again.disconnect()
  })
  const look = $derived.by(() => {
    if (!light || !sky) return null
    void painted; const css = getComputedStyle(sky), [low, middle, high] = light.colours.map(c => css.getPropertyValue(c.slice(4, -1)))
    return strip(low, middle, high)
  })
  $effect(() => {
    const g = sky?.getContext('2d'), l = light, brush = look
    if (!sky || !g || !l || !brush) return
    const [x, half, top, low] = l.inside, s = { x: x - half, y: top, w: 2 * half, h: low - top }, w = Math.round(s.w * (small ? 0.12 : 0.2)), h = Math.round(s.h * (small ? 0.12 : 0.2))
    if (sky.width !== w) sky.width = w
    if (sky.height !== h) sky.height = h
    paint(g, l, brush, s, clock)
    if (!lit || held) return
    // Twenty-odd times a second is enough for something this soft, and less where even that is much.
    let before = performance.now(), cost = 16, fresh = false, frame = requestAnimationFrame(function step(now) {
      frame = requestAnimationFrame(step)
      if (fresh) { cost += (Math.min(400, now - before) - cost) * 0.2; fresh = false }
      if (now - before < pace(cost)) return
      clock += (Math.min(250, now - before) / 1000) * untrack(() => far); before = now; fresh = true; paint(g, l, brush, s, clock)
    })
    return () => cancelAnimationFrame(frame)
  })
  // A video has the attention and the graphics card. Previews loop, and don't count.
  $effect(() => {
    if (!lit) return
    const on = new Set<EventTarget>(), off = (e: Event) => { on.delete(e.currentTarget!); held = on.size > 0 }
    const play = ({ target: v }: Event) => { if (!(v instanceof HTMLVideoElement) || v.loop) return; on.add(v); held = true; for (const e of ['pause', 'emptied']) v.addEventListener(e, off, { once: true }) }
    document.addEventListener('play', play, true)
    return () => { document.removeEventListener('play', play, true); held = false }
  })
  $effect(() => {
    if (!moves || !deep) return
    const { planes } = deep, much = far, all = drawings.slice(0, planes.length)
    let now = shift(scrollY) * much, before = 0, frame = 0
    const put = () => planes.forEach((p, i) => { if (p.up || p.turn) all[i].style.transform = `translate3d(${((p.side ?? 0) * now).toFixed(2)}px,${(-p.up * now).toFixed(2)}px,0)` + (p.turn ? ` rotate(${(p.turn * now).toFixed(3)}deg)` : '') })
    // It follows the page softly, so that going to another one, which starts at the top, doesn't make it jump.
    const step = (time: number) => {
      const to = shift(scrollY) * much; now += (to - now) * (1 - Math.exp(-Math.min(50, time - before) / 90)); before = time
      if (Math.abs(to - now) < 0.0005) now = to
      put(); frame = now === to ? 0 : requestAnimationFrame(step)
    }
    const go = () => { if (!frame) { before = performance.now(); frame = requestAnimationFrame(step) } }
    put(); addEventListener('scroll', go, { passive: true })
    return () => { removeEventListener('scroll', go); cancelAnimationFrame(frame); all.forEach(s => { if (s) s.style.transform = '' }) }
  })
</script>
{#snippet fade(f: string | Fade | undefined, name: string)}{#if f && typeof f !== 'string'}
  {#snippet stops()}{#each f.stops as [at, colour, see], i (i)}<stop offset={at} style:stop-color={colour} style:stop-opacity={see === undefined ? null : `calc(var(--lit) * ${see.toFixed(2)})`} />{/each}{/snippet}
  {#if f.round}<radialGradient id={name} gradientUnits="userSpaceOnUse" cx={f.round[0]} cy={f.round[1]} r={f.round[2]}>{@render stops()}</radialGradient>
  {:else if f.line}<linearGradient id={name} gradientUnits={f.own ? 'objectBoundingBox' : 'userSpaceOnUse'} x1={f.line[0]} y1={f.line[1]} x2={f.line[2]} y2={f.line[3]}>{@render stops()}</linearGradient>{/if}
{/if}{/snippet}
<div class="behind" class:small class:deep class:moves class:mirrored={deep && set.mirrored} style:--much={deep && set.strength !== 100 ? set.strength / 100 : null} data-kind={kind} aria-hidden="true" bind:clientWidth={wide} bind:clientHeight={high}>
  {#if deep}{#each deep.planes as p, i (`${kind} ${i}`)}{#if p.light}<div class="plane" bind:this={drawings[i]}><div class="lights" style={opening(p.light)}><canvas bind:this={sky}></canvas></div></div>{:else}<svg class="plane" bind:this={drawings[i]} viewBox={`${seen.x} ${seen.y} ${seen.w} ${seen.h}`} preserveAspectRatio="xMidYMid slice" style:transform-origin={p.about && `${((p.about[0] - seen.x) / seen.w) * 100}% ${((p.about[1] - seen.y) / seen.h) * 100}%`}>
    {#each p.pieces as s, j (j)}{@const name = `${id}-${i}-${j}`}{@const paint = (f: string | Fade | undefined, end: string) => (!f ? 'none' : typeof f === 'string' ? f : `url(#${name}${end})`)}
      <defs>{@render fade(s.fill, name + 'f')}{@render fade(s.stroke, name + 's')}</defs>
      <path class:sunk={s.sunk} d={s.d} style:fill={paint(s.fill, 'f')} style:stroke={paint(s.stroke, 's')} style:stroke-width={s.width} />{/each}
  </svg>{/if}{/each}
  {:else if shapes.length || dots}<svg viewBox={small ? (kind === 'facets' || kind === 'stars' ? '150 150 620 330' : '500 0 1100 600') : `0 0 ${FIELD.w} ${FIELD.h}`} preserveAspectRatio="xMidYMid slice">
    {#each shapes as s, i (i)}<path d={s.d} style:fill={s.line ? 'none' : s.fill} style:stroke={s.line || kind === 'facets' ? s.fill : 'none'} style:stroke-width={s.line && (small ? s.line * 2 : s.line)} style:opacity={s.see} />{/each}
    {#if dots}{#each dots.lines as l (l.d)}<path class="ray" d={l.d} style:opacity={l.near} />{/each}{#each dots.dots as d, i (i)}<circle cx={d.x} cy={d.y} r={small ? d.r * 2 : d.r} />{/each}{/if}
  </svg>{/if}
</div>
