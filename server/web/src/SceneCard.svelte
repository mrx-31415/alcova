<script module lang="ts">
  let stopPreview: (() => void) | undefined
</script>

<script lang="ts">
  import type { Schemas } from './lib/api'
  import { day, time } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import Frames from './Frames.svelte'
  import Picture from './Picture.svelte'
  let { scene: s, part }: { scene: Schemas['Card']; /** Its number in a collection */ part?: number } = $props()
  let wait = 0, playing = $state(false)
  // While a finger holds it, Android can take the focus away. That isn't letting go.
  let press: { id: number; x: number; y: number } | undefined
  let skipClick = false
  const may = $derived(!s.missing && device.previews && !device.sfw), allowed = $derived(may && s.has_preview)
  /** What the card holds, said when it lifts. */
  const holds = $derived([allowed ? 'Plays a preview' : '', s.moments ? `${s.moments} ${s.moments === 1 ? 'moment' : 'moments'}` : ''].filter(Boolean).join(' · '))
  function leave() {
    clearTimeout(wait)
    press = undefined
    playing = false
    if (stopPreview === leave) stopPreview = undefined
  }
  // A page can be older than the preview, as one is made soon after a scene is added. So it is tried whatever the list said then.
  function start() {
    if (!may) return
    stopPreview?.()
    stopPreview = leave
    playing = true
  }
  function enter(e: PointerEvent) {
    if (e.pointerType === 'mouse' && may) wait = window.setTimeout(start, 130)
  }
  function down(e: PointerEvent) {
    skipClick = false
    if (e.pointerType !== 'touch' || !e.isPrimary || !may) return
    leave()
    press = { id: e.pointerId, x: e.clientX, y: e.clientY }
    wait = window.setTimeout(() => {
      if (!press || !may) return
      skipClick = true
      start()
    }, 350)
  }
  function move(e: PointerEvent) {
    if (press?.id === e.pointerId && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 10) leave()
  }
  function up(e: PointerEvent) { if (press?.id === e.pointerId) leave() }
  function key(e: KeyboardEvent) {
    if (e.key === 'Enter') skipClick = false
    if (e.key === ' ' && may) {
      e.preventDefault()
      if (!e.repeat) start()
    }
  }
  $effect(() => { if (!may) leave() })
  $effect(() => leave)

  /** There is none, so the press counts as one on any card. */
  function none() { leave(); skipClick = false }

  /** A muted preview that lets go of its download when it ends. */
  function preview(v: HTMLVideoElement) {
    const observer = new IntersectionObserver(([entry]) => { if (!entry.isIntersecting) leave() })
    observer.observe(v.closest('.cover')!)
    window.addEventListener('blur', leave)
    window.addEventListener('hashchange', leave)
    // The cover stays until it moves: Android's web view draws a grey placeholder for a video without a frame.
    v.ontimeupdate = () => { if (v.currentTime > 0) { v.classList.add('on'); v.ontimeupdate = null } }
    v.muted = true; v.src = `/api/v1/scenes/${s.id}/preview`; v.play().catch(() => {})
    return { destroy() {
      observer.disconnect()
      window.removeEventListener('blur', leave)
      window.removeEventListener('hashchange', leave)
      v.pause(); v.removeAttribute('src'); v.load()
    } }
  }
</script>
<article class="card" data-id={s.id}>
  <a class="cover" class:can-preview={allowed} class:may href="#/scene/{s.id}" aria-label={s.title}
    onpointerenter={enter} onpointerleave={e => { if (e.pointerType === 'mouse') leave() }}
    onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onlostpointercapture={up}
    onclick={e => { if (skipClick) { e.preventDefault(); skipClick = false } }}
    oncontextmenu={e => { if (press || skipClick) e.preventDefault() }}
    onkeydown={key} onkeyup={e => { if (e.key === ' ') leave() }} onblur={() => { if (!press) leave() }}>
    <span class="pic">
      {#if s.cover}<Picture hash={s.cover} sizes="(max-width:760px) 94vw, 400px" />{/if}
      {#if playing}<!-- svelte-ignore a11y_media_has_caption --><video class="clip" use:preview loop playsinline muted onerror={none}></video>{/if}
      {#if s.missing}<span class="gonefile">File missing</span>{/if}
      {#if part}<span class="part" title="Part {part}">{part}</span>{/if}
      {#if holds}<span class="holds">{holds}</span>{/if}
      <span class="len">{(s.height ?? 0) >= 2000 ? '4K  ' : ''}{time(s.duration)}</span>
      {#if s.my.resume_at && s.duration}<span class="done"><i style:width="{(100 * s.my.resume_at) / s.duration}%"></i></span>{/if}
    </span>
  </a>
  <div class="text">
    <p class="from">{#if s.studio}<a href="#/studio/{s.studio.id}">{s.studio.name}</a>{/if}{#if s.date}<time>{day(s.date)}</time>{/if}</p>
    <h3>{s.title}</h3>
    <p class="who">{#each s.performers.slice(0, 4) as p, i (p.id)}{i ? ', ' : ''}<button onclick={() => app.only({ kind: 'performers', ...p })}>{p.name}</button>{/each}{s.performers.length > 4 ? ` +${s.performers.length - 4}` : ''}</p>
  </div>
  {#if device.cards === 'board' && !s.missing}<Frames scene={s} />
  {:else if device.cards === 'table'}<div class="cells"><a class="c-title" href="#/scene/{s.id}" tabindex="-1">{s.title}</a><span class="c-who">{#each s.performers as p, i (p.id)}{i ? ', ' : ''}<button onclick={() => app.only({ kind: 'performers', ...p })}>{p.name}</button>{/each}</span><span class="c-studio">{#if s.studio}<a href="#/studio/{s.studio.id}">{s.studio.name}</a>{/if}</span><span class="c-date">{s.date ? day(s.date) : ''}</span><span class="c-num">{s.missing ? 'Missing' : time(s.duration)}</span><span class="c-num c-q">{s.height ? (s.height >= 2000 ? '4K' : `${s.height}p`) : ''}</span><span class="c-num c-m">{s.moments || ''}</span><span class="c-num c-r">{s.my.rating ? (s.my.rating / 10).toFixed(1) : ''}</span></div>{/if}
</article>

<style>
  .pic video { pointer-events: none; }
  .part { position: absolute; z-index: 1; top: 10px; left: 10px; min-width: 28px; height: 28px; padding: 0 8px; border-radius: 14px; display: grid; place-items: center; font-size: 14px; font-weight: 700; font-variant-numeric: tabular-nums; color: #fff; background: #000a; }
  :global([data-choosing]) .part { visibility: hidden; }
  .may { -webkit-touch-callout: none; }
</style>
