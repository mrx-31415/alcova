<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { time } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Moments a plugin found in this scene. They wait here until someone adds them or says no. */
  let { scene, frame, seek, changed, ended }: { scene: number; /** A picture near a time, as a style */ frame?: (t: number) => string; seek: (t: number) => void; changed: () => void; /** The plugin is done looking */ ended?: () => void } = $props()
  type Found = Schemas['FoundMoments']
  let f = $state<Found | null>(null), wrong = $state(''), busy = $state(false), off = $state<number[]>([]), run = $state<{ id: number; n: number } | null>(null), said = $state<number[]>([])
  const looking = $derived(f?.looking === 'waiting' || f?.looking === 'working')
  const chosen = $derived((f?.moments ?? []).filter(m => !off.includes(m.id)))
  const words = (n: number) => `${n} ${n === 1 ? 'moment' : 'moments'}`
  /** What the plugin isn't sure of is there, but not chosen. */
  function show(x: Found) { const had = new Set(untrack(() => f)?.moments.map(m => m.id)); off = [...untrack(() => off), ...x.moments.filter(m => !had.has(m.id) && m.sure != null && m.sure < 0.5).map(m => m.id)]; const was = untrack(() => looking); f = x; if (was && x.looking === 'done') ended?.() }
  async function ask(g: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await g() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const at = `/scenes/${untrack(() => scene)}/found`
  // Opened from the list of what waits: that is what the page is about then.
  let box = $state<HTMLElement>()
  const first = async (x: Found) => { show(x); if (app.path[2] !== 'found') return; for (const ms of [0, 400, 1200]) { await new Promise(r => setTimeout(r, ms)); await tick(); if (scrolled) return; box?.scrollIntoView({ block: 'center' }) } }
  let scrolled = false
  $effect(() => { const f = () => (scrolled = true); addEventListener('wheel', f, { once: true, passive: true }); addEventListener('touchmove', f, { once: true, passive: true }); addEventListener('keydown', f, { once: true }); return () => { scrolled = true; removeEventListener('wheel', f); removeEventListener('touchmove', f); removeEventListener('keydown', f) } })
  $effect(() => { api.get<Found>(at).then(first, e => (wrong = (e as Error).message)) })
  $effect(() => { if (!looking) return; const t = setInterval(() => api.get<Found>(at).then(show, () => {}), 1500); return () => clearInterval(t) })
  const look = () => ask(async () => { run = null; said = []; show(await api.post<Found>(at + '/look', {})) })
  const add = () => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { add: chosen.map(m => m.id) }); said = []; run = r.run ? { id: r.run, n: r.added } : null; show(r.found); changed() })
  const no = (ids: number[]) => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { refuse: ids }); run = null; said = ids; show(r.found) })
  const undo = () => ask(async () => { if (run) { await api.post(`/runs/${run.id}/undo`, {}); run = null; show(await api.get<Found>(at)); changed() } else { const r = await api.post<Schemas['Answered']>(at, { reopen: said }); said = []; show(r.found) } })
</script>
{#if f?.plugin}
  <div class="found" aria-busy={looking} bind:this={box}>
    <div class="fhead">
      {#if looking}<p role="status">{f.looking === 'waiting' ? `Waiting for ${f.plugin}` : `${f.plugin} is looking through the video`}{#if f.done != null}, {Math.round(f.done * 100)}%{/if}</p>
      {:else if f.moments.length}<h3>{f.plugin} found {words(f.moments.length)}</h3>
      {:else if f.looking === 'failed'}<p class="wrong" role="alert">{f.plugin} couldn't look through this video: {f.error}</p>
      {:else if f.looking === 'done' && !run && !said.length}<p>{f.plugin} found nothing more here.</p>{/if}
      {#if !looking}<button class="do" disabled={busy} onclick={look}>{f.at || f.looking === 'failed' ? 'Look again' : 'Find moments'}</button>{/if}
    </div>
    {#if looking && f.done != null}<progress max="1" value={f.done} aria-label="How far it is"></progress>{/if}
    {#if run || said.length}<div class="strip" role="status"><span>{run ? `Added ${words(run.n)}` : `${said.length === 1 ? 'It' : 'They'} won't be proposed again`}</span><button class="do" disabled={busy} onclick={undo}>Undo</button><button class="ex" aria-label="Close" onclick={() => { run = null; said = [] }}><Icon name="close" /></button></div>{/if}
    {#if f.moments.length}
      <ul>{#each f.moments as m (m.id)}{@const name = m.tag?.name ?? m.label}
        <li class:off={off.includes(m.id)}>
          <button class="fgo" aria-label="Play {name} at {time(m.seconds)}" onclick={() => seek(m.seconds)}>{#if frame}<span class="fpic pic" style={frame(m.seconds)}></span>{/if}<span class="ft1"><b>{name}</b><small>{time(m.seconds)}{#if m.end}–{time(m.end)}{/if}{m.sure != null ? ` · ${Math.round(m.sure * 100)}% sure` : ''}{m.tag ? '' : ' · no tag'}</small></span></button>
          <label class="fpick"><input type="checkbox" aria-label="Add {name} at {time(m.seconds)}" checked={!off.includes(m.id)} onchange={() => (off = off.includes(m.id) ? off.filter(x => x !== m.id) : [...off, m.id])} /></label>
          <button class="ex" aria-label="Not {name} at {time(m.seconds)}" disabled={busy} onclick={() => no([m.id])}><Icon name="close" /></button>
        </li>{/each}</ul>
      <div class="ffoot"><button class="do main" disabled={busy || !chosen.length} onclick={add}>Add {words(chosen.length)}</button><button class="do" disabled={busy} onclick={() => no(f!.moments.map(m => m.id))}>None of these</button></div>
    {/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
{/if}
<style>
  .found { display: grid; gap: 10px; margin-top: 12px; padding: 12px 14px; border-radius: calc(14px * var(--rs)); background: var(--bg2); }
  .fhead { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 40px; }
  .fhead h3, .fhead p { flex: 1; min-width: 0; margin: 0; font-size: 15px; }
  .fhead p:not(.wrong) { color: var(--dim); }
  progress { width: 100%; height: 6px; accent-color: var(--accent); }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr)); gap: 6px 14px; margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: center; gap: 2px; min-width: 0; }
  li.off .fgo { opacity: .55; }
  .fgo { display: flex; flex: 1; align-items: center; gap: 10px; min-width: 0; min-height: 52px; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .fpic { flex: none; width: 88px; aspect-ratio: 16 / 9; border-radius: calc(8px * var(--rs)); }
  .ft1 { display: grid; min-width: 0; } .ft1 b { overflow: hidden; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; } .ft1 small { color: var(--dim); }
  .fpick { display: grid; flex: none; place-items: center; width: 44px; height: 44px; cursor: pointer; } .fpick input { width: 20px; height: 20px; accent-color: var(--accent); }
  .ffoot { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
