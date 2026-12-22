<script lang="ts">
  import type { Schemas } from './lib/api'
  import { start, stop } from './lib/clips'
  import { initials, tint } from './lib/format'
  import { device } from './lib/state.svelte'
  import Picture from './Picture.svelte'
  let { name, hash, sizes, clip }: { name: string; hash: string | null | undefined; sizes: string; clip?: Schemas['Clip'] | null } = $props()
  let broken = $state(false), box = $state<HTMLElement>()
  // The photo stays until the clip moves, and stays for good if this browser can't play it.
  const playable = $derived(!!clip && !device.sfw && device.portraits !== 'never' && !broken && !!document.createElement('video').canPlayType(clip.type))
  $effect(() => {
    if (!box || !playable || !clip) return
    const b = box, url = clip.src
    if (device.portraits === 'always') {
      const w = new IntersectionObserver(es => { for (const e of es) if (e.isIntersecting) start(b, url, 250); else stop(b) }, { threshold: 0.5 })
      w.observe(b)
      return () => { w.disconnect(); stop(b) }
    }
    // On a television the focus is the mouse.
    const near = b.closest('a') ?? b, on = () => start(b, url, 130), off = () => stop(b)
    near.addEventListener('mouseenter', on); near.addEventListener('mouseleave', off); near.addEventListener('focusin', on); near.addEventListener('focusout', off)
    return () => { near.removeEventListener('mouseenter', on); near.removeEventListener('mouseleave', off); near.removeEventListener('focusin', on); near.removeEventListener('focusout', off); stop(b) }
  })
</script>
<span class="photo" bind:this={box}>{#if hash && !broken}<Picture {hash} {sizes} gone={() => (broken = true)} />{:else}<span class="letter" style:--tint="var(--{tint(name)})"><svg viewBox="0 0 48 48" aria-hidden="true"><path d="M6 48V25a18 18 0 0 1 36 0v23" /><path d="M14 48V26a10 10 0 0 1 20 0v22" /></svg><b>{initials(name)}</b></span>{/if}</span>
