<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { colour, type Row } from './lib/acts'
  import { ago, time } from './lib/format'
  import { app } from './lib/state.svelte'
  import Icon from './Icon.svelte'
  /** Asks a plugin to look through this scene, and holds what it found until someone adds it or says no. */
  let { scene, frame, exact, seek, changed, ended, open = true, waits = $bindable(0), far = $bindable(null), rows = [], looking = $bindable(false), lit = $bindable(null), children }: { /** Someone can see it: pictures are only fetched then */ open?: boolean; /** How many wait for an answer */ waits?: number; /** How far it is while it looks */ far?: number | null; scene: number; /** Where the frame at a time is */ exact?: (t: number, exact: boolean) => string; /** What is in the video, for the colours */ rows?: Row[]; looking?: boolean; /** The one pointed at */ lit?: { label: string; from: number; to: number } | null; /** The timeline */ children?: Snippet; /** A picture near a time, as a style */ frame?: (t: number) => string; seek: (t: number) => void; changed: () => void; /** The plugin is done looking */ ended?: () => void } = $props()
  type Found = Schemas['FoundMoments']
  let f = $state<Found | null>(null), wrong = $state(''), busy = $state(false), off = $state<number[]>([]), run = $state<{ id: number; n: number } | null>(null), said = $state<number[]>([])
  $effect(() => { looking = f?.looking === 'waiting' || f?.looking === 'working' })
  $effect(() => { waits = f?.moments.length ?? 0; far = looking ? (f?.done ?? 0) : null })
  const chosen = $derived((f?.moments ?? []).filter(m => !off.includes(m.id)))
  const words = (n: number) => `${n} ${n === 1 ? 'moment' : 'moments'}`
  /** What the plugin isn't sure of is there, but not chosen. */
  function show(x: Found) { const had = new Set(untrack(() => f)?.moments.map(m => m.id)); off = [...untrack(() => off), ...x.moments.filter(m => !had.has(m.id) && m.sure != null && m.sure < 0.5).map(m => m.id)]; const was = untrack(() => f); f = x; if ((was?.looking === 'waiting' || was?.looking === 'working') && x.looking !== 'waiting' && x.looking !== 'working') ended?.() }
  async function ask(g: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await g() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const id = app.me?.made_by.find(m => m.kind === 'moments')?.plugin
  const at = `/scenes/${untrack(() => scene)}/found`
  // Opened from the list of what waits: that is what the page is about then.
  let box = $state<HTMLElement>()
  const first = async (x: Found) => { show(x); if (app.path[2] !== 'found') return; for (const ms of [0, 400, 1200]) { await new Promise(r => setTimeout(r, ms)); await tick(); if (scrolled) return; (box?.querySelector('ul') ?? box)?.scrollIntoView({ block: 'center' }) } }
  let scrolled = false
  $effect(() => { const f = () => (scrolled = true); addEventListener('wheel', f, { once: true, passive: true }); addEventListener('touchmove', f, { once: true, passive: true }); addEventListener('keydown', f, { once: true }); return () => { scrolled = true; removeEventListener('wheel', f); removeEventListener('touchmove', f); removeEventListener('keydown', f) } })
  $effect(() => { api.get<Found>(at).then(first, e => (wrong = (e as Error).message)) })
  $effect(() => { if (!looking) return; const t = setInterval(() => api.get<Found>(at).then(show, () => {}), 1000); return () => clearInterval(t) })
  const look = () => ask(async () => { run = null; said = []; show(await api.post<Found>(at + '/look', {})) })
  const add = () => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { add: chosen.map(m => m.id) }); said = []; run = r.run ? { id: r.run, n: r.added } : null; show(r.found); changed() })
  const no = (ids: number[]) => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { refuse: ids }); run = null; said = ids; show(r.found) })
  const undo = () => ask(async () => { if (run) { await api.post(`/runs/${run.id}/undo`, {}); run = null; show(await api.get<Found>(at)); changed() } else { const r = await api.post<Schemas['Answered']>(at, { reopen: said }); said = []; show(r.found) } })
  // The exact frame of each, one after the other: until then the closest small picture stands in.
  let shots = $state<Record<number, string>>({}), gone = false
  $effect(() => {
    const all = f?.moments ?? []
    if (!exact || !open || !all.length) return
    let stop = false
    void (async () => { for (const m of all) { if (stop || gone) return; if (untrack(() => shots[m.id])) continue; try { const a = await fetch(exact(Math.round((m.seconds + Math.min(2, ((m.end ?? m.seconds) - m.seconds) / 4)) * 10) / 10, true)); if (a.ok && !gone) shots[m.id] = URL.createObjectURL(await a.blob()) } catch { return } } })()
    return () => { stop = true }
  })
  $effect(() => () => { gone = true; for (const u of Object.values(untrack(() => shots))) URL.revokeObjectURL(u) })
  const paint = (label: string) => colour(rows.find(r => r.label === label))
  const point = (m: Schemas['FoundMoment'] | null) => (lit = m ? { label: m.label, from: m.seconds, to: m.end ?? m.seconds } : null)
