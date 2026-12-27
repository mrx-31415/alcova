<script lang="ts">
  import type { Schemas } from './lib/api'
  import { start, stop } from './lib/clips'
  import { time } from './lib/format'
  import { at } from './lib/screens'
  import { app, device } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** One moment: its picture, or the scene's cover while there is none, and its few seconds playing when in view. */
  let { m, edit }: { m: Schemas['MomentCard']; edit?: (id: number) => void } = $props()
  let pic = $state(true), box = $state<HTMLElement>()
  const hovers = matchMedia('(hover:hover)').matches
  const offers = $derived(app.offers('moment')), named = $derived(offers.length > 1 ? 'More to do' : offers[0]?.name)
  const url = $derived(`/api/v1/moments/${m.id}/clip?at=${m.seconds}`)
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
<article class="card mark1" data-id={m.id}>
  <a class="cover" href="#/scene/{m.scene.id}/{Math.floor(m.seconds)}" aria-label="{m.title || m.scene.title} at {time(m.seconds)}" class:can-preview={can} onmouseenter={enter} onmouseleave={leave}
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onlostpointercapture={up}
    onclick={e => { if (held) { e.preventDefault(); held = false } }} oncontextmenu={e => { if (press || held) e.preventDefault() }}>
    <span class="pic" bind:this={box}>
      {#if pic}<img srcset={[480, 960, 1440].map(w => `/api/v1/moments/${m.id}/picture?at=${m.seconds}&w=${w} ${w}w`).join()} sizes="(max-width:760px) 94vw, 400px" src="/api/v1/moments/{m.id}/picture?at={m.seconds}&w=960" alt="" loading="lazy" decoding="async" onerror={() => (pic = false)} />{:else if m.scene.cover}<Picture hash={m.scene.cover} sizes="(max-width:760px) 94vw, 400px" />{/if}
      <span class="len">{time(m.seconds)}</span>
    </span>
  </a>
  {#if offers.length}<button class="mcedit offer1" class:beside={edit} title={named} aria-label="{named}: {m.title || 'moment'} at {time(m.seconds)}" onclick={() => app.offer('moment', at(m.scene.id, m.seconds, m.end))}><Icon name={offers.length > 1 ? 'plug' : offers[0].icon} /></button>{/if}
  {#if edit}<button class="mcedit" aria-label="Edit {m.title || 'moment'}" onclick={() => edit(m.id)}><Icon name="pen" /></button>{/if}
  <div class="text">
    <h3>{m.title || 'Moment'}</h3>
    <p class="who">{#each m.scene.performers.slice(0, 3) as p, i (p.id)}{i ? ', ' : ''}<button onclick={() => app.only({ kind: 'performers', ...p }, 'moments')}>{p.name}</button>{/each}</p>
    <p class="from"><a href="#/scene/{m.scene.id}"><span>{m.scene.title}</span></a></p>
  </div>
</article>

<style>
  .beside { right: 36px; }
  .can-preview { -webkit-touch-callout: none; }
</style>
