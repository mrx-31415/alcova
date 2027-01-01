<script lang="ts">
  import { api, picture, type Schemas } from './lib/api'
  import PluginCant from './PluginCant.svelte'
  import { ago, bytes, num } from './lib/format'
  import { SYSTEMS, line, local, system, type System } from './lib/machines'
  import { app } from './lib/state.svelte'
  import { demo } from './lib/demo.svelte'
  import { startHelp, tried } from './lib/tour.svelte'
  import RemakeClips from './RemakeClips.svelte'
  /** What happens in the background, and how much it may do. */
  const jobs = $derived(demo.work?.jobs ?? app.jobs)
  const LENGTHS = [6, 10, 15, 20]
  let real = $state<Schemas['Settings'] | null>(null), wrong = $state(''), note = $state('')
  // Help shows an example, and what is tried there is only tried.
  const set = $derived(real && demo.work ? { ...real, ...demo.work.set } : real)
  const DOING: Record<string, string> = { scan: 'Looking for files', read: 'Reading', pictures: 'Making pictures', lookup: 'Looking up details', fill: 'Filling in details', link: 'Linking scenes', find: 'Finding details', stash: 'Copying from Stash', folders: 'Moving files', plugin: 'Plugin work' }
  // What a plugin does, by its task: while it works, for one that is done, what it is done to, and what waits.
  const TASKS: Record<string, { doing: string; did: string; failed: string; unit: [string, string]; waits: string }> = {
    moments: { doing: 'is going through videos', did: 'went through a video', failed: "couldn't go through a video", unit: ['scene', 'scenes'], waits: 'to go through' },
    'frame-embeddings': { doing: 'is indexing what videos look like', did: 'indexed a video', failed: "couldn't index a video", unit: ['scene', 'scenes'], waits: 'to index' },
    'exact-moments': { doing: 'is indexing exact moments', did: 'indexed exact moments', failed: "couldn't index exact moments", unit: ['scene', 'scenes'], waits: 'with moments to index' },
    'picture-answers': { doing: 'is looking at pictures', did: 'looked at a picture', failed: "couldn't look at a picture", unit: ['picture', 'pictures'], waits: 'to look at' },
    'portrait-clip': { doing: 'is making moving portraits', did: 'made a moving portrait', failed: "couldn't make a moving portrait", unit: ['performer', 'performers'], waits: 'to make a moving portrait for' },
    learning: { doing: 'is learning from answers', did: 'learned from answers', failed: "couldn't go on learning", unit: ['thing', 'things'], waits: 'to learn' },
    'exam-pictures': { doing: 'is choosing pictures for an exam', did: 'chose pictures for an exam', failed: "couldn't choose pictures for an exam", unit: ['exam', 'exams'], waits: 'to choose pictures for' },
    'better-picture': { doing: 'is making pictures sharper', did: 'made a picture sharper', failed: "couldn't make a picture sharper", unit: ['picture', 'pictures'], waits: 'to make sharper' },
    training: { doing: 'is training its model', did: 'finished training its model', failed: "couldn't go on training its model", unit: ['training', 'trainings'], waits: 'for when nothing else has to be done' },
    trial: { doing: 'is trying how fast it is', did: 'tried how fast it is', failed: "couldn't try how fast it is", unit: ['try', 'tries'], waits: 'to do' },
    recommendations: { doing: 'is finding recommendations', did: 'found recommendations', failed: "couldn't find recommendations", unit: ['person', 'people'], waits: 'to find recommendations for' },
  }
  // For a task this page has no words for, it says at least whose it is.
  const OTHER = { doing: 'is working', did: 'finished a job', failed: "couldn't finish a job", unit: ['job', 'jobs'] as [string, string], waits: 'to do' }
  const of = (by: Schemas['By'] | null | undefined) => by ? { name: by.name, ...(TASKS[by.task] ?? OTHER) } : null
  const left = (s: number) => s < 60 ? 'under a minute left' : s < 5400 ? `about ${Math.round(s / 60)} min left` : `about ${Math.round(s / 3600)} h left`
  const length = (s: number) => s < 90 ? secs(s) : s < 5400 ? `${Math.floor(s / 60)} min ${Math.round(s % 60)} s` : `${(s / 3600).toFixed(1)} h`
  const link = (x: { scene?: number | null; performer?: number | null }) => x.scene ? '#/scene/' + x.scene : x.performer ? '#/performer/' + x.performer : null
  const HELD: Record<NonNullable<Schemas['Waiting']['held']>, string> = { off: 'The plugin is off, so they wait.', no_machine: 'No machine is chosen to do this, so they wait.', asleep: 'The machine that does this is asleep or off, so they wait.', cant_start: 'The plugin can’t start, so they wait.' }
  // How far a plugin is comes without a sign that something changed, so ask while one works.
  $effect(() => { if (!jobs?.running.some(r => r.by)) return; const t = setInterval(() => { if (!document.hidden) app.refreshJobs() }, 2000); return () => clearInterval(t) })
  const waits = (w: Schemas['Waiting']) => of(w.by) ? `${num(w.count)} ${of(w.by)!.unit[w.count === 1 ? 0 : 1]} ${of(w.by)!.waits}` : w.only === 'leave' ? 'Moving for good from Stash' : w.only === 'plan' ? 'Finding what Stash made already' : w.only === 'early' ? 'Reading Stash' : w.kind === 'stash' && w.only === 'pictures' ? 'Covers and photos from Stash' : w.only === 'cards' ? `${num(w.count)} ${w.count === 1 ? 'scene' : 'scenes'} to make small moment pictures for` : w.only === 'covers' ? 'After other work on pictures' : w.only === 'clips' ? `${num(w.count)} ${w.count === 1 ? 'scene' : 'scenes'} to make moment clips for` : (['scan', 'lookup', 'fill', 'link', 'find'].includes(w.kind) ? DOING[w.kind] : w.kind === 'read' ? `${num(w.count)} ${w.count === 1 ? 'file' : 'files'} to read` : `${num(w.count)} ${w.count === 1 ? 'scene needs' : 'scenes need'} pictures`)
  async function save(f: () => Promise<unknown>) { if (demo.work) return tried(); wrong = note = ''; try { await f(); app.refreshJobs() } catch (e) { wrong = (e as Error).message } }
  const change = (c: Partial<Schemas['Settings']>) => demo.work ? demo.work.change(c) : save(async () => { real = await api.change<Schemas['Settings']>('/settings', c) })
  api.get<Schemas['Settings']>('/settings').then(s => (real = s)).catch(e => (wrong = e.message))
  // Other computers that take plugins' heavy jobs. A machine joins with a setup line that works once, run on it.
  let machines = $state<Schemas['Worker'][]>([]), machine = $state(''), made = $state<Schemas['Joining'] | null>(null), on = $state<System>('linux')
  const status = (w: Schemas['Worker']) => !w.joined ? 'Waiting for its setup line to run' : w.asleep ? `${w.waking ?? 'Asleep or off'} · seen ${ago(w.seen_at!)}` : `Awake · ${w.job ? 'working on a job' : w.state ?? 'joined'}`
  // How busy this server is, and each machine: they say it every ten seconds, as a mean over the last minute.
  let load = $state<Schemas['MachineLoad'] | null>(null)
  const readMachines = async () => { const [m, h] = await Promise.all([api.get<Schemas['Worker'][]>('/workers'), api.get<Schemas['ServerLoad']>('/server/load')]); machines = m; load = h.load ?? null }
  const meters = (l: Schemas['MachineLoad']) => [
    { name: 'Processor', part: l.cpu, says: '' }, { name: 'Memory', part: l.memory_total ? l.memory_used / l.memory_total : 0, says: `${bytes(l.memory_used)} of ${bytes(l.memory_total)}` },
    ...(l.gpu ? [{ name: 'Graphics card', part: l.gpu.busy, says: '' }, { name: 'Card memory', part: l.gpu.memory_total ? l.gpu.memory_used / l.gpu.memory_total : 0, says: `${bytes(l.gpu.memory_used)} of ${bytes(l.gpu.memory_total)}` }] : []),
  ]
  readMachines().catch(e => (wrong = e.message))
  // One falls asleep without telling, so ask now and then. A failed question leaves what was there.
  $effect(() => { const t = setInterval(() => { if (!document.hidden) readMachines().catch(() => {}) }, 5000); return () => clearInterval(t) })
  const addMachine = () => save(async () => { made = await api.post<Schemas['Joining']>('/workers', { name: machine }); machine = ''; await readMachines() })
  const again = (w: Schemas['Worker']) => save(async () => { on = SYSTEMS.find(s => s[0] === (w.system as { os?: string }).os)?.[0] ?? on; made = await api.post<Schemas['Joining']>(`/workers/${w.id}/join`, {}) })
  const removeMachine = (w: Schemas['Worker']) => save(async () => { await api.delete(`/workers/${w.id}`); if (made?.id === w.id) made = null; await readMachines(); note = `${w.name} was removed` })
  const DONE: Record<string, string> = { scan: 'Looked for files', read: 'Read', pictures: 'Picture work finished', lookup: 'Looked up details', fill: 'Filled in details', link: 'Linked scenes', find: 'Found details', categories: 'Sorted tags', stash: 'Copied from Stash', folders: 'Moved files', plugin: 'Plugin work finished' }
  const secs = (s: number) => (s < 10 ? s.toFixed(1) : Math.round(s).toString()) + ' s'
  const ready = (r: Schemas['Running']) => [...new Set(r.parts.filter(p => p.seconds != null && p.name !== 'moments').map(p => p.name))]
  const steps = (d: Schemas['Done']) => (d.kind === 'pictures' && d.parts.some(p => p.seconds != null && p.name !== 'moments') ? 'Made together · ' : '') + d.parts.map(p => p.name === 'moments' && p.note ? `${p.note} moments ready` : p.seconds != null ? `${p.name} ${d.kind === 'pictures' ? 'ready after ' : ''}${secs(p.seconds)}` : `${p.name} ${p.note ?? 'skipped'}`).join(' · ')
  // Work of one kind is shown together: how far along it is as a bar, and what is being done now under it.
  type Batch = { kind: string; only: string | null; by: ReturnType<typeof of>; raw?: Schemas['By'] | null; held?: Schemas['Waiting']['held']; cant?: Schemas['Waiting']['cant']; waiting: number; done: number; running: Schemas['Running'][]; shown: Schemas['Running'][] }
  // Between two pieces nothing runs for a moment: the last one stays until the next takes its place, so nothing jumps.
  const lastSeen = new Map<string, Schemas['Running'][]>()
  const batches = $derived.by(() => {
    const m = new Map<string, Batch>(), at = (kind: string, only?: string | null) => { const k = kind + ':' + (only ?? ''); return m.get(k) ?? m.set(k, { kind, only: only ?? null, by: null, waiting: 0, done: 0, running: [], shown: [] }).get(k)! }
    for (const w of jobs?.waiting ?? []) Object.assign(at(w.kind, w.only), { waiting: w.count, done: w.done, by: of(w.by), raw: w.by, held: w.held, cant: w.cant })
    for (const r of jobs?.running ?? []) { const b = at(r.kind, r.only); b.running.push(r); b.by ??= of(r.by) }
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
  const title = (b: Batch) => b.by ? b.running.length || !b.held ? `${b.by.name} ${b.by.doing}` : `${b.by.name} is waiting` : b.only === 'cards' ? 'Making small moment pictures' : b.only === 'covers' ? 'Making covers small, so pages fill at once' : b.only === 'clips' ? 'Making moment clips' : b.only === 'leave' ? 'Moving for good from Stash' : b.only === 'plan' ? 'Finding what Stash made already' : b.only === 'early' ? 'Reading Stash' : b.kind === 'stash' && b.only === 'pictures' ? 'Getting covers and photos from Stash' : b.kind === 'pictures' ? (b.running.length && !b.running.some(r => r.pictures) ? 'Preparing pictures' : 'Making pictures') : DOING[b.kind] ?? b.kind
  const UNIT: Record<string, [string, string]> = { read: ['file', 'files'], pictures: ['scene', 'scenes'] }
  const counted = (b: Batch) => { const n = total(b), u = b.by?.unit ?? UNIT[b.kind]; return u ? `${num(b.done)} of ${num(n)} ${n === 1 ? u[0] : u[1]}` : `${num(b.done)} of ${num(n)}` }
  const make = () => save(async () => { const n = (await api.post<Schemas['HowMany']>('/scenes/make-pictures', {})).scenes; note = n ? `${num(n)} ${n === 1 ? 'scene gets its' : 'scenes get their'} pictures, after anything new` : 'Every scene has its pictures' })
</script>
{#snippet flip(id: string, label: string, help: string, on: boolean, f: (v: boolean) => void)}<div class="set1" id="s-{id}"><div><h3>{label}</h3>{#if help}<p>{help}</p>{/if}</div><button class="flip" role="switch" aria-checked={on} aria-label={label} onclick={() => f(!on)}><i></i></button></div>{/snippet}
{#snippet busy(name: string, l: Schemas['MachineLoad'])}<span class="busy1" role="group" aria-label="How busy {name} is">{#each meters(l) as m (m.name)}<span><small>{m.name}<b>{Math.round(m.part * 100)}%</b></small><i class="meter" role="meter" aria-label={m.name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(m.part * 100)}><i style:width="{m.part * 100}%"></i></i>{#if m.says}<small>{m.says}</small>{/if}</span>{/each}</span>{/snippet}
<div class="h6"><h2>Background work</h2><button class="help6" aria-label="Help with background work" title="Help with background work" onclick={() => startHelp('work')}>?</button></div><p class="scope">For everyone on this server</p>
{#if wrong || app.jobsError}<p class="wrong" role="alert">{wrong || app.jobsError}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if jobs && set}
  <div class="sets">
    <div class="set1 tall"><div class="lines" aria-live="polite">
      {#each batches as b (b.kind + ':' + b.only)}
        {@const f = share(b)}
        <div class="batch"><span>
          <b>{title(b)}{#if total(b) > 1 && (b.running.length || b.done)}<small class="count">{counted(b)}</small>{:else if b.running[0]?.done != null}<small class="count">{Math.round(b.running[0].done * 100)}%</small>{/if}</b>
          {#if b.running.length || b.done}<i class="meter" class:busy={f == null} role="progressbar" aria-label={title(b)} aria-valuemin={0} aria-valuemax={100} aria-valuenow={f == null ? undefined : Math.round(f * 100)}><i style:width={f == null ? null : `${Math.max(f * 100, 1.5)}%`}></i></i>{/if}
          {#if !b.running.length}<small>{waits({ kind: b.kind, only: b.only, count: b.waiting, done: b.done, by: b.raw ?? undefined })}</small>{/if}
          {#if b.cant && b.raw && !b.running.length}<PluginCant plugin={b.raw.plugin} name={b.raw.name} cant={b.cant} stays={b.raw.task === 'recommendations'} settings after={() => app.refreshJobs()} />
          {:else if b.held && !b.running.length && !set.paused}<small class="held">{HELD[b.held]} <a class="lnk" href="#/settings/plugins/{b.raw?.plugin}">{b.held === 'no_machine' ? 'Choose one' : 'Its settings'}</a></small>{/if}
          {#each b.only === 'covers' ? [] : b.shown as r (r.id)}<span class="now" class:flat={r.kind !== 'pictures' && !r.cover && !r.glimpse} class:seen={r.glimpse} class:by={!!r.by}>
            <!-- A plugin's own picture of what it is doing: the old one stays until the new one has loaded. -->
            {#if r.glimpse}<span class="pic glimpse"><img src={r.glimpse} alt={r.note ?? 'What it is working on'} /></span>
            {:else if r.kind === 'pictures' || r.cover}<span class="pic" class:tallp={!!r.performer}>{#if r.cover}<img src={picture(r.cover, 480)} alt="" decoding="async" />{/if}</span>{/if}
            <span class="what">{#if r.title || r.by && r.name}{#if r.by && link(r)}<a href={link(r)}><b>{r.title ?? r.name}</b></a>{:else}<b>{r.title ?? r.name}</b>{/if}{/if}{#if r.note}<b class="note">{r.note}</b>{/if}{#if r.name && !r.by}<small class="path" title={r.name}>{r.name}</small>{/if}
              {#if r.by}<small>{[r.done != null ? `${Math.round(r.done * 100)}%` : '', r.left != null ? left(r.left) : '', r.machine ? `on ${r.machine}` : 'on this server'].filter(Boolean).join(' · ')}</small>{/if}</span>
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
    {#if jobs.failed_total}<div class="set1 tall" id="s-failed"><div><h3>{num(jobs.failed_total)} didn't work</h3></div>
      <details><summary>Show which</summary><div class="lines">{#each jobs.failed as f (f.id)}<div><span><b class="path">{of(f.by) ? `${of(f.by)!.name} ${of(f.by)!.failed}` : f.name ?? DOING[f.kind]}</b>{#if f.by && (f.title ?? f.name)}{#if link(f)}<a class="lnk subj" href={link(f)}>{f.title ?? f.name}</a>{:else}<small class="subj">{f.title ?? f.name}</small>{/if}{/if}<small>{f.error}</small></span></div>{/each}</div></details>
      <div class="buttons"><button class="do" onclick={() => save(() => api.post('/jobs/retry', {}))}>Try again</button><button class="do" onclick={() => save(() => api.delete('/jobs/failed'))}>Forget them</button></div></div>{/if}
  </div>
  {#if jobs.recent.length}<h2>Recently done</h2>
  <div class="sets"><div class="set1 tall"><div class="lines done1">{#each jobs.recent.slice(0, 12) as d, i (i)}<div><span>{#if of(d.by)}<b>{of(d.by)!.name} {d.ok ? of(d.by)!.did : of(d.by)!.failed}</b>{#if d.title ?? d.name}{#if link(d)}<a class="lnk subj" href={link(d)}>{d.title ?? d.name}</a>{:else}<small class="subj">{d.title ?? d.name}</small>{/if}{/if}{#if d.result}<small class="got">{d.result[0].toUpperCase() + d.result.slice(1)}</small>{/if}<small>{d.machine ? `On ${d.machine}` : 'On this server'} · {ago(d.at)}</small>
      {:else}<b>{d.kind === 'pictures' && !d.ok ? 'Picture work' : d.only === 'leave' ? d.ok ? 'Moved for good from Stash' : 'Moving for good from Stash' : d.only === 'plan' ? 'Found what Stash made already' : d.only === 'early' ? 'Read Stash' : d.kind === 'stash' && d.only === 'pictures' ? 'Got covers and photos from Stash' : d.only === 'covers' ? 'Made covers small' : d.only === 'clips' ? 'Made moment clips' : DONE[d.kind] ?? d.kind}{#if !d.ok}<em> · didn't work</em>{/if}</b>{#if d.name}<small class="path">{d.name}</small>{/if}{#if d.only === 'leave' && d.result}<small>{d.result}</small>{/if}{#if d.kind === 'stash' && (d.only === 'leave' || !d.only) && app.me?.administrator}<a class="lnk subj" href="#/settings/stash">{d.ok ? 'See what came over' : 'See what happened'}</a>{/if}{/if}{#if d.parts.length}<small>{steps(d)}</small>{/if}</span><time>{length(d.seconds)}</time></div>{/each}</div>
    <a class="lnk" href="#/settings/system/log">The whole log</a></div></div>{/if}
  <h2>Pictures</h2>
  <div class="sets">
    {@render flip('previews', 'Previews of scenes', 'Played under the mouse. A little under 1 MB each.', set.previews, v => change({ previews: v }))}
    <div class="set1 tall" id="s-moment-length"><div><h3>Length of moment clips</h3><p>For clips made from now on. A second takes about 60 kB. A moment that ends sooner has a shorter clip.</p></div><div class="cliplen"><div class="seg" role="group" aria-label="Length of moment clips">{#each LENGTHS as n (n)}<button aria-pressed={set.moment_seconds === n} onclick={() => change({ moment_seconds: n })}>{n} s</button>{/each}</div>
      <label class="fld">Or<input type="number" inputmode="numeric" min="2" max="300" required aria-label="Seconds, from 2 to 300" value={set.moment_seconds} onchange={e => { const i = e.currentTarget; if (i.reportValidity()) change({ moment_seconds: i.valueAsNumber }) }} />seconds</label></div></div>
    <div class="set1 tall" id="s-whole-moments"><div><h3>Moments that last longer</h3><p>For those with an end time. All of a long one can be many minutes.</p></div><div class="seg" role="group" aria-label="Moments that last longer">{#each [[false, `First ${set.moment_seconds} s`], [true, 'All of it']] as const as [v, t] (v)}<button aria-pressed={set.whole_moments === v} onclick={() => change({ whole_moments: v })}>{t}</button>{/each}</div></div>
    {#if set.previews}<div class="set1 tall" id="s-remake-clips"><div><h3>Clips made before</h3><p>Those Alcova made with another length can be made again.</p></div>{#key `${set.moment_seconds} ${set.whole_moments}`}<RemakeClips settled={() => app.refreshJobs()} />{/key}</div>{/if}
    {@render flip('sprites', 'Pictures for the timeline', '', set.sprites, v => change({ sprites: v }))}
    <div class="set1" id="s-make"><div><h3>Make what is missing</h3><p>For scenes that were here before.</p></div><button class="do" onclick={make}>Make them</button></div>
    <div class="set1 tall" id="s-power"><div><h3>How hard may the server work?</h3><p>For previews, clips and timeline pictures. {{ low: 'At most a quarter of the processor: quiet, but it takes the longest', half: 'At most half of the processor', all: 'The whole processor while nothing else needs it' }[set.power]}. Playing a video and other programs always come first.</p></div><div class="seg" role="group" aria-label="How hard may the server work?">{#each [['low', 'Gently'], ['half', 'Normally'], ['all', 'Fully']] as const as [v, t] (v)}<button aria-pressed={set.power === v} onclick={() => change({ power: v })}>{t}</button>{/each}</div></div>
    {@render flip('night', 'Only at night', 'Makes pictures between 1 and 7 o’clock.', set.night_only, v => change({ night_only: v }))}
  </div>
  <h2>Machines</h2>
  <div class="sets">
    <div class="set1 tall" id="s-busy"><div><h3>This server</h3><p>How busy it is, over the last minute.</p></div>{#if load}{@render busy('this server', load)}{/if}</div>
    <div class="set1 tall" id="s-machines"><div><h3>Other computers</h3><p>They take plugins' heavy jobs, such as ones for a graphics card. Each plugin picks the machines it uses.</p></div>
      {#if machines.length}<div class="lines">{#each machines as w (w.id)}<div class="wrap1"><span><b>{w.name}</b><small>{status(w)}</small>{#if system(w)}<small>{system(w)}</small>{/if}{#if w.wakes}<small>Alcova wakes it when a job needs it</small>{/if}{#each w.folders as f (f.here)}<small class="path" class:held={f.found === false}>{f.found === false ? `Can't find ${f.there}, so files are copied` : f.found ? `Reads ${f.there} itself` : `Has ${f.there} itself, not checked yet`}</small>{/each}</span><span class="buttons"><button class="do" onclick={() => again(w)}>Set up again</button><button class="do" onclick={() => removeMachine(w)}>Remove</button></span>{#if w.load}{@render busy(w.name, w.load)}{/if}</div>{/each}</div>{/if}
      <form class="mkkey" onsubmit={e => { e.preventDefault(); addMachine() }}><input aria-label="Name" placeholder="Name" required bind:value={machine} /><button class="do">Add worker machine</button></form>
      {#if made}<div class="mock setup1" role="status"><div class="seg" role="group" aria-label="What {made.name} runs">{#each SYSTEMS as [v, t] (v)}<button aria-pressed={on === v} onclick={() => (on = v)}>{t}</button>{/each}</div><p>On {made.name}, run this in {on === 'windows' ? 'PowerShell' : 'a terminal'} within 10 minutes. It works once:</p><code class="key1">{line(made, on)}</code>{#if on !== 'linux'}<p>{on === 'macos' ? 'Mac workers are' : 'Windows workers are'} new and little tested. They work while you are logged in{on === 'macos' ? ', and need an Apple chip' : ''}. Not every plugin runs there yet.</p>{/if}{#if local}<p>This page was opened as {location.hostname}, which only works on this computer: open Alcova by its address on the network to get a line for another one.</p>{/if}</div>{/if}
    </div>
  </div>
{/if}
<style>
  .cliplen{display:grid;gap:10px}.cliplen input{width:84px}
</style>
