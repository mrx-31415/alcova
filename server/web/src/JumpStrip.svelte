<script lang="ts">
  import { num } from './lib/format'
  import { called, marks, within, type Place } from './lib/places'
  /** A handle at the edge of a long list: a thin bar shows how far down one is while scrolling. Dragging it says where that is, and goes there. */
  let { total, at, places, sort, wanted, go }: { total: number; /** The number of the first one in sight, from 0 */ at: number; places: Place[]; sort: string; /** It is about to be used */ wanted: () => void; go: (i: number) => void } = $props()
  let line = $state<HTMLElement>(), high = $state(1), seen = $state(false), drag = $state<number | null>(null), hide = 0, soon = 0, grip = 0, aside = $state(false)
  const mouse = matchMedia('(hover:hover)')
  const now = $derived(drag ?? at), part = $derived(within(places, now)), years = $derived(marks(places, total, high, sort))
  const share = $derived(Math.min(1, now / Math.max(1, total - 1)))
  // A Mac's scrollbar lies over the page for a while after scrolling, and takes the mouse from whatever is under it.
  function show() { seen = true; aside = mouse.matches && innerWidth === document.documentElement.clientWidth; wanted(); clearTimeout(hide); hide = window.setTimeout(() => { if (drag == null) seen = false }, 2200) }
  $effect(() => { const f = () => { if (drag != null || scrollY > 200) show(); else seen = false }; addEventListener('scroll', f, { passive: true }); return () => { removeEventListener('scroll', f); clearTimeout(hide); clearTimeout(soon) } })
  const here = (y: number) => { const r = line!.getBoundingClientRect(); return Math.round(Math.max(0, Math.min(1, (y - grip - r.top) / r.height)) * (total - 1)) }
  /** Goes there once the finger rests, so that a long way isn't loaded piece by piece. */
  function to(i: number, wait: number) { drag = i; clearTimeout(soon); soon = window.setTimeout(() => go(i), wait) }
  function down(e: PointerEvent) { if (e.button) return; e.preventDefault(); const b = e.currentTarget as HTMLElement, r = b.getBoundingClientRect(); b.setPointerCapture(e.pointerId); grip = e.clientY - (r.top + r.height / 2); drag = at; show() }
  function move(e: PointerEvent) { if (drag == null) return; const i = here(e.clientY); if (i !== drag) to(i, 220) }
  function up(e: PointerEvent) { if (drag == null) return; const i = drag; clearTimeout(soon); if (e.type === 'pointerup' && i !== at) go(i); drag = null; show() }
  function key(e: KeyboardEvent) {
    const step = Math.max(1, Math.round(total / 20)), k = places.length ? places.indexOf(part!) : -1
    const next = e.key === 'ArrowDown' ? (places.length ? places[k + 1]?.first : at + step) : e.key === 'ArrowUp' ? (places.length ? (at > (part?.first ?? 0) ? part!.first : places[k - 1]?.first) : at - step) : e.key === 'Home' ? 0 : e.key === 'End' ? total - 1 : null
    if (next === null) return
    e.preventDefault(); e.stopPropagation(); show()
    if (next !== undefined) go(Math.max(0, Math.min(total - 1, next)))
  }
</script>
<div class="jumps" class:seen={seen || drag != null} class:drag={drag != null} class:aside bind:this={line} bind:clientHeight={high}>
  {#if drag != null}{#each years as y (y.at)}<span class="year" style:top="{100 * y.at}%" aria-hidden="true">{y.text}</span>{/each}{/if}
  <div class="puller" style:top="{100 * share}%" role="slider" tabindex="0" aria-label="Place in the list" aria-orientation="vertical" aria-valuemin={1} aria-valuemax={total} aria-valuenow={now + 1} aria-valuetext="{part ? called(part.name, sort) + ', ' : ''}{num(now + 1)} of {num(total)}"
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onkeydown={key} onfocus={show}>
    <i aria-hidden="true"></i><span class="where" aria-hidden="true">{#if part}<b>{called(part.name, sort)}</b>{/if}{num(now + 1)} of {num(total)}</span>
  </div>
</div>
<style>
  .jumps { position: fixed; z-index: 19; top: calc(110px + env(safe-area-inset-top)); bottom: calc(130px + env(safe-area-inset-bottom)); right: env(safe-area-inset-right); width: 0; opacity: 0; transition: opacity .25s; pointer-events: none; }
  .jumps.seen, .jumps:focus-within:has(:focus-visible) { opacity: 1; }
  .jumps.aside { right: calc(16px + env(safe-area-inset-right)); }
  .puller { position: absolute; right: 0; translate: 0 -50%; display: grid; place-items: center end; width: 44px; height: 56px; padding-right: 4px; cursor: grab; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  .seen .puller, .puller:focus-visible { pointer-events: auto; }
  .puller i { width: 6px; height: 44px; border-radius: 3px; background: var(--accent); box-shadow: 0 0 0 1px #0006; transition: width .15s; }
  .drag .puller { cursor: grabbing; } .drag .puller i, .puller:hover i { width: 10px; }
  .puller:focus-visible { outline: none; } .puller:focus-visible i { outline: 2px solid var(--ink); outline-offset: 2px; }
  .where { position: absolute; right: 64px; display: none; width: max-content; justify-items: end; padding: 7px 12px; border-radius: calc(12px * var(--rs)); background: var(--glass); backdrop-filter: blur(var(--blur)) saturate(1.5); box-shadow: inset 0 0 0 1px var(--line), 0 6px 20px #0007; color: var(--ink); font-size: 13px; font-variant-numeric: tabular-nums; white-space: nowrap; pointer-events: none; }
  .where b { font-size: 15px; font-weight: 650; }
  /* Only when it is used, and clear of the finger: while reading, the bar alone is enough. */
  .drag .where, .puller:focus-visible .where { display: grid; }
  .year { position: absolute; right: 18px; translate: 0 -50%; padding: 1px 6px; border-radius: 6px; background: color-mix(in srgb, var(--bg2) 85%, #0000); color: var(--ink); font-size: 12px; font-variant-numeric: tabular-nums; }
</style>
