<script lang="ts">
  import type { Schemas } from './lib/api'
  import { day, time } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import Picture from './Picture.svelte'
  let { scene: s }: { scene: Schemas['Card'] } = $props()
  const hovers = matchMedia('(hover:hover)').matches
  let wait = 0, playing = $state(false)
  const enter = () => { if (s.has_preview && hovers && device.previews && !device.sfw) wait = window.setTimeout(() => (playing = true), 130) }
  const leave = () => { clearTimeout(wait); playing = false }
  /** A muted preview that lets go of its download when it ends. */
  function preview(v: HTMLVideoElement) {
    v.muted = true; v.src = `/api/v1/scenes/${s.id}/preview`; v.play().catch(() => {})
    return { destroy() { v.pause(); v.removeAttribute('src'); v.load() } }
  }
</script>
<article class="card" data-id={s.id}>
  <a class="cover" href="#/scene/{s.id}" aria-label={s.title} onmouseenter={enter} onmouseleave={leave}>
    <span class="pic">
      {#if s.cover}<Picture hash={s.cover} sizes="(max-width:760px) 94vw, 400px" />{/if}
      {#if playing}<!-- svelte-ignore a11y_media_has_caption --><video use:preview loop playsinline></video>{/if}
      {#if s.missing}<span class="gonefile">File missing</span>{/if}
      <span class="len">{(s.height ?? 0) >= 2000 ? '4K  ' : ''}{time(s.duration)}</span>
      {#if s.my.resume_at && s.duration}<span class="done"><i style:width="{(100 * s.my.resume_at) / s.duration}%"></i></span>{/if}
    </span>
  </a>
  <div class="text">
    <p class="from">{#if s.studio}<button onclick={() => app.only({ kind: 'studio', ...s.studio! })}>{s.studio.name}</button>{/if}{#if s.date}<time>{day(s.date)}</time>{/if}</p>
    <h3>{s.title}</h3>
    <p class="who">{#each s.performers.slice(0, 4) as p, i (p.id)}{i ? ', ' : ''}<button onclick={() => app.only({ kind: 'performers', ...p })}>{p.name}</button>{/each}{s.performers.length > 4 ? ` +${s.performers.length - 4}` : ''}</p>
  </div>
</article>
