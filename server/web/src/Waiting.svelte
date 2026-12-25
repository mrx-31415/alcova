<script lang="ts">
  import { api, picture, type Schemas } from './lib/api'
  import { num } from './lib/format'
  /** The scenes where moments a plugin found wait for an answer. */
  let { visible }: { visible: boolean } = $props()
  const PART = 6
  let w = $state.raw<Schemas['FoundWaiting'] | null>(null), wrong = $state('')
  const read = (n: number) => api.get<Schemas['FoundWaiting']>(`/moments/found?offset=${n}&limit=${PART}`)
  // Answered on a scene's page, they are gone from here when this page is in view again.
  $effect(() => { if (visible) read(0).then(r => { w = r; wrong = '' }, e => (wrong = (e as Error).message)) })
  const more = () => read(w!.scenes.length).then(r => { const had = new Set(w!.scenes.map(s => s.scene.id)); w = { ...r, scenes: [...w!.scenes, ...r.scenes.filter(s => !had.has(s.scene.id))] } }, e => (wrong = (e as Error).message))
  const words = (n: number, one: string) => `${num(n)} ${one}${n === 1 ? '' : 's'}`
</script>
{#if w?.total}
  <section class="unanswered" aria-label="Found moments">
    <h2>{w.plugin} found {words(w.moments, 'moment')} in {words(w.total, 'scene')}</h2>
    <p>Open a scene to add them or say no.</p>
    <ul>{#each w.scenes as s (s.scene.id)}<li><a href="#/scene/{s.scene.id}/found">{#if s.scene.cover}<img class="wpic" src={picture(s.scene.cover, 480)} alt="" loading="lazy" decoding="async" />{:else}<span class="wpic"></span>{/if}<span class="ft1"><b>{s.scene.title}</b><small>{s.found} found</small></span></a></li>{/each}</ul>
    {#if w.scenes.length < w.total}<button class="do" onclick={more}>Show more</button>{/if}
  </section>
{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<style>
  .unanswered { display: grid; gap: 10px; margin-bottom: 20px; padding: 14px; border-radius: calc(14px * var(--rs)); background: var(--bg2); }
  h2, p { margin: 0; } h2 { font-size: 17px; } .unanswered p { color: var(--dim); }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr)); gap: 6px 14px; margin: 0; padding: 0; list-style: none; }
  a { display: flex; align-items: center; gap: 10px; min-height: 56px; color: inherit; text-decoration: none; }
  .wpic { flex: none; width: 88px; aspect-ratio: 16 / 9; border-radius: calc(8px * var(--rs)); object-fit: cover; background: var(--bg3, #0004); }
  .ft1 { display: grid; min-width: 0; } .ft1 b { overflow: hidden; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; } .ft1 small { color: var(--dim); }
  .do { justify-self: start; }
</style>
