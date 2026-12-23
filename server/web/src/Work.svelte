<script lang="ts">
  import { api, picture, type Schemas } from './lib/api'
  import { ago, num } from './lib/format'
  import { app } from './lib/state.svelte'
  /** What happens in the background, and how much it may do. */
  const jobs = $derived(app.jobs)
  let set = $state<Schemas['Settings'] | null>(null), wrong = $state(''), note = $state('')
  const DOING: Record<string, string> = { scan: 'Looking for files', read: 'Reading', pictures: 'Making pictures', lookup: 'Looking up details', fill: 'Filling in details', link: 'Linking scenes', find: 'Finding details', stash: 'Copying from Stash', plugin: 'Plugin work' }
  const waits = (w: Schemas['Waiting']) => w.only === 'cards' ? `${num(w.count)} ${w.count === 1 ? 'scene' : 'scenes'} to make small moment pictures for` : (['scan', 'lookup', 'fill', 'link', 'find'].includes(w.kind) ? DOING[w.kind] : w.kind === 'read' ? `${num(w.count)} ${w.count === 1 ? 'file' : 'files'} to read` : `${num(w.count)} ${w.count === 1 ? 'scene needs' : 'scenes need'} pictures`)
  async function save(f: () => Promise<unknown>) { wrong = note = ''; try { await f(); app.refreshJobs() } catch (e) { wrong = (e as Error).message } }
  const change = (c: Partial<Schemas['Settings']>) => save(async () => { set = await api.change<Schemas['Settings']>('/settings', c) })
  api.get<Schemas['Settings']>('/settings').then(s => (set = s)).catch(e => (wrong = e.message))
  // Other computers that take plugins' heavy jobs. A machine joins with a setup line that works once, run on it.
  let machines = $state<Schemas['Worker'][]>([]), machine = $state(''), made = $state<Schemas['Joining'] | null>(null)
  const line = (j: Schemas['Joining']) => `curl -fsSL ${location.origin}${j.path} | sh`
  // A line with this computer's own name in it would only work here.
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)
  const system = (w: Schemas['Worker']) => { const s = w.system as { os?: string; arch?: string; gpu?: string | null }; return s.os ? [s.os[0].toUpperCase() + s.os.slice(1), s.arch, s.gpu ?? 'no graphics card'].join(', ') : '' }
  const status = (w: Schemas['Worker']) => !w.joined ? 'Waiting for its setup line to run' : w.asleep ? `${w.waking ?? 'Asleep or off'} · seen ${ago(w.seen_at!)}` : w.job ? 'Working on a job' : `${w.state ?? 'Joined'} · ${w.seen_at ? `seen ${ago(w.seen_at)}` : 'not seen yet'}`
  const readMachines = async () => { machines = await api.get<Schemas['Worker'][]>('/workers') }
  readMachines().catch(e => (wrong = e.message))
  // One falls asleep without telling, so ask now and then. A failed question leaves what was there.
  $effect(() => { const t = setInterval(() => readMachines().catch(() => {}), 15_000); return () => clearInterval(t) })
  const addMachine = () => save(async () => { made = await api.post<Schemas['Joining']>('/workers', { name: machine }); machine = ''; await readMachines() })
  const again = (w: Schemas['Worker']) => save(async () => { made = await api.post<Schemas['Joining']>(`/workers/${w.id}/join`, {}) })
  const removeMachine = (w: Schemas['Worker']) => save(async () => { await api.delete(`/workers/${w.id}`); if (made?.id === w.id) made = null; await readMachines(); note = `${w.name} was removed` })
  const DONE: Record<string, string> = { scan: 'Looked for files', read: 'Read', pictures: 'Picture work finished', lookup: 'Looked up details', fill: 'Filled in details', link: 'Linked scenes', find: 'Found details', categories: 'Sorted tags', stash: 'Copied from Stash', plugin: 'Plugin work finished' }
  const secs = (s: number) => (s < 10 ? s.toFixed(1) : Math.round(s).toString()) + ' s'
  const ready = (r: Schemas['Running']) => [...new Set(r.parts.filter(p => p.seconds != null && p.name !== 'moments').map(p => p.name))]
  const steps = (d: Schemas['Done']) => (d.kind === 'pictures' && d.parts.some(p => p.seconds != null && p.name !== 'moments') ? 'Made together · ' : '') + d.parts.map(p => p.name === 'moments' && p.note ? `${p.note} moments ready` : p.seconds != null ? `${p.name} ${d.kind === 'pictures' ? 'ready after ' : ''}${secs(p.seconds)}` : `${p.name} ${p.note ?? 'skipped'}`).join(' · ')
  // Work of one kind is shown together: how far along it is as a bar, and what is being done now under it.
  type Batch = { kind: string; only: string | null; waiting: number; done: number; running: Schemas['Running'][]; shown: Schemas['Running'][] }
  // Between two pieces nothing runs for a moment: the last one stays until the next takes its place, so nothing jumps.
  const lastSeen = new Map<string, Schemas['Running'][]>()
  const batches = $derived.by(() => {
    const m = new Map<string, Batch>(), at = (kind: string, only?: string | null) => { const k = kind + ':' + (only ?? ''); return m.get(k) ?? m.set(k, { kind, only: only ?? null, waiting: 0, done: 0, running: [], shown: [] }).get(k)! }
    for (const w of jobs?.waiting ?? []) Object.assign(at(w.kind, w.only), { waiting: w.count, done: w.done })
    for (const r of jobs?.running ?? []) at(r.kind, r.only).running.push(r)
    for (const [k, b] of m) {
      if (b.running.length) lastSeen.set(k, b.shown = b.running)
      else if (b.waiting && b.done) b.shown = lastSeen.get(k) ?? []
    }
    for (const k of [...lastSeen.keys()]) if (!m.has(k)) lastSeen.delete(k)
    return [...m.values()]
  })
  const total = (b: Batch) => b.done + b.waiting + b.running.length
  // A running one counts by how far it is, so the bar moves while it works.
  const part = (r: Schemas['Running']) => r.done ?? (r.pictures?.moments_total ? r.pictures.moments_made / r.pictures.moments_total : 0)
  const share = (b: Batch) => total(b) > 1 ? (b.done + b.running.reduce((n, r) => n + part(r), 0)) / total(b) : b.running[0]?.done ?? null
  const title = (b: Batch) => b.only === 'cards' ? 'Making small moment pictures' : b.kind === 'pictures' ? (b.running.length && !b.running.some(r => r.pictures) ? 'Preparing pictures' : 'Making pictures') : DOING[b.kind] ?? b.kind
  const UNIT: Record<string, [string, string]> = { read: ['file', 'files'], pictures: ['scene', 'scenes'] }
  const counted = (b: Batch) => { const n = total(b), u = UNIT[b.kind]; return u ? `${num(b.done)} of ${num(n)} ${n === 1 ? u[0] : u[1]}` : `${num(b.done)} of ${num(n)}` }
  const make = () => save(async () => { const n = (await api.post<Schemas['HowMany']>('/scenes/make-pictures', {})).scenes; note = n ? `${num(n)} ${n === 1 ? 'scene gets its' : 'scenes get their'} pictures, after anything new` : 'Every scene has its pictures' })
