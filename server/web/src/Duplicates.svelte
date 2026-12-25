<script lang="ts">
  import { untrack } from 'svelte'
  import { api, picture, type Schemas } from './lib/api'
  import { word } from './lib/conditions'
  import { bytes, day, lines, num, time, together } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Files that are there more than once, side by side, and which to keep. It only says so. */
  type Kind = 'same' | 'alike' | 'other_length'
  const KINDS: [Kind, string, string, string][] = [
    ['same', 'Same file', 'Exactly the same file, in more than one place.', 'No file is there twice.'],
    ['alike', 'Look alike', 'The pictures look alike and they are as long. Often one video in two qualities.', 'No two videos look alike.'],
    ['other_length', 'Other length', 'The pictures look alike, but the length doesn’t agree. Often a cut version, so look closely.', 'No videos look alike at another length.'],
  ]
  const DIFFER: [number, string][] = [[0, 'Strict'], [4, 'Normal'], [8, 'Loose']], PAGE = 20
  const kind = $derived<Kind>(KINDS.find(k => k[0] === app.path[2])?.[0] ?? 'same')
  let differ = $state(4), got = $state.raw<Schemas['Duplicates'] | null>(null), wrong = $state(''), busy = $state(false), asked = 0
  async function read(more = false) {
    const mine = ++asked; busy = true
    try {
      const r = await api.get<Schemas['Duplicates']>(`/duplicates?kind=${kind}&differ=${differ}&limit=${PAGE}&offset=${more && got ? got.groups.length : 0}`)
      if (mine !== asked) return
      got = more && got ? { ...r, groups: [...got.groups, ...r.groups] } : r; wrong = ''
    } catch (e) { if (mine === asked) wrong = (e as Error).message } finally { if (mine === asked) busy = false }
  }
  const WHY: Record<Schemas['Why'], string> = { resolution: 'the highest resolution', quality: 'the most detail for its codec', smaller: 'smaller at about the same quality', filled: 'the most filled in', plays: 'the one that plays now', first: 'here first' }
  const all = (g: Schemas['Group']) => g.scenes.flatMap(s => s.files.map(f => f.id))
  let done = $state<{ said: string; files: number[] | null } | null>(null)
  async function leave(files: number[] | null, on: boolean) {
    busy = true
    try { await api.post('/duplicates/leave', { ...(files ? { files } : {}), leave: on }); done = on && files ? { said: `${num(files.length)} files are left alone`, files } : null; await again() }
    catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  /** What is shown once more, as many as there were, so that the page stays where it is. */
  async function again() { const n = Math.min(100, Math.max(PAGE, got?.groups.length ?? 0)), mine = ++asked, r = await api.get<Schemas['Duplicates']>(`/duplicates?kind=${kind}&differ=${differ}&limit=${n}`); if (mine === asked) got = r }
  $effect(() => { kind; differ; untrack(() => { got = got && { ...got, groups: [] }; read() }) })
  const about = $derived(KINDS.find(k => k[0] === kind)!)
  const facts = (f: Schemas['DuplicateFile']) => [lines(f.height), time(f.duration), bytes(f.size), f.video_codec && word(f.video_codec), f.bit_rate ? `${(f.bit_rate / 1e6).toFixed(1)} Mbit/s` : null].filter(Boolean) as string[]
</script>
<div class="head"><a class="back" href="#/health"><Icon name="back" />Library health</a></div>
<div class="head"><h1>Duplicates</h1></div>
<p class="mock dp-lead">Videos you have more than once, and which one to keep. It is only a suggestion: nothing is changed or removed here.</p>
<div class="dp-pick">
  <div class="seg" role="group" aria-label="Which duplicates">{#each KINDS as [k, name] (k)}<button aria-pressed={kind === k} class:on={kind === k} onclick={() => (location.hash = '#/health/duplicates/' + k)}>{name}{#if got}<small>{num(got[k])}</small>{/if}</button>{/each}</div>
  {#if kind !== 'same'}<div class="seg dp-how" role="group" aria-label="How alike">{#each DIFFER as [d, name] (d)}<button aria-pressed={differ === d} class:on={differ === d} onclick={() => (differ = d)}>{name}</button>{/each}</div>{/if}
</div>
<p class="mock dp-about">{about[2]}{#if kind !== 'same' && got?.unknown}{' '}{num(got.unknown)} {got.unknown === 1 ? 'file has' : 'files have'} no usable fingerprint of {got.unknown === 1 ? 'its' : 'their'} pictures, so {got.unknown === 1 ? 'it' : 'they'} can’t be compared this way.{/if}</p>
{#if done}<div class="strip" role="status"><span>{done.said}</span><button class="do" disabled={busy} onclick={() => leave(done!.files, false)}>Undo</button><button class="ex" aria-label="Close" onclick={() => (done = null)}><Icon name="x" /></button></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if got && !busy && !wrong && !got[kind]}<p class="dp-none" role="status"><Icon name="check" />{about[3]}</p>{/if}
{#each got?.groups ?? [] as g, i (g.scenes[0].files[0].id + '-' + i)}{@const files = g.scenes.reduce((n, s) => n + s.files.length, 0)}
  <section class="dp-group" aria-label="{num(files)} files, {g.scenes[0].scene.title}">
    <div class="dp-top"><h2>{num(files)} files <small>{g.keep ? `Keeping one would free ${bytes(g.extra)}` : `${bytes(g.extra)} more than the largest alone`}</small></h2><button class="do" disabled={busy} onclick={() => leave(all(g), true)}>{kind === 'same' ? 'Keep them all' : 'Not duplicates'}</button></div>
    <div class="dp-list">{#each g.scenes as { scene: s, files: l } (s.id)}<article>
      <a class="dp-pic" href="#/scene/{s.id}" aria-label={s.title}>{#if s.cover}<img class:blur={device.sfw} src={picture(s.cover, 480)} alt="" loading="lazy" />{:else}<Icon name="film" />{/if}</a>
      <div><a class="dp-title" href="#/scene/{s.id}">{s.title}</a><small>{[s.studio?.name, day(s.date), s.performers.length ? together(s.performers.map(p => p.name)) : ''].filter(Boolean).join(' · ')}</small></div>
      {#each l as f (f.id)}<div class="dp-file" class:keep={f.id === g.keep}>{#if f.id === g.keep}<p class="dp-keep"><Icon name="check" /><span><b>Keep this one</b>{#if g.why.length}<small>It is {together(g.why.map(w => WHY[w]))}.</small>{/if}</span></p>{/if}<p>{#each facts(f) as x (x)}<b>{x}</b>{/each}</p><small class="dp-path">{f.library}{f.folder ? ` / ${f.folder.replaceAll('/', ' / ')}` : ''} / {f.name}</small>{#if l.length > 1}<small>{f.plays ? 'This is the one that plays' : 'Another file of this scene'}</small>{/if}</div>{/each}
    </article>{/each}</div>
  </section>{/each}
{#if got && got.groups.length < got[kind] && got.groups.length}<button class="every" disabled={busy} onclick={() => read(true)}>Show more</button>{/if}
{#if got?.left}<p class="mock dp-left">{num(got.left)} {got.left === 1 ? 'pair is' : 'pairs are'} left alone. <button class="lnk" disabled={busy} onclick={() => leave(null, false)}>Bring {got.left === 1 ? 'it' : 'them'} back</button></p>{/if}
<style>
  .dp-top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 8px 16px; margin-bottom: 12px; }
  .dp-left { margin-top: 18px; }
  .dp-file.keep { padding: 10px 12px; border-radius: calc(12px * var(--rs)); background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .dp-file .dp-keep { flex-wrap: nowrap; gap: 8px; }
  .dp-keep :global(svg) { flex: none; width: 18px; height: 18px; margin-top: 1px; color: var(--accent); }
  .dp-lead { max-width: 640px; margin: -4px 0 16px; }
  .dp-pick { display: flex; flex-wrap: wrap; gap: 10px 16px; margin-bottom: 14px; }
  .dp-pick .seg { flex: 0 1 460px; }
  .dp-pick .dp-how { flex: 0 1 280px; }
  .dp-pick small { margin-left: 6px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .dp-pick .on small { color: inherit; }
  .dp-about { max-width: 640px; margin: 0 0 18px; }
  .dp-none { display: flex; gap: 10px; align-items: center; color: var(--dim); }
  .dp-none :global(svg) { width: 18px; height: 18px; color: #8fdfb0; }
  .dp-group { margin-bottom: 14px; padding: 14px 16px 16px; border-radius: calc(16px * var(--rs)); background: var(--up); }
  .dp-group h2 { font-size: 16px; }
  .dp-group h2 small { margin-left: 8px; color: var(--dim); font-weight: 450; }
  .dp-list { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 16px; }
  article { display: grid; align-content: start; gap: 8px; min-width: 0; }
  article small { display: block; color: var(--dim); }
  .dp-pic { display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; border-radius: calc(12px * var(--rs)); background: var(--bg2); }
  .dp-pic img { width: 100%; height: 100%; object-fit: cover; }
  .dp-pic img.blur { filter: blur(24px); }
  .dp-title { font-weight: 600; }
  .dp-file { display: grid; gap: 4px; }
  .dp-file p { display: flex; flex-wrap: wrap; gap: 2px 10px; font-variant-numeric: tabular-nums; }
  .dp-file b { font-weight: 550; }
  .dp-path { overflow-wrap: anywhere; }
  @media (max-width: 760px) { .dp-list { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; } .dp-group { padding: 12px; } }
</style>
