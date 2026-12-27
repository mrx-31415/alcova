<script lang="ts">
  import { untrack } from 'svelte'
  import { television } from './lib/arrows'
  import { jumping } from './lib/jump'
  import { play } from './lib/stream'
  /** A scene's video without sound, playing from one place to another. One that isn't live yet waits at the first, so it is there at once.
      The wheel of the player and two fingers on a touchpad go anywhere in it. */
  let { scene, live, go, length, aim, seek, look = null, still = false, at = $bindable(0), done = () => {} }: { scene: number; live: boolean; length: number | null; /** Where someone would go, nothing when that is over */ aim: (t: number | null) => void; /** And where they went */ seek: (t: number) => void; /** A new one goes there, also if it is the same place */ go: { from: number; to: number }; /** Someone moves a line: the picture there */ look?: number | null; still?: boolean; at?: number; /** It got to the end of that */ done?: () => void } = $props()
  let v = $state<HTMLVideoElement>(), ready = $state(false), shown = $state(false), failed = $state('')
  let box = $state<HTMLElement>(), held = $state(false), jumps: ReturnType<typeof jumping> | null = null
  $effect(() => {
    if (!live) return
    const long = () => length || (isFinite(v!.duration) ? v!.duration : 0) || 0
    jumps = untrack(() => jumping({ box: box!, video: v!, len: long, moment: true, from: () => at, forget: () => {}, aim: t => { held = t != null; aim(t) }, go: seek, frame: (t, exact, near) => `/api/v1/scenes/${scene}/frame?at=${t}${exact ? '&exact=true' : near ? '&near=true' : ''}` }))
    return () => { jumps?.close(); jumps = null }
  })
  $effect(() => { const s = still; if (live && !television()) jumps?.hint(s) })
  $effect(() => play(v!, scene, why => (failed = why), () => {}))
  // Only the last of several jumps is made, so dragging doesn't queue them up.
  let next: number | null = null
  function jump(t: number) { if (!v) return; if (v.seeking) { next = t; return } v.currentTime = t }
  const caught = () => { shown = true; if (next != null) { const t = next; next = null; v!.currentTime = t } }
  $effect(() => { if (ready) jump(look ?? go.from) })
  const runs = $derived(ready && live && !still && !held && look == null)
  $effect(() => { if (!ready) return; void go; if (runs) v!.play().catch(() => {}); else v!.pause() })
  $effect(() => {
    if (!runs) return
    let id = 0; const step = () => { if (!v!.seeking && next == null) { at = v!.currentTime; if (at >= go.to) done() } id = requestAnimationFrame(step) }
    step(); return () => cancelAnimationFrame(id)
  })
</script>
<div class="rvbox" class:live bind:this={box}>
<!-- svelte-ignore a11y_media_has_caption -->
<video bind:this={v} class:on={shown && live} muted playsinline preload="auto" onloadedmetadata={() => (ready = true)} onseeked={caught} onended={() => { if (live) done() }}></video>
</div>
{#if failed && live}<p class="wrong" role="alert">Couldn't play this: {failed}</p>{/if}
<style>
  .rvbox { position: absolute; inset: 0; color: #fff; } .rvbox:not(.live) { pointer-events: none; } .live { cursor: grab; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; } .live:global(.jumping) { cursor: grabbing; }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; visibility: hidden; } video.on { visibility: visible; }
  p { position: absolute; inset: auto 12px 12px; }
</style>
