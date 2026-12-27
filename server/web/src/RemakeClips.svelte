<script lang="ts">
  import { api, picture, type Schemas } from './lib/api'
  import { bytes, num, time } from './lib/format'
  /** Clips of moments that have another length than the settings ask for: what would change, then making them again. */
  let { settled }: { /** Called when it began, or there was nothing to do */ settled: () => void } = $props()
  type Look = Schemas['ClipsToRemake']
  const PAGE = 20
  let look = $state.raw<Look | null>(null), items = $state.raw<Schemas['ClipScene'][]>([]), asked = $state(0), busy = $state(false), wrong = $state(''), said = $state('')
  const clips = (n: number) => `${num(n)} ${n === 1 ? 'clip' : 'clips'}`, scenes = (n: number) => `${num(n)} ${n === 1 ? 'scene' : 'scenes'}`
  const secs = (s: number) => `${s < 10 && Math.abs(s - Math.round(s)) >= 0.05 ? s.toFixed(1) : Math.round(s)} s`
  const rest = $derived(look ? look.clips - look.changes.slice(0, 5).reduce((n, c) => n + c.clips, 0) : 0)
  /** One line for a scene, as most of its clips change alike. */
  const alike = (all: Schemas['ClipChange'][]) => { const s = new Set(all.map(c => `${secs(c.from)} → ${secs(c.to)}`)); return s.size === 1 ? [...s][0] : 'different lengths' }
  async function doing(f: () => Promise<void>) { busy = true; wrong = said = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const read = (from: number) => api.get<Look>(`/moments/clips/remake?offset=${from}&limit=${PAGE}`)
  const see = () => doing(async () => { look = await read(0); items = look.items; asked = PAGE; if (!look.clips) { said = 'Every clip Alcova made has the length set above.'; look = null } })
  const more = () => doing(async () => { const next = await read(asked); items = [...items, ...next.items]; asked += PAGE })
  const make = () => doing(async () => { const r = await api.post<Schemas['Remaking']>('/moments/clips/remake', {}); look = null; said = `${clips(r.clips)} in ${scenes(r.scenes)} ${r.clips === 1 ? 'is' : 'are'} made again in the background`; settled() })
</script>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if said}<p role="status">{said}</p>{/if}
{#if look}
  <div class="dry" role="group" aria-label="What would change">
    <p><b>{clips(look.clips)} in {scenes(look.scenes)}</b> would be made again. {look.clips === 1 ? 'It takes' : 'They take'} {bytes(look.bytes)} now, and about {bytes(look.bytes_after)} after.</p>
    <ul class="kinds">{#each look.changes.slice(0, 5) as c}<li>{clips(c.clips)} {#if c.from === c.to}of about {c.from} s, by less than a second{:else}from {c.from} to {c.to} s{/if}</li>{/each}{#if rest > 0}<li>{clips(rest)} to other lengths</li>{/if}</ul>
    <p class="help1">The old clip plays until the new one is ready. Clips in Stash’s folder stay as they are.</p>
    <div class="lines">{#each items as s (s.scene.id)}
      <details><summary><span class="pic">{#if s.scene.cover}<img src={picture(s.scene.cover, 480)} alt="" loading="lazy" decoding="async" />{/if}</span><span class="what1"><b>{s.scene.title}</b><small>{clips(s.clips.length)} · {alike(s.clips)}</small></span></summary>
        <ul class="oneclips">{#each s.clips as c}<li><span>{time(c.at)}</span><span class="called1">{c.title}</span><span>{secs(c.from)} → {secs(c.to)}</span></li>{/each}</ul>
        <a class="lnk" href="#/scene/{s.scene.id}">Open the scene</a></details>
    {/each}</div>
    {#if asked < look.scenes}<button class="do" disabled={busy} onclick={more}>Show more scenes</button>{/if}
    <div class="buttons"><button class="do main" disabled={busy} onclick={make}>Make {clips(look.clips)} again</button><button class="do" disabled={busy} onclick={() => (look = null)}>Cancel</button></div>
  </div>
{:else}<div class="buttons"><button class="do" disabled={busy} onclick={see}>{busy ? 'Looking…' : 'See what would change'}</button></div>{/if}
<style>
  .dry{display:grid;gap:12px}.dry p{margin:0}.help1{color:var(--dim);font-size:14px}.kinds{margin:0;padding-left:20px;display:grid;gap:2px}
  summary{display:flex;align-items:center;gap:12px;min-height:60px;cursor:pointer;list-style:none}summary::-webkit-details-marker{display:none}
  .pic{flex:none;width:80px;aspect-ratio:16/9;border-radius:calc(8px * var(--rs));overflow:hidden;background:var(--up)}.pic img{width:100%;height:100%;object-fit:cover;display:block}
  .what1{min-width:0;flex:1}.what1 b{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .lines>details{min-width:0}.oneclips{list-style:none;margin:0;padding:0 0 4px;display:grid;gap:4px;font-size:14px;font-variant-numeric:tabular-nums}.oneclips li{display:grid;grid-template-columns:56px minmax(0,1fr) max-content;gap:10px}.called1{overflow-wrap:anywhere}
</style>
