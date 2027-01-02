<script lang="ts">
  import type { Snippet } from 'svelte'
  import { start, stop } from './lib/clips'
  import { time } from './lib/format'
  import { device } from './lib/state.svelte'
  import Picture from './Picture.svelte'
  /** A time in a video on a card: its picture, or the scene's cover while there is none, and its few seconds playing when in view.
   *  `of` is what has the picture and the clip. One just added gets them a little later, so with `soon` the picture is asked for again. */
  let { of, at, href, label, cover, soon = false, go, children }: { of: string; at: number; href: string; label: string; cover?: string | null; soon?: boolean; /** Instead of opening the link */ go?: () => void; children?: Snippet } = $props()
  const WAITS = [3000, 5000, 10000, 20000]
  let tries = $state(0), again = 0
  $effect(() => () => clearTimeout(again))
  function none() { pic = false; if (soon && tries < WAITS.length) again = window.setTimeout(() => { tries++; pic = true }, WAITS[tries]) }
  let pic = $state(true), box = $state<HTMLElement>()
  const hovers = matchMedia('(hover:hover)').matches
  const url = $derived(`${of}/clip?at=${at}`)
  const self = $derived(device.clips && !device.sfw)
  $effect(() => {
    if (!box || !self) return
    const b = box, w = new IntersectionObserver(es => { for (const e of es) if (e.isIntersecting) start(b, url, 250); else stop(b) }, { threshold: 0.5 })
    w.observe(b)
    return () => { w.disconnect(); stop(b) }
  })
  const enter = () => { if (box && hovers && !self && !device.sfw) start(box, url, 130) }
  const leave = () => { if (box && !self) stop(box) }
  // On touch, holding the picture plays the clip until let go, as on scene covers. A quick tap still opens the scene.
  let press: { id: number; x: number; y: number } | undefined, hold = 0, held = false
  const can = $derived(!self && !device.sfw)
  function down(e: PointerEvent) {
    held = false
    if (e.pointerType !== 'touch' || !e.isPrimary || !can) return
    letGo(); press = { id: e.pointerId, x: e.clientX, y: e.clientY }
    hold = window.setTimeout(() => { if (press && box && can) { held = true; start(box, url, 0) } }, 350)
  }
  function letGo() { clearTimeout(hold); press = undefined; leave() }
  const move = (e: PointerEvent) => { if (press?.id === e.pointerId && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 10) letGo() }
  const up = (e: PointerEvent) => { if (press?.id === e.pointerId) letGo() }
  $effect(() => { if (!can) { clearTimeout(hold); press = undefined } })
</script>
<a class="cover" {href} aria-label={label} class:can-preview={can} onmouseenter={enter} onmouseleave={leave}
  onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onlostpointercapture={up}
  onclick={e => { if (held) { e.preventDefault(); held = false } else if (go && !e.ctrlKey && !e.metaKey && !e.shiftKey) { e.preventDefault(); go() } }} oncontextmenu={e => { if (press || held) e.preventDefault() }}>
  <span class="pic" bind:this={box}>
    {#if pic}<img srcset={[480, 960, 1440].map(w => `${of}/picture?at=${at}&w=${w}${tries ? `&try=${tries}` : ''} ${w}w`).join()} sizes="(max-width:760px) 94vw, 400px" src="{of}/picture?at={at}&w=960" alt="" loading="lazy" decoding="async" onerror={none} />{:else if cover}<Picture hash={cover} sizes="(max-width:760px) 94vw, 400px" />{/if}
    <span class="len">{time(at)}</span>{@render children?.()}
  </span>
</a>

<style>
  .can-preview { -webkit-touch-callout: none; }
</style>
