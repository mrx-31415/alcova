<script lang="ts">
  import { untrack } from 'svelte'
  import { television } from './lib/arrows'
  import { clock, place } from './lib/format'
  import { jumping } from './lib/jump'
  import { play } from './lib/stream'
  import Icon from './Icon.svelte'
  /** When a moment starts and ends, set on the picture itself: the wheel of the player for near, and a line for far. Both move the one that is chosen. */
  let { scene, length = null, start = $bindable(), end = $bindable() }: { scene: number; length?: number | null; start: number; end: number | null } = $props()
  type Which = 'Start' | 'End'
  let which = $state<Which>('Start'), v = $state<HTMLVideoElement>(), failed = $state(''), still = $state(true), found = $state(0)
  /** Where a finger is now. The moment only changes once it is let go. */
  let drag = $state<number | null>(null)
  const most = $derived(length || found || 0)
  const fit = (t: number) => Math.round(Math.min(Math.max(0, t), most || Infinity) * 10) / 10
  const now = $derived(which === 'End' && end != null ? end : start), at = $derived(drag ?? now)
  const from = $derived(which === 'Start' ? at : start), to = $derived(end == null ? null : which === 'End' ? at : end)
  const pct = (t: number) => (most ? Math.min(100, (100 * t) / most) : 0)

  // Jumps while one is still being made wait, and only the last of them is made: holding a key doesn't queue them up.
  // The video stays still at the new place, which is quicker to show than playing from it.
  let next: number | null = null
  function show(t: number) {
    if (!v || v.readyState === 0) return
    if (!v.paused) v.pause()
    if (v.seeking) { next = t; return }
    v.currentTime = t
  }
  const caught = () => { if (next != null && v) { const t = next; next = null; v.currentTime = t } }
  function set(w: Which, t: number) {
    which = w
    if (w === 'End') end = fit(Math.max(t, start + 0.1))
    else {
      const long = end == null ? 0 : end - start
      start = fit(t)
      // Past its end the whole moment moves along, as long as it was.
      if (end != null && end <= start) { end = fit(start + long); if (end <= start) start = fit(end - 0.1) }
    }
    show(w === 'End' ? end! : start)
  }
  function choose(w: Which) { if (w === which) return; which = w; show(w === 'End' && end != null ? end : start) }
  function endless() { end = null; which = 'Start'; show(start) }
  function toggle() {
    if (!v) return
    if (!v.paused) return v.pause()
    // From the end itself there is nothing to see, so it plays up to it.
    if (which === 'End' && end != null && Math.abs(v.currentTime - end) < 0.15) v.currentTime = Math.max(start, end - 3)
    jumps?.hint(false)
    v.play().catch(() => {})
  }
  const hold = () => show(now)

  let jumps: ReturnType<typeof jumping> | null = null
  function stage(box: HTMLElement) {
    const el = box.querySelector('video')!
    el.muted = true
    const stop = play(el, scene, why => (failed = why), () => {})
    el.addEventListener('loadedmetadata', () => { if (isFinite(el.duration)) found = el.duration; el.currentTime = now; el.play().catch(() => {}) }, { once: true })
    // Round and round between the start and the end, or the first few seconds when there is no end.
    const round = () => { if (el.paused) return; const last = end ?? start + 8; if (el.currentTime > last || el.currentTime < start - 1) el.currentTime = start }
    el.addEventListener('timeupdate', round)
    jumps = untrack(() => jumping({ box, video: el, len: () => most, moment: true, from: () => now, forget: hold, aim: t => (drag = t), go: t => set(which, t),
      frame: (at, exact, near) => `/api/v1/scenes/${scene}/frame?at=${at}${exact ? '&exact=true' : near ? '&near=true' : ''}` }))
    // From the start, also while the preview plays by itself. A remote can't turn it.
    if (!television()) jumps.hint(true)
    return { destroy() { el.removeEventListener('timeupdate', round); jumps?.close(); jumps = null; stop() } }
  }

  let line = $state<HTMLElement>()
  const spot = (e: PointerEvent) => { const r = line!.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * most }
  // On a short video each step is small, so a frame that is some seconds off is no use.
  const ahead = (e: PointerEvent) => { drag = spot(e); jumps?.look(drag, most / line!.clientWidth < 1) }
  function down(e: PointerEvent) { if (!most || e.button) return; e.preventDefault(); line!.setPointerCapture(e.pointerId); line!.focus({ preventScroll: true }); hold(); ahead(e) }
  function up(keep: boolean) { if (drag == null) return; const t = drag; drag = null; jumps?.settle(keep ? t : null) }

  /** Left and right on the picture are for near, on the line for far, like a finger there. */
  function keys(e: KeyboardEvent, step: number) {
    if (e.ctrlKey || e.metaKey || e.altKey) return
    const by = { ArrowLeft: -step, ArrowRight: step, PageDown: -10 * step, PageUp: 10 * step }[e.key]
    if (by != null) { e.preventDefault(); set(which, now + by) }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (!e.repeat) toggle() }
  }
</script>
{#snippet when(w: Which, t: number)}
  <div class="mwhen" class:on={which === w} role="group" aria-label={w}>
    <button type="button" aria-pressed={which === w} onclick={() => choose(w)}>{w}</button>
    <input type="text" inputmode="decimal" aria-label="{w}, time" value={clock(t)} onfocus={() => choose(w)} onchange={e => { const x = place(e.currentTarget.value); if (x != null) set(w, x); e.currentTarget.value = clock(w === 'End' ? end! : start) }} />
    {#if w === 'End'}<button type="button" class="ex" aria-label="Remove the end" title="Remove the end" onclick={endless}><Icon name="close" /></button>{/if}
  </div>
{/snippet}
<div class="mprev">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="mview" use:stage role="slider" tabindex="0" aria-label="{which}, near" aria-valuemin={0} aria-valuemax={most} aria-valuenow={at} aria-valuetext={clock(at)} onclick={toggle} onkeydown={e => keys(e, 0.1)}>
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={v} onseeked={caught} onplay={() => (still = false)} onpause={() => { still = true; if (drag == null && !television()) jumps?.hint(true) }} preload="auto" playsinline></video>
  </div>
  {#if failed}<p class="wrong">Couldn't play this: {failed}</p>{/if}
  <div class="mfar">
    <button type="button" aria-label={still ? 'Play' : 'Pause'} onclick={toggle}><Icon name={still ? 'play' : 'pause'} /></button>
    <div class="mbar" bind:this={line} role="slider" tabindex="0" aria-label="{which}, far" aria-valuemin={0} aria-valuemax={most} aria-valuenow={at} aria-valuetext={clock(at)} onkeydown={e => keys(e, 1)}
      onpointerdown={down} onpointermove={e => { if (drag != null) ahead(e) }} onpointerup={() => up(true)} onpointercancel={() => up(false)}>
      <b>{#if to != null}<i style:left="{pct(from)}%" style:width="{Math.max(0, pct(to) - pct(from))}%"></i>{/if}</b>
      {#if to != null}<s style:left="{pct(which === 'Start' ? to : from)}%"></s>{/if}<u style:left="{pct(at)}%"></u>
    </div>
  </div>
  <div class="mwhens">
    {@render when('Start', from)}
    {#if to != null}{@render when('End', to)}{:else}<button type="button" class="do" onclick={() => set('End', start + 10)}>Add an end</button>{/if}
  </div>
  <div class="mhow"><p>{#if to != null}It lasts {clock(Math.max(0, to - from))}.{/if}</p><button type="button" class="do" title="{which} where the video is now" onclick={() => v && set(which, v.currentTime)}>Here</button></div>
</div>
