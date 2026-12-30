<script module lang="ts">
  // As long as it was when one comes back from a scene.
  let long = 0
</script>
<script lang="ts">
  import { api, picture, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { begin, counted, saw } from './lib/walk.svelte'
  /** The scenes where moments a plugin found wait for an answer. */
  let { visible }: { visible: boolean } = $props()
  const PART = 6
  let w = $state.raw<Schemas['FoundWaiting'] | null>(null), wrong = $state('')
  const read = (n: number, size = PART) => api.get<Schemas['FoundWaiting']>(`/moments/found?offset=${n}&limit=${size}&ids=true`)
  const start = () => { saw(w!.at); begin(w!.ids ?? []) }
  // Answered on a scene's page, they are gone from here when this page is in view again.
  $effect(() => { if (visible) read(0, Math.min(100, Math.max(PART, long))).then(r => { w = r; wrong = '' }, e => (wrong = (e as Error).message)) })
  const more = () => read(w!.scenes.length).then(r => { const had = new Set(w!.scenes.map(s => s.scene.id)); w = { ...r, scenes: [...w!.scenes, ...r.scenes.filter(s => !had.has(s.scene.id))] }; long = w.scenes.length }, e => (wrong = (e as Error).message))
</script>
{#if w?.total}
  <section class="unanswered" aria-label="Found moments">
    <h2>{w.plugin} found {counted(w.moments, w.tags)} in {num(w.total)} {w.total === 1 ? 'scene' : 'scenes'}</h2>
    {#if w.total > 1 && w.ids?.length}<a class="do main go1" href="#/scene/{w.ids[0]}/found" onclick={start}>Go through them</a>{/if}
    <a class="lnk" href="#/results">All {w.plugin} results</a>
    <ul>{#each w.scenes as s (s.scene.id)}<li><a href="#/scene/{s.scene.id}/found" onclick={start}>{#if s.scene.cover}<img class="wpic" src={picture(s.scene.cover, 480)} alt="" loading="lazy" decoding="async" />{:else}<span class="wpic"></span>{/if}<span class="ft1"><b>{s.scene.title}</b><small>{counted(s.found, s.tags)}</small></span></a></li>{/each}</ul>
    {#if w.scenes.length < w.total}<button class="do" onclick={more}>Show more</button>{/if}
  </section>
{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<style>
  .unanswered { display: grid; gap: 10px; margin-bottom: 20px; padding: 14px; border-radius: calc(14px * var(--rs)); background: var(--pane); }
  h2 { margin: 0; } h2 { font-size: 17px; }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr)); gap: 6px 14px; margin: 0; padding: 0; list-style: none; }
  li a { display: flex; align-items: center; gap: 10px; min-height: 56px; color: inherit; text-decoration: none; }
  .wpic { flex: none; width: 88px; aspect-ratio: 16 / 9; border-radius: calc(8px * var(--rs)); object-fit: cover; background: var(--bg3, #0004); }
  .ft1 { display: grid; min-width: 0; } .ft1 b { overflow: hidden; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; } .ft1 small { color: var(--dim); }
  .do { justify-self: start; }
</style>
