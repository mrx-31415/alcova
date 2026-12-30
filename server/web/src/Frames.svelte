<script lang="ts">
  /** Frames from a whole video, cut out of the sheet its timeline has. Each opens the scene at its place. */
  import type { Schemas } from './lib/api'
  import { time } from './lib/format'
  let { scene }: { scene: Schemas['Card'] } = $props()
  // The sheet has 9 by 9 pictures. Not the very first and last: those are often black or titles.
  const PLACES = [8, 20, 32, 44, 56, 68], sheet = $derived(`/api/v1/scenes/${scene.id}/sprites`)
  let host = $state<HTMLElement>(), there = $state(false)
  // A sheet is a few hundred kB, so it is asked for when the card comes near. Some videos have none yet: then the row is empty.
  $effect(() => {
    const from = sheet; there = false; if (!host) return
    const seen = new IntersectionObserver(all => {
      if (!all.some(e => e.isIntersecting)) return
      seen.disconnect(); const im = new Image(); im.onload = () => { if (from === sheet) there = true }; im.src = from
    }, { rootMargin: '400px' })
    seen.observe(host)
    return () => seen.disconnect()
  })
</script>
<div class="frames" bind:this={host}>{#each PLACES as i (i)}{@const at = Math.floor(((scene.duration ?? 0) * (i + .5)) / 81)}<a href="#/scene/{scene.id}/{at}" tabindex="-1" aria-label="From {time(at)}" style:background-image={there ? `url(${sheet})` : null} style:background-position="{12.5 * (i % 9)}% {12.5 * Math.floor(i / 9)}%"><span>{time(at)}</span></a>{/each}</div>