</script>
{#snippet flip(id: string, label: string, help: string, on: boolean, f: (v: boolean) => void)}<div class="set1" id="s-{id}"><div><h3>{label}</h3>{#if help}<p>{help}</p>{/if}</div><button class="flip" role="switch" aria-checked={on} aria-label={label} onclick={() => f(!on)}><i></i></button></div>{/snippet}
<h2>Background work</h2>
{#if wrong || app.jobsError}<p class="wrong" role="alert">{wrong || app.jobsError}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if jobs && set}
  <div class="sets">
    <div class="set1 tall"><div class="lines" aria-live="polite">
      {#each batches as b (b.kind + ':' + b.only)}
        {@const f = share(b)}
        <div class="batch"><span>
          <b>{title(b)}{#if total(b) > 1 && (b.running.length || b.done)}<small class="count">{counted(b)}</small>{:else if b.running[0]?.done != null}<small class="count">{Math.round(b.running[0].done * 100)}%</small>{/if}</b>
          {#if b.running.length || b.done}<i class="meter" class:busy={f == null} role="progressbar" aria-label={title(b)} aria-valuemin={0} aria-valuemax={100} aria-valuenow={f == null ? undefined : Math.round(f * 100)}><i style:width={f == null ? null : `${Math.max(f * 100, 1.5)}%`}></i></i>{/if}
          {#if !b.running.length}<small>{waits({ kind: b.kind, only: b.only, count: b.waiting, done: b.done })}</small>{/if}
          {#each b.shown as r (r.id)}<span class="now" class:flat={r.kind !== 'pictures' && !r.cover && !r.glimpse} class:seen={r.glimpse}>
            <!-- A plugin's own picture of what it is doing: the old one stays until the new one has loaded. -->
            {#if r.glimpse}<span class="pic glimpse"><img src={r.glimpse} alt={r.note ?? 'What it is working on'} /></span>
            {:else if r.kind === 'pictures' || r.cover}<span class="pic">{#if r.cover}<img src={picture(r.cover, 480)} alt="" decoding="async" />{/if}</span>{/if}
            <span class="what">{#if r.title}<b>{r.title}</b>{/if}{#if r.note}<b class="note">{r.note}</b>{/if}{#if r.name}<small class="path" title={r.name}>{r.name}</small>{/if}</span>
            <span class="how">
              {#if r.kind === 'pictures' && r.pictures}
                {#each ready(r) as part (part)}<small>{part} ready</small>{/each}
                {#if r.pictures.moments_total}<small>{num(r.pictures.moments_made)} of {num(r.pictures.moments_total)} moments ready</small>{/if}
              {/if}
              {#if r.files != null}<small>{num(r.files)} files looked at</small>{/if}
            </span>
          </span>{/each}
        </span></div>
      {/each}
      {#if !batches.length || batches.every(b => !b.running.length && !b.waiting)}<div><span><b>Nothing to do</b></span></div>{/if}
    </div></div>
    {@render flip('pause', 'Pause', 'What is being done now is finished first.', set.paused, v => change({ paused: v }))}
    {#if jobs.failed_total}<div class="set1 tall"><div><h3>{num(jobs.failed_total)} didn't work</h3></div>
      <details><summary>Show which</summary><div class="lines">{#each jobs.failed as f (f.id)}<div><span><b class="path">{f.name ?? DOING[f.kind]}</b><small>{f.error}</small></span></div>{/each}</div></details>
      <div class="buttons"><button class="do" onclick={() => save(() => api.post('/jobs/retry', {}))}>Try again</button><button class="do" onclick={() => save(() => api.delete('/jobs/failed'))}>Forget them</button></div></div>{/if}
  </div>
  {#if jobs.recent.length}<h2>Recently done</h2>
  <div class="sets"><div class="set1 tall"><div class="lines done1">{#each jobs.recent.slice(0, 12) as d, i (i)}<div><span><b>{d.kind === 'pictures' && !d.ok ? 'Picture work' : DONE[d.kind] ?? d.kind}{#if !d.ok}<em> · didn't work</em>{/if}</b>{#if d.name}<small class="path">{d.name}</small>{/if}{#if d.parts.length}<small>{steps(d)}</small>{/if}</span><time>{secs(d.seconds)}</time></div>{/each}</div>
    <a class="lnk" href="#/settings/log">The whole log</a></div></div>{/if}
  <h2>Pictures</h2>
  <div class="sets">
    {@render flip('previews', 'Previews of scenes', 'Played under the mouse. About 1 MB each.', set.previews, v => change({ previews: v }))}
    {@render flip('sprites', 'Pictures for the timeline', '', set.sprites, v => change({ sprites: v }))}
    <div class="set1" id="s-make"><div><h3>Make what is missing</h3><p>For scenes that were here before.</p></div><button class="do" onclick={make}>Make them</button></div>
    <div class="set1 tall" id="s-power"><div><h3>Use the computer</h3><p>Playing a video and other programs always come first.</p></div><div class="seg" role="group" aria-label="Use the computer">{#each [['low', 'Gently'], ['half', 'Normally'], ['all', 'Fully']] as const as [v, t] (v)}<button aria-pressed={set.power === v} onclick={() => change({ power: v })}>{t}</button>{/each}</div></div>
    {@render flip('night', 'Only at night', 'Makes pictures between 1 and 7 o’clock.', set.night_only, v => change({ night_only: v }))}
  </div>
  <h2>Worker machines</h2>
  <div class="sets">
    <div class="set1 tall" id="s-machines"><div><h3>Other computers</h3><p>They take plugins' heavy jobs, such as ones for a graphics card. Each plugin picks the machines it uses.</p></div>
      {#if machines.length}<div class="lines">{#each machines as w (w.id)}<div class="wrap1"><span><b>{w.name}</b><small>{status(w)}</small>{#if system(w)}<small>{system(w)}</small>{/if}{#if w.wakes}<small>Alcova wakes it when a job needs it</small>{/if}</span><span class="buttons"><button class="do" onclick={() => again(w)}>Set up again</button><button class="do" onclick={() => removeMachine(w)}>Remove</button></span></div>{/each}</div>{/if}
      <form class="mkkey" onsubmit={e => { e.preventDefault(); addMachine() }}><input aria-label="Name" placeholder="Name" required bind:value={machine} /><button class="do">Add worker machine</button></form>
      {#if made}<div class="mock" role="status"><p>On {made.name}, run this in a terminal within 10 minutes. It works once:</p><code class="key1">{line(made)}</code>{#if local}<p>This page was opened as {location.hostname}, which only works on this computer: open Alcova by its address on the network to get a line for another one.</p>{/if}</div>{/if}
    </div>
  </div>
{/if}
