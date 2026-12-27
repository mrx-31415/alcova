<script lang="ts">
  import { play } from './lib/stream'
  /** A scene's video that plays one part round and round, without sound. One that isn't live yet waits at its beginning, so it is there at once. */
  let { scene, live, from, to, look = null, still = $bindable(false), at = $bindable(0) }: { scene: number; live: boolean; from: number; to: number; /** Someone moves a line: the picture there */ look?: number | null; still?: boolean; at?: number } = $props()
  let v = $state<HTMLVideoElement>(), ready = $state(false), shown = $state(false), failed = $state('')
  $effect(() => play(v!, scene, why => (failed = why), () => {}))
  // Only the last of several jumps is made, so dragging doesn't queue them up.
  let next: number | null = null
  function jump(t: number) { if (!v) return; if (v.seeking) { next = t; return } v.currentTime = t }
  const caught = () => { shown = true; if (next != null) { const t = next; next = null; v!.currentTime = t } }
  $effect(() => { if (!ready) return; if (look != null) { v!.pause(); jump(look) } else { jump(from); if (live && !still) v!.play().catch(() => {}); else v!.pause() } })
  $effect(() => {
    if (!live || !ready) return
    let id = 0; const step = () => { if (look == null) { if (!v!.seeking && !v!.paused && (v!.currentTime >= to || v!.currentTime < from - 1)) jump(from); at = next ?? v!.currentTime } id = requestAnimationFrame(step) }
    step(); return () => cancelAnimationFrame(id)
  })
</script>
<!-- svelte-ignore a11y_media_has_caption -->
<video bind:this={v} class:on={shown && live} muted playsinline preload="auto" onloadedmetadata={() => (ready = true)} onseeked={caught} onended={() => { jump(from); v!.play().catch(() => {}) }}></video>
{#if failed && live}<p class="wrong" role="alert">Couldn't play this: {failed}</p>{/if}
<style>
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; visibility: hidden; } video.on { visibility: visible; }
  p { position: absolute; inset: auto 12px 12px; }
</style>