</script>
{#if f?.plugin}
  <div class="found" aria-busy={looking} bind:this={box}>
    {#if looking}<div class="going"><p role="status">{f.looking === 'waiting' ? `Waiting for ${f.plugin}` : f.note || `${f.plugin} is scanning the video`}{#if f.done != null}, {Math.round(f.done * 100)}%{/if}</p><span class="bar1" class:busy={!f.done} role="progressbar" aria-label="How far it is" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(100 * (f.done ?? 0))}><i style="width:{100 * (f.done || 1)}%"></i></span></div>
    {:else if f.looking === 'failed'}<p class="wrong" role="alert">{f.plugin} couldn't scan this video: {f.error}</p>
    {:else if !f.at && !rows.length}<p class="say">{f.plugin} can go through this video and make a timeline of what happens when, with the moments worth keeping.</p>{/if}
    {#if !looking && !f.at && !rows.length}<button class="do main first1" disabled={busy} onclick={look}>{f.looking === 'failed' ? 'Try again' : 'Scan this video'}</button>{/if}
    {@render children?.()}
    {#if run || said.length}<div class="strip" role="status"><span>{run ? `Added ${words(run.n)}` : `${said.length === 1 ? 'It' : 'They'} won't be proposed again`}</span><button class="do" disabled={busy} onclick={undo}>Undo</button><button class="ex" aria-label="Close" onclick={() => { run = null; said = [] }}><Icon name="close" /></button></div>{/if}
    {#if f.moments.length && !looking}
      <div class="fnew"><div><h3>{words(f.moments.length)} to look at</h3><p class="say">Tap a picture to play it. Those with a tick are added.</p></div>
        <div class="ffoot"><button class="do" disabled={busy} onclick={() => no(f!.moments.map(m => m.id))}>None of these</button><button class="do main" disabled={busy || !chosen.length} onclick={add}>Add {words(chosen.length)}</button></div></div>
      <ul>{#each f.moments as m, i (m.id)}{@const name = m.tag?.name ?? m.label}
        <li class:off={off.includes(m.id)} style="--c:{paint(m.label)};--i:{Math.min(i, 14)}" onpointerenter={() => point(m)} onpointerleave={() => point(null)}>
          <button class="fgo" aria-label="Play {name} at {time(m.seconds)}" onfocus={() => point(m)} onblur={() => point(null)} onclick={() => seek(m.seconds)}><span class="pic" style={frame?.(m.seconds)}>{#if shots[m.id]}<img src={shots[m.id]} alt="" />{/if}<span class="len">{time(m.seconds)}{#if m.end}–{time(m.end)}{/if}</span></span>
            <span class="ft1"><b>{name}</b><small>{m.sure != null ? `${Math.round(m.sure * 100)}% sure` : ''}{m.sure != null && !m.tag ? ' · ' : ''}{m.tag ? '' : 'no tag'}</small></span></button>
          <label class="fpick"><input type="checkbox" aria-label="Add {name} at {time(m.seconds)}" checked={!off.includes(m.id)} onchange={() => (off = off.includes(m.id) ? off.filter(x => x !== m.id) : [...off, m.id])} /><span><Icon name="check" /></span></label>
          <button class="fno" aria-label="Not {name} at {time(m.seconds)}" title="Not this" disabled={busy} onclick={() => no([m.id])}><span><Icon name="close" /></span></button>
        </li>{/each}</ul>
    {:else if f.looking === 'done' && !f.moments.length && !run && !said.length && !rows.length}<p class="say">{f.plugin} found nothing here.</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    {#if !looking && (f.at || rows.length)}<p class="fend">{#if f.at}<span>Scanned {ago(f.at)}</span>{/if}<button class="lnk" disabled={busy} onclick={look}>Scan again</button>{#if app.me?.administrator}<a class="lnk" href="#/settings/plugins/{id}">Settings</a>{/if}</p>{/if}
  </div>
{/if}
<style>
  .found { display: grid; gap: 10px; }
  .say { margin: 0; color: var(--dim); font-size: 14.5px; } .first1 { justify-self: start; }
  .fend { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; margin: 4px 0 0; color: var(--dim); font-size: 14px; } .fend .lnk { display: inline-flex; align-items: center; min-height: 36px; }
  .going { display: grid; gap: 8px; } .going p { margin: 0; color: var(--dim); font-size: 14.5px; font-variant-numeric: tabular-nums; }
  .bar1 { display: block; height: 4px; overflow: hidden; border-radius: 2px; background: var(--up); } .bar1 i { display: block; height: 100%; border-radius: 2px; background: var(--accent2); transition: width 1.2s linear; } .bar1.busy i { width: 35% !important; animation: go 1.4s ease-in-out infinite; }
  .fnew { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin-top: 8px; } .fnew > div:first-child { flex: 1 1 240px; } .fnew h3 { margin: 0 0 2px; font-size: 17px; }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(46%, 186px), 1fr)); gap: 12px; margin: 0; padding: 0; list-style: none; }
  li { position: relative; min-width: 0; animation: up .35s ease-out both; animation-delay: calc(var(--i) * 30ms); }
  .fgo { display: block; width: 100%; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .fgo .pic { width: 100%; border-radius: calc(11px * var(--rs)); box-shadow: 0 0 0 2px var(--c); transition: box-shadow .18s, opacity .18s; }
  .fgo .pic::after { content: ""; position: absolute; inset: 55% 0 0; background: linear-gradient(transparent, #000a); }
  .fgo .len { position: absolute; z-index: 1; right: 8px; bottom: 5px; color: #fff; font-size: 12.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .ft1 { display: grid; min-width: 0; padding: 7px 2px 0; } .ft1 b { overflow: hidden; font-weight: 620; font-size: 14.5px; text-overflow: ellipsis; white-space: nowrap; } .ft1 b::before { content: ""; display: inline-block; width: 8px; height: 8px; margin-right: 7px; border-radius: 50%; background: var(--c); vertical-align: 1px; } .ft1 small { color: var(--dim); }
  li.off .pic { opacity: .5; box-shadow: 0 0 0 1px var(--line); } li.off .ft1 { opacity: .7; }
  .fpick, .fno { position: absolute; z-index: 2; top: 0; display: grid; place-items: center; width: 44px; height: 44px; padding: 0; border: 0; background: none; cursor: pointer; } .fpick { left: 0; } .fno { right: 0; }
  .fpick input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: pointer; }
  .fpick span, .fno span { display: grid; place-items: center; width: 26px; height: 26px; border-radius: calc(8px * var(--rs)); background: #0b1013b8; color: #fff; box-shadow: inset 0 0 0 1.5px #fff9; transition: background .15s, transform .15s; } .fno span { border-radius: 50%; box-shadow: none; }
  .fpick :global(svg), .fno :global(svg) { width: 15px; height: 15px; stroke-width: 3; } .fpick :global(svg) { opacity: 0; }
  .fpick input:checked + span { background: var(--c); color: #10141a; box-shadow: none; animation: tick .22s ease-out; } .fpick input:checked + span :global(svg) { opacity: 1; } .fpick input:focus-visible + span { outline: 2px solid var(--ink); outline-offset: 2px; }
  .ffoot { display: flex; flex-wrap: wrap; gap: 8px; }
  @media (hover: hover) { .fgo:hover .pic { box-shadow: 0 0 0 3px var(--c), 0 8px 26px #0008; } .fno:hover span { background: var(--bad); color: #10141a; } }
  @keyframes up { from { opacity: 0; transform: translateY(10px); } } @keyframes tick { 50% { transform: scale(1.2); } } @keyframes go { from { transform: translateX(-100%); } to { transform: translateX(290%); } }
  @media (prefers-reduced-motion: reduce) { li, .fpick span, .bar1.busy i { animation: none !important; } }
</style>
