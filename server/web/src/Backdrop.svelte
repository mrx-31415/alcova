<script lang="ts">
  /** What is drawn behind the page, or a small piece of it for the chooser. */
  import { untrack } from 'svelte'
  import { MediaQuery } from 'svelte/reactivity'
  import { innerHeight, innerWidth } from 'svelte/reactivity/window'
  import { DRAWN, FIELD, specks, stars } from './lib/backdrop'
  import { PAINTED, file } from './lib/paintings'
  import { full, type Tune } from './lib/tune'
  import { pace, paint, strip } from './lib/lights'
  import { scene, shift, view } from './lib/planes'
  import type { Fade } from './lib/pieces'
  let { kind, tune, small = false }: { kind: string; tune?: Tune; small?: boolean } = $props()
  const id = $props.id(), less = new MediaQuery('prefers-reduced-motion:reduce')
  const shapes = $derived(DRAWN[kind]?.() ?? []), dots = $derived(kind === 'stars' ? stars() : null), deep = $derived(scene(kind, tune)), set = $derived(full(kind, tune)), far = $derived(set.movement / 100)
  const painting = $derived(PAINTED.includes(kind)), at = (layer: string, mode: 'dark' | 'light') => `url(${file(kind, layer, mode)})`
  // Its own size: that of the window changes on a phone when the bars of the browser slide away.
  let wide = $state(0), high = $state(0)
  const seen = $derived(small || !deep ? { x: 0, y: 0, ...FIELD } : view(deep.focus, wide || (innerWidth.current ?? FIELD.w), high || (innerHeight.current ?? FIELD.h)))
  const moves = $derived(!small && !!deep && far > 0 && !less.current && !document.documentElement.classList.contains('tv'))
  let drawings = $state<(HTMLElement | SVGSVGElement)[]>([]), held = $state(false)
  const light = $derived(deep?.planes.find(p => p.light)?.light), lit = $derived(moves && !!light), alive = $derived(moves && !!deep?.planes.some(p => p.light || p.flickers || p.sparks))
  let sky = $state<HTMLCanvasElement>(), clock = 8, painted = $state(0)
  let host = $state<HTMLElement>()
  // There are some seventy small ones in the chooser, with thousands of shapes: each is made when it comes near the screen.
  // Not by content-visibility, with which Firefox lays them all out again for each place that is asked.
  let near = $state(false)
  $effect(() => {
    if (!small || near || !host) return
    const seen = new IntersectionObserver(all => { if (all.some(e => e.isIntersecting)) near = true }, { rootMargin: '300px' }); seen.observe(host)
    return () => seen.disconnect()
  })
  /** Calls again and again, no sooner than after so many ms, and less often where drawing takes long. Where even that is too much the page is marked as slow, and what moves by itself stops. */
  function beat(least: number, draw: (by: number) => void) {
    let before = performance.now(), cost = 16, fresh = false, late = 0, frame = requestAnimationFrame(function step(now) {
      frame = requestAnimationFrame(step)
      if (fresh) { const took = now - before; cost += (Math.min(400, took) - cost) * 0.2; fresh = false; late = took > 70 ? late + 1 : 0; if (late === 6) document.documentElement.classList.add('slow') }
      if (now - before < Math.max(least, pace(cost))) return
      const by = Math.min(250 + least, now - before); before = now; fresh = true; draw(by)
    })
    return () => cancelAnimationFrame(frame)
  }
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
    const s = seen, day = document.documentElement.dataset.mode === 'light', w = Math.round(s.w * (small ? 0.12 : 0.2)), h = Math.round(s.h * (small ? 0.12 : 0.2))
    if (sky.width !== w) sky.width = w
    if (sky.height !== h) sky.height = h
    paint(g, l, brush, s, clock, day)
    if (!lit || held) return
    // Twenty-odd times a second is enough for something this soft.
    return beat(40, by => { clock += (by / 1000) * untrack(() => far); paint(g, l, brush, s, clock, day) })
  })
  // Glow and sparks are animations that stand still and are put a little further on each beat. Left to run they are drawn sixty times a second, with all the glass over them, which kept a whole core of a computer without a graphics card busy.
  const steps = $derived(!deep || light ? 0 : deep.planes.some(p => p.sparks) ? 100 : deep.planes.some(p => p.flickers === 'fire') ? 125 : 300)
  $effect(() => {
    void kind; if (!alive || !steps || held || !host) return
    let on = host.getAnimations({ subtree: true })
    return beat(steps, by => { if (!on.length) on = host!.getAnimations({ subtree: true }); for (const a of on) a.currentTime = Number(a.currentTime ?? 0) + by })
  })
  // A video has the attention and the graphics card. Previews loop, and don't count.
  $effect(() => {
    if (!alive) return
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
<div class="behind" class:small class:deep class:moves class:painted={painting} class:held class:mirrored={deep && set.mirrored} style:--much={deep && set.strength !== 100 ? set.strength / 100 : null} data-kind={kind} aria-hidden="true" bind:this={host} bind:clientWidth={wide} bind:clientHeight={high}>
  {#if small && !near}{:else if small && painting}<i class="whole" style:--dark={at('small', 'dark')} style:--light={at('small', 'light')}></i>
  {:else if deep}{#each deep.planes as p, i (`${kind} ${i}`)}{#if p.light}<div class="plane" bind:this={drawings[i]}><canvas bind:this={sky}></canvas></div>
  {:else if p.picture && p.box}<div class="plane" bind:this={drawings[i]}><i class={p.flickers && `flickers ${p.flickers}`} style:--dark={at(p.picture, 'dark')} style:--light={at(p.picture, 'light')} style:left="{((p.box[0] - seen.x) / seen.w) * 100}%" style:top="{((p.box[1] - seen.y) / seen.h) * 100}%" style:width="{(p.box[2] / seen.w) * 100}%" style:height="{(p.box[3] / seen.h) * 100}%"></i></div>
  {:else if p.sparks}<div class="plane sparks {p.sparks}" bind:this={drawings[i]}>{#each specks(p.sparks, 24) as s, j (j)}<b style:left="{((s.x - seen.x) / seen.w) * 100}%" style:top="{((s.y - seen.y) / seen.h) * 100}%" style:--size="{s.size}px" style:--dx="{s.dx}px" style:--dy="{s.dy}px" style:--see={s.see} style:animation-duration="{s.takes}s" style:animation-delay="-{s.from}s"></b>{/each}</div>
  {:else}<svg class="plane" bind:this={drawings[i]} viewBox={`${seen.x} ${seen.y} ${seen.w} ${seen.h}`} preserveAspectRatio="xMidYMid slice" style:transform-origin={p.about && `${((p.about[0] - seen.x) / seen.w) * 100}% ${((p.about[1] - seen.y) / seen.h) * 100}%`}>
    <g style:filter={p.soft ? `blur(${p.soft}px)` : null}>{#each p.pieces as s, j (j)}{@const name = `${id}-${i}-${j}`}{@const paint = (f: string | Fade | undefined, end: string) => (!f ? 'none' : typeof f === 'string' ? f : `url(#${name}${end})`)}
      <defs>{@render fade(s.fill, name + 'f')}{@render fade(s.stroke, name + 's')}</defs>
      <path class:sunk={s.sunk} fill-rule={s.holes ? 'evenodd' : null} d={s.d} style:fill={paint(s.fill, 'f')} style:stroke={paint(s.stroke, 's')} style:stroke-width={s.width} />{/each}</g>
  </svg>{/if}{/each}
  {:else if shapes.length || dots}<svg viewBox={small ? (kind === 'facets' || kind === 'stars' ? '150 150 620 330' : '500 0 1100 600') : `0 0 ${FIELD.w} ${FIELD.h}`} preserveAspectRatio="xMidYMid slice">
    {#each shapes as s, i (i)}<path d={s.d} style:fill={s.line ? 'none' : s.fill} style:stroke={s.line || kind === 'facets' ? s.fill : 'none'} style:stroke-width={s.line && (small ? s.line * 2 : s.line)} style:opacity={s.see} />{/each}
    {#if dots}{#each dots.lines as l (l.d)}<path class="ray" d={l.d} style:opacity={l.near} />{/each}{#each dots.dots as d, i (i)}<circle cx={d.x} cy={d.y} r={small ? d.r * 2 : d.r} />{/each}{/if}
  </svg>{/if}
</div>
