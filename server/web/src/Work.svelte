<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  /** What happens in the background, and how much it may do. */
  const jobs = $derived(app.jobs)
  let set = $state<Schemas['Settings'] | null>(null), wrong = $state(''), note = $state('')
  const DOING: Record<string, string> = { scan: 'Looking for files', read: 'Reading', pictures: 'Making pictures', lookup: 'Looking up details', fill: 'Filling in details', link: 'Linking scenes', find: 'Finding details' }
  const waits = (w: Schemas['Waiting']) => (['scan', 'lookup', 'fill', 'link', 'find'].includes(w.kind) ? DOING[w.kind] : w.kind === 'read' ? `${num(w.count)} ${w.count === 1 ? 'file' : 'files'} to read` : `${num(w.count)} ${w.count === 1 ? 'scene needs' : 'scenes need'} pictures`)
  async function save(f: () => Promise<unknown>) { wrong = note = ''; try { await f(); app.refreshJobs() } catch (e) { wrong = (e as Error).message } }
  const change = (c: Partial<Schemas['Settings']>) => save(async () => { set = await api.change<Schemas['Settings']>('/settings', c) })
  api.get<Schemas['Settings']>('/settings').then(s => (set = s)).catch(e => (wrong = e.message))
  const DONE: Record<string, string> = { scan: 'Looked for files', read: 'Read', pictures: 'Picture work finished', lookup: 'Looked up details', fill: 'Filled in details', link: 'Linked scenes', find: 'Found details', categories: 'Sorted tags' }
  const secs = (s: number) => (s < 10 ? s.toFixed(1) : Math.round(s).toString()) + ' s'
  const ready = (r: Schemas['Running']) => [...new Set(r.parts.filter(p => p.seconds != null && p.name !== 'moments').map(p => p.name))]
  const steps = (d: Schemas['Done']) => (d.kind === 'pictures' && d.parts.some(p => p.seconds != null && p.name !== 'moments') ? 'Made together · ' : '') + d.parts.map(p => p.name === 'moments' && p.note ? `${p.note} moments ready` : p.seconds != null ? `${p.name} ${d.kind === 'pictures' ? 'ready after ' : ''}${secs(p.seconds)}` : `${p.name} ${p.note ?? 'skipped'}`).join(' · ')
  const make = () => save(async () => { const n = (await api.post<Schemas['HowMany']>('/scenes/make-pictures', {})).scenes; note = n ? `${num(n)} ${n === 1 ? 'scene gets its' : 'scenes get their'} pictures, after anything new` : 'Every scene has its pictures' })
</script>
{#snippet flip(label: string, help: string, on: boolean, f: (v: boolean) => void)}<div class="set1"><div><h3>{label}</h3>{#if help}<p>{help}</p>{/if}</div><button class="flip" role="switch" aria-checked={on} aria-label={label} onclick={() => f(!on)}><i></i></button></div>{/snippet}
<h2>Background work</h2>
{#if wrong || app.jobsError}<p class="wrong" role="alert">{wrong || app.jobsError}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if jobs && set}
  <div class="sets">
    <div class="set1 tall"><div class="lines" aria-live="polite">
      {#each jobs.running as r (r.id)}
        <div><span><b>{r.kind === 'pictures' && !r.pictures ? 'Preparing pictures' : DOING[r.kind] ?? r.kind}</b>
          {#if r.name}<small class="path">{r.name}</small>{/if}
          {#if r.done != null}<small>{Math.round(r.done * 100)}%</small>{/if}
          {#if r.kind === 'pictures' && r.pictures}
            {#each ready(r) as part (part)}<small>{part} ready</small>{/each}
            {#if r.pictures.moments_total}<small>{num(r.pictures.moments_made)} of {num(r.pictures.moments_total)} moments ready</small>{/if}
          {/if}
        </span></div>
      {/each}
      {#each jobs.waiting as w (w.kind)}<div><span><small>{waits(w)}</small></span></div>{/each}
      {#if !jobs.running.length && !jobs.waiting.length}<div><span><b>Nothing to do</b></span></div>{/if}
    </div></div>
    {@render flip('Pause', 'What is being done now is finished first.', set.paused, v => change({ paused: v }))}
    {#if jobs.failed_total}<div class="set1 tall"><div><h3>{num(jobs.failed_total)} didn't work</h3></div>
      <details><summary>Show which</summary><div class="lines">{#each jobs.failed as f (f.id)}<div><span><b class="path">{f.name ?? DOING[f.kind]}</b><small>{f.error}</small></span></div>{/each}</div></details>
      <div class="buttons"><button class="do" onclick={() => save(() => api.post('/jobs/retry', {}))}>Try again</button><button class="do" onclick={() => save(() => api.delete('/jobs/failed'))}>Forget them</button></div></div>{/if}
  </div>
  {#if jobs.recent.length}<h2>Recently done</h2>
  <div class="sets"><div class="set1 tall"><div class="lines done1">{#each jobs.recent.slice(0, 12) as d, i (i)}<div><span><b>{d.kind === 'pictures' && !d.ok ? 'Picture work' : DONE[d.kind] ?? d.kind}{#if !d.ok}<em> · didn't work</em>{/if}</b>{#if d.name}<small class="path">{d.name}</small>{/if}{#if d.parts.length}<small>{steps(d)}</small>{/if}</span><time>{secs(d.seconds)}</time></div>{/each}</div>
    <a class="lnk" href="#/settings/log">The whole log</a></div></div>{/if}
  <h2>Pictures</h2>
  <div class="sets">
    {@render flip('Previews of scenes', 'Played under the mouse. About 1 MB each.', set.previews, v => change({ previews: v }))}
    {@render flip('Pictures for the timeline', '', set.sprites, v => change({ sprites: v }))}
    <div class="set1"><div><h3>Make what is missing</h3><p>For scenes that were here before.</p></div><button class="do" onclick={make}>Make them</button></div>
    <div class="set1 tall"><div><h3>Use the computer</h3><p>Playing a video and other programs always come first.</p></div><div class="seg" role="group" aria-label="Use the computer">{#each [['low', 'Gently'], ['half', 'Normally'], ['all', 'Fully']] as const as [v, t] (v)}<button aria-pressed={set.power === v} onclick={() => change({ power: v })}>{t}</button>{/each}</div></div>
    {@render flip('Only at night', 'Makes pictures between 1 and 7 o’clock.', set.night_only, v => change({ night_only: v }))}
  </div>
{/if}
