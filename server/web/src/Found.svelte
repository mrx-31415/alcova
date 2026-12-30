<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { colour, type Row } from './lib/acts'
  import { ago, time } from './lib/format'
  import { app } from './lib/state.svelte'
  import { after, answered, back, counted, finish, left, prepare, shot, sum, takenBack, visit, walk, type Did } from './lib/walk.svelte'
  import { byId, store } from './lib/tags.svelte'
  import FoundTag from './FoundTag.svelte'
  import Icon from './Icon.svelte'
  import MomentEditor from './MomentEditor.svelte'
  /** Asks a plugin to look through this scene, and holds what it found until someone adds it or says no. */
  let { scene: given, gone: missing = false, length = null, frame, seek, changed, ended, open = true, waits = $bindable(0), far = $bindable(null), rows = [], looking = $bindable(false), lit = $bindable(null), children }: { /** There is no video */ gone?: boolean; length?: number | null; /** Someone can see it: pictures are only fetched then */ open?: boolean; /** How many wait for an answer */ waits?: number; /** How far it is while it looks */ far?: number | null; scene: number; /** What is in the video, for the colours */ rows?: Row[]; looking?: boolean; /** The one pointed at */ lit?: { label: string; from: number; to: number } | null; /** The timeline */ children?: Snippet; /** A picture near a time, as a style */ frame?: (t: number) => string; seek: (t: number) => void; changed: () => void; /** The plugin stopped looking, and whether it got to the end */ ended?: (done: boolean) => void } = $props()
  type Found = Schemas['FoundMoments']
  // It is made anew for each scene. What is answered after the page went on can't ask that which one it was.
  const scene = untrack(() => given)
  let f = $state<Found | null>(null), wrong = $state(''), busy = $state(false), off = $state<number[]>([]), run = $state<{ id: number; what: string } | null>(null), said = $state<number[]>([]), saidTags = $state<string[]>([]), offTags = $state<string[]>([])
  $effect(() => { looking = f?.looking === 'waiting' || f?.looking === 'working' })
  $effect(() => { waits = (f?.moments.length ?? 0) + (f?.tags.length ?? 0); far = f?.looking === 'working' ? (f.done ?? 0) : null })
  // What someone corrected stays here until it is added, and goes with it.
  type Edit = Schemas['MomentEdit']
  let better = $state<Record<number, Edit>>({}), fixing = $state<Schemas['FoundMoment'] | null>(null), naming = $state<string[] | null>(null)
  const list = $derived((f?.moments ?? []).map(m => { const b = better[m.id]; if (!b) return { ...m, name: m.tag?.name ?? m.label, bare: !m.tag }; return { ...m, seconds: b.seconds, end: b.end, name: b.title || (b.tags?.length && store.all ? byId().get(b.tags[0])?.name : null) || m.label, bare: false } }))
  const bare = $derived([...new Set(list.filter(m => m.bare).map(m => m.label))])
  const draft = (m: Schemas['FoundMoment']): Edit => better[m.id] ?? { seconds: m.seconds, end: m.end, title: null, tags: [m.tag, ...(m.more ?? []).map(x => x.tag)].flatMap(x => (x ? [x.id] : [])) }
  function keep(e: Edit) { const m = fixing!; better[m.id] = e; off = off.filter(x => x !== m.id); fixing = null }
  /** The corrections to those that are added, if there are any. */
  const change = () => { const c = Object.fromEntries(chosen.filter(m => better[m.id]).map(m => [m.id, better[m.id]])); return Object.keys(c).length ? { change: c } : {} }
  const chosen = $derived((f?.moments ?? []).filter(m => !off.includes(m.id)))
  const tags = $derived((f?.tags ?? []).filter(x => !offTags.includes(x.label)).map(x => x.label)), any = $derived(chosen.length + tags.length)
  const some = counted
  const unsure = $derived((f?.moments ?? []).filter(m => m.sure != null && m.sure < 0.5).length)
  /** What the plugin isn't sure of is there, but not chosen. */
  function show(x: Found) { const had = new Set(untrack(() => f)?.moments.map(m => m.id)); const old = new Set(untrack(() => f)?.tags.map(x => x.label)); offTags = [...untrack(() => offTags), ...x.tags.filter(m => !old.has(m.label) && m.sure != null && m.sure < 0.5).map(m => m.label)]; off = [...untrack(() => off), ...x.moments.filter(m => !had.has(m.id) && m.sure != null && m.sure < 0.5).map(m => m.id)]; const was = untrack(() => f); f = x; if ((was?.looking === 'waiting' || was?.looking === 'working') && x.looking !== 'waiting' && x.looking !== 'working') { halted = x.looking === 'no'; ended?.(x.looking === 'done') } }
  async function ask(g: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await g() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const id = app.me?.made_by.find(m => m.kind === 'moments')?.plugin
  const at = `/scenes/${scene}/found`
  // Opened from the list of what waits: that is what the page is about then.
  let box = $state<HTMLElement>()
  const first = (x: Found) => { show(x); if (app.path[2] !== 'found') return; again(takenBack(scene)); void settle() }
  /** The ticks as they were before an answer that was taken back. */
  let returned = $state(false)
  const again = (d: Did | null) => { returned = !!d; if (d && d.moments + d.tags) { off = d.refuse; offTags = d.refuse_tags } }
  // What is above can still grow while the page loads. Whoever scrolls or presses something meanwhile stays where they are.
  let held = 0
  async function settle() { const n = ++held; for (const ms of [0, 200, 400, 800, 1600]) { await new Promise(r => setTimeout(r, ms)); await tick(); if (n !== held) return; toWaiting() } }
  /** Shows what waits from its heading on. On a phone the player stays on top, and would cover it. */
  function toWaiting() {
    const e = box?.querySelector('.fnew') ?? box, stage = document.querySelector('.stage'); if (!e) return
    const over = stage && getComputedStyle(stage).position === 'sticky' ? stage.getBoundingClientRect().height + 12 : innerHeight * 0.4
    scrollBy({ top: e.getBoundingClientRect().top - over, behavior: 'instant' })
  }
  $effect(() => { const on = ['wheel', 'touchmove', 'pointerdown', 'keydown'], f = () => { held++ }; for (const e of on) addEventListener(e, f, { passive: true }); return () => { held++; for (const e of on) removeEventListener(e, f) } })
  /** What is proposed again may be below the screen: the page got shorter when it went. */
  async function backInView() { await tick(); const e = box?.querySelector('.fnew')?.getBoundingClientRect(); if (e && (e.top > innerHeight * 0.6 || e.bottom < 0)) void settle() }
  $effect(() => { api.get<Found>(at).then(first, e => (wrong = (e as Error).message)) })
  $effect(() => { if (!looking) return; const t = setInterval(() => api.get<Found>(at).then(show, () => {}), 1000); return () => clearInterval(t) })
  const clear = () => { run = null; said = []; saidTags = [] }
  const look = () => ask(async () => { clear(); show(await api.post<Found>(at + '/look', {})) })
  const add = () => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { add: chosen.map(m => m.id), add_tags: tags, ...change() }); clear(); run = r.run ? { id: r.run, what: some(r.added, r.tags) } : null; show(r.found); changed() })
  const no = (ids: number[], labels: string[] = []) => ask(async () => { const r = await api.post<Schemas['Answered']>(at, { refuse: ids, refuse_tags: labels }); clear(); said = ids; saidTags = labels; show(r.found) })
  const undo = () => ask(async () => { if (run) { await api.post(`/runs/${run.id}/undo`, { changed: true }); clear(); show(await api.get<Found>(at)); void backInView(); changed() } else { const r = await api.post<Schemas['Answered']>(at, { reopen: said, reopen_tags: saidTags }); clear(); show(r.found); void backInView() } })
  // The exact frame of each, one after the other: until then the closest small picture stands in.
  let shots = $state<Record<string, string>>({}), gone = false
  $effect(() => {
    const all = list, key = (m: { id: number; seconds: number }) => `${m.id}@${m.seconds}`
    if (missing || !open || !all.length) return
    let stop = false
    void (async () => { for (const m of all) { if (stop || gone) return; if (untrack(() => shots[key(m)])) continue; try { const a = await fetch(shot(scene, m)); if (a.ok && !gone) shots[key(m)] = URL.createObjectURL(await a.blob()) } catch { return } } })()
    return () => { stop = true }
  })
  $effect(() => () => { gone = true; for (const u of Object.values(untrack(() => shots))) URL.revokeObjectURL(u) })
  // Going through many scenes: what has a tick is added, the rest isn't proposed again, and the next scene is there.
  const w = $derived(walk.now && app.path[2] === 'found' && walk.now.ids.includes(scene) ? walk.now : null), waiting = $derived((f?.moments.length ?? 0) + (f?.tags.length ?? 0))
  // What it waits for, so someone knows whether to stay or to do something.
  const HELD = { off: () => `${f!.plugin} is off, so this waits`, no_machine: () => `No machine is chosen to run ${f!.plugin}, so this waits`, asleep: () => `The machine that runs ${f!.plugin} is asleep or off, so this waits`, cant_start: () => `${f!.plugin} can’t start, so this waits. Background work in Settings says why` }
  const waitsFor = $derived(!f ? '' : f.held ? HELD[f.held]() : f.paused ? 'Work in the background is paused, so this waits' : f.ahead ? `Waiting for ${f.ahead} other ${f.ahead === 1 ? 'scene' : 'scenes'}` : `Waiting for ${f.plugin} to start`)
  let stopping = $state(false), halted = $state(false)
  $effect(() => { if (!looking) stopping = false })
  // One that is running ends at its next step, so the page keeps asking until then.
  const halt = () => ask(async () => { stopping = true; try { await api.delete(at + '/look'); show(await api.get<Found>(at)) } catch (e) { stopping = false; throw e } })
  const place = $derived(w ? w.ids.indexOf(scene) : 0), over = $derived(!!w?.did.some(d => d.scene === scene) && after(w, scene) == null), total = $derived(sum(w?.did ?? []))
  const next = $derived(w && after(w, scene)), later = $derived(w ? left(w) : 0)
  $effect(() => { const n = next; if (!f || n == null) return; const t = setTimeout(() => void prepare(n, () => !gone), 500); return () => clearTimeout(t) })
  // On a phone the pictures need the room: the menu goes meanwhile, and a tall video gets smaller.
  $effect(() => { if (!w || !open) return; const d = document.documentElement.dataset; d.walking = ''; return () => { delete d.walking } })
  const goOn = (all: boolean) => ask(async () => {
    if (!f || looking || over) return
    // Seen again after its answer: that stays as it was.
    if (!waiting && w!.did.some(d => d.scene === scene) && next != null) return visit(next)
    const refuse = f.moments.map(m => m.id).filter(i => !all || off.includes(i)), refuse_tags = f.tags.map(x => x.label).filter(l => !all || offTags.includes(l)), add = all ? chosen.map(m => m.id) : [], add_tags = all ? tags : []
    const r = waiting ? await api.post<Schemas['Answered']>(at, { add, add_tags, refuse, refuse_tags, run: w!.run, ...(all ? change() : {}) }) : null
    answered({ scene, run: r?.run ?? null, refuse, refuse_tags, moments: r?.added ?? 0, tags: r?.tags ?? 0 })
    const n = after(walk.now!, scene)
    if (n != null) visit(n); else { clear(); if (r) { show(r.found); changed() } }
  })
  const takeBack = (i?: number) => ask(async () => { const s = await back(i); if (s == null) return; if (s !== scene) return visit(s); clear(); show(await api.get<Found>(at)); again(takenBack(scene)); void settle(); changed() })
  /** The scene before, if it was left for later: the one way back goes there then, and otherwise takes the last answer back. */
  const before = $derived(w && !over && place && !w.did.some(d => d.scene === w.ids[place - 1]) ? w.ids[place - 1] : null)
  /** What was answered here already, when one comes back to it. */
  const here = $derived(!over && !waiting ? w?.did.find(d => d.scene === scene) : undefined)
  const stopWalk = () => { finish(); location.replace('#/moments') }
  const key = (e: KeyboardEvent) => { if (!w || !open || e.key !== 'g' || e.ctrlKey || e.metaKey || e.altKey || e.repeat || document.querySelector('dialog[open]') || (e.target as Element).matches?.('input:not([type=checkbox]),select,textarea')) return; e.preventDefault(); void goOn(true) }
  const paint = (label: string) => colour(rows.find(r => r.label === label))
  const point = (m: { label: string; seconds: number; end?: number | null } | null) => (lit = m ? { label: m.label, from: m.seconds, to: m.end ?? m.seconds } : null)
</script>
<svelte:window onkeydown={key} />
{#if f?.plugin}
  <div class="found" class:walking={!!w} aria-busy={looking} bind:this={box}>
    {#if looking}<div class="going"><div class="gsay"><p><span role="status">{f.looking === 'waiting' ? waitsFor : f.note || `${f.plugin} is going through the video`}</span>{#if f.done != null}<span class="far" aria-hidden="true">{Math.round(f.done * 100)}%</span>{/if}</p><button class="do" disabled={busy || stopping} onclick={halt}>{stopping ? 'Stopping' : 'Stop'}</button></div>{#if f.looking === 'working'}<span class="bar1" class:busy={!f.done} role="progressbar" aria-label="How far it is" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(100 * (f.done ?? 0))}><i style="width:{100 * (f.done || 1)}%"></i></span>{/if}</div>
    {:else if f.looking === 'failed'}<p class="wrong" role="alert">{f.plugin} couldn't go through this video: {f.error}</p>
    {:else if missing && !f.at && !rows.length}<p class="say">The video is missing, so {f.plugin} can't go through it.</p>
    {:else if !f.at && !rows.length}<p class="say">{f.plugin} can go through this video and make a timeline of what happens when, with the moments worth keeping.</p>{/if}
    {#if !looking && !missing && !f.at && !rows.length}<button class="do main first1" disabled={busy} onclick={look}>{f.looking === 'failed' ? 'Try again' : `Run ${f.plugin}`}</button>{/if}
    {@render children?.()}
    {#if run || said.length || saidTags.length}<div class="strip" role="status"><span>{run ? `Added ${run.what}` : `${said.length + saidTags.length === 1 ? 'It' : 'They'} won't be proposed again`}</span><button class="do" disabled={busy} onclick={undo}>Undo</button><button class="ex" aria-label="Close" onclick={clear}><Icon name="close" /></button></div>{/if}
    {#if here && (here.run || here.refuse.length + here.refuse_tags.length)}<div class="strip" role="status"><span>{here.moments + here.tags ? `Added ${some(here.moments, here.tags)} here` : "What was here won't be proposed again"}</span><button class="do" disabled={busy} onclick={() => takeBack(scene)}>Undo</button></div>{/if}
    {#if (f.moments.length || f.tags.length) && !looking}
      <div class="fnew"><div><h3>{some(f.moments.length, f.tags.length)} to look at</h3><p class="say">{returned ? 'Taken back. ' : ''}{f.moments.length ? 'Tap a picture to play it. ' : ''}{w ? "Those with a tick are added, the others aren't proposed again." : 'Those with a tick are added.'}</p>{#if bare.length > 1}<button class="lnk fbare" onclick={() => (naming = bare)}>Make tags for the {bare.length} words without one</button>{/if}{#if unsure && !w && !missing}<a class="lnk fbare" href="#/results/unsure/{scene}">Review the {unsure === 1 ? 'unsure one' : `${unsure} unsure ones`}</a>{/if}</div>
        {#if !w}<div class="ffoot"><button class="do" disabled={busy} onclick={() => no(f!.moments.map(m => m.id), f!.tags.map(x => x.label))}>None of these</button><button class="do main" disabled={busy || !any} onclick={add}>Add {some(chosen.length, tags.length)}</button></div>{/if}</div>
      {#if f.tags.length}<div class="ftags" role="group" aria-label="Tags for the scene">{#each f.tags as x (x.label)}{@const on = !offTags.includes(x.label)}
        <span class:on><button aria-pressed={on} title={x.tag ? '' : 'There is no such tag yet. Adding it makes one'} onclick={() => (offTags = on ? [...offTags, x.label] : offTags.filter(l => l !== x.label))}><i><Icon name="check" /></i>{x.tag?.name ?? x.label}{#if !x.tag}<small>new tag</small>{/if}</button><button class="tno" aria-label="Not {x.tag?.name ?? x.label}" title="Not this" disabled={busy} onclick={() => no([], [x.label])}><Icon name="close" /></button></span>{/each}</div>{/if}
      <ul>{#each list as m, i (m.id)}{@const name = m.name}{@const pic = shots[`${m.id}@${m.seconds}`]}
        <li class:off={off.includes(m.id)} style="--c:{paint(m.label)};--i:{Math.min(i, 14)}" onpointerenter={() => point(m)} onpointerleave={() => point(null)}>
          <button class="fgo" aria-label="Play {name} at {time(m.seconds)}" onfocus={() => point(m)} onblur={() => point(null)} onclick={() => seek(m.seconds)}><span class="pic" style={frame?.(m.seconds)}>{#if pic}<img src={pic} alt="" />{/if}<span class="len">{time(m.seconds)}{#if m.end}–{time(m.end)}{/if}</span></span>
            <span class="ft1"><b>{name}</b>{#if !better[m.id] && m.more?.length}<small class="fmore">{m.more.map(x => x.tag?.name ?? x.label).join(', ')}</small>{/if}<small>{better[m.id] ? 'Corrected' : m.sure != null ? `${Math.round(m.sure * 100)}% sure` : ''}</small></span></button>
          <button class="fpen" aria-label="Correct {name} at {time(m.seconds)}" title="Correct it" onclick={() => (fixing = f!.moments.find(x => x.id === m.id) ?? null)}><Icon name="pen" /></button>
          {#if m.bare}<button class="lnk fbare" onclick={() => (naming = [m.label])}>Choose a tag</button>{/if}
          <label class="fpick"><input type="checkbox" aria-label="Add {name} at {time(m.seconds)}" checked={!off.includes(m.id)} onchange={() => (off = off.includes(m.id) ? off.filter(x => x !== m.id) : [...off, m.id])} /><span><Icon name="check" /></span></label>
          <button class="fno" aria-label="Not {name} at {time(m.seconds)}" title="Not this" disabled={busy} onclick={() => no([m.id])}><span><Icon name="close" /></span></button>
        </li>{/each}</ul>
    {:else if w && !over && !looking}<p class="say">Nothing waits here any more.</p>
    {:else if !w && f.looking === 'done' && !run && !said.length && !saidTags.length && !rows.length}<p class="say">{f.plugin} found nothing here.</p>{/if}
    {#if wrong && !w}<p class="wrong" role="alert">{wrong}</p>{/if}
    {#if fixing}<MomentEditor {scene} {length} draft={draft(fixing)} {keep} close={() => (fixing = null)} />{/if}
    {#if naming}<FoundTag plugin={f.plugin} words={naming} close={() => (naming = null)} done={() => { naming = null; api.get<Found>(at).then(show, () => {}); changed() }} />{/if}
    {#if !looking && (f.at || rows.length)}<p class="fend">{#if f.at}<span>{halted && !f.changed ? 'Stopped. This is from before: ' : halted ? 'Stopped. ' : ''}{f.plugin} went through this {ago(f.at)}{f.changed ? ', and has changed since' : ''}</span>{/if}{#if !missing}<button class="lnk" disabled={busy} onclick={look}>Run again</button>{/if}{#if app.me?.administrator}<a class="lnk" href="#/settings/plugins/{id}">Settings</a>{/if}</p>{/if}
    {#if w}<div class="walk" role="region" aria-label="Going through what {f.plugin} found">
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
      <b role="status">{#if over}{later ? `${later} left for later` : 'That was all'}<small>{total.moments + total.tags ? `Added ${some(total.moments, total.tags)}` : 'Nothing was added'}</small>{:else}{place + 1} of {w.ids.length}{/if}</b>
      <span class="wmove">{#if before != null}<button class="do" disabled={busy} onclick={() => visit(before)}>Back</button>{:else if w.did.length}<button class="do" disabled={busy} onclick={() => takeBack()}>Undo</button>{/if}<button class="ex" aria-label="Stop going through them" onclick={stopWalk}><Icon name="close" /></button></span>
      <div>{#if over}{#if later}<button class="do" onclick={() => visit(after(w, scene, true)!)}>Go through {later === 1 ? 'it' : 'them'}</button>{/if}<button class="do main" onclick={stopWalk}>Done</button>
        {:else}{#if any}<button class="do" disabled={busy || looking} onclick={() => goOn(false)}>None of these</button>{/if}{#if waiting}<button class="do" disabled={busy} onclick={() => (next != null ? visit(next) : stopWalk())}>Later</button>{/if}<button class="do main" title="Key: G" disabled={busy || looking} onclick={() => goOn(true)}>{any ? `Add ${any} and go on` : waiting ? 'None, go on' : 'Go on'}</button>{/if}</div>
    </div>{/if}
  </div>
{/if}
<style>
  .walking { padding-bottom: 90px; }
  .walk { position: fixed; z-index: 23; left: 50%; bottom: calc(22px + env(safe-area-inset-bottom)); translate: -50%; display: flex; align-items: center; gap: 8px 14px; width: max-content; max-width: calc(100vw - 24px); padding: 8px 8px 8px 20px; border-radius: calc(20px * var(--rs)); background: var(--glass); backdrop-filter: blur(var(--blur)) saturate(1.5); box-shadow: inset 0 0 0 1px var(--line), 0 14px 44px #0009; }
  .walk > .wrong { grid-column: 1 / -1; order: -1; margin: 6px 8px 6px 0; }
  .walk > b { font-weight: 650; font-variant-numeric: tabular-nums; white-space: nowrap; } .walk small { display: block; color: var(--dim); font-size: 13px; font-weight: 450; }
  .walk > div { display: flex; gap: 8px; } .wmove { display: flex; align-items: center; gap: 4px; order: 1; } .wmove .do { min-height: 44px; }
  @media (max-width: 760px) { :global([data-walking] #dock) { display: none; } :global([data-walking] .player) { max-height: 38vh; } .walking { padding-bottom: 60px; } .walk { left: 12px; right: 12px; bottom: calc(10px + env(safe-area-inset-bottom)); translate: none; width: auto; display: grid; grid-template-columns: 1fr auto; gap: 2px 8px; padding: 4px 6px 12px 16px; } .wmove { order: 0; } .walk > div { grid-column: 1 / -1; padding-right: 8px; } .walk .do { flex: 1 1 auto; min-height: 44px; padding: 0 10px; } }
  .found { display: grid; gap: 10px; }
  .say { margin: 0; color: var(--dim); font-size: 14.5px; } .first1 { justify-self: start; }
  .fend { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; margin: 4px 0 0; color: var(--dim); font-size: 14px; } .fend .lnk { display: inline-flex; align-items: center; min-height: 36px; }
  .gsay { display: flex; align-items: center; justify-content: space-between; gap: 12px; } .gsay .far { margin-left: 8px; } .gsay .do { flex: none; }
  .going { display: grid; gap: 8px; } .going p { margin: 0; color: var(--dim); font-size: 14.5px; font-variant-numeric: tabular-nums; }
  .bar1 { display: block; height: 4px; overflow: hidden; border-radius: 2px; background: var(--up); } .bar1 i { display: block; height: 100%; border-radius: 2px; background: var(--accent2); transition: width 1.2s linear; } .bar1.busy i { width: 35% !important; animation: go 1.4s ease-in-out infinite; }
  .fnew { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin-top: 8px; } .fnew > div:first-child { flex: 1 1 240px; } .fnew h3 { margin: 0 0 2px; font-size: 17px; }
  .ftags { display: flex; flex-wrap: wrap; gap: 8px; }
  .ftags > span { display: flex; align-items: center; border-radius: 99px; background: var(--up); color: var(--dim); } .ftags > .on { background: color-mix(in srgb, var(--accent) 20%, var(--up)); color: var(--ink); }
  .ftags button { display: flex; align-items: center; gap: 8px; min-height: 36px; padding: 0 4px 0 9px; font-size: 14.5px; font-weight: 600; } .ftags small { color: var(--dim); font-size: 12.5px; font-weight: 500; }
  .ftags i { display: grid; place-items: center; width: 20px; height: 20px; border-radius: calc(6px * var(--rs)); box-shadow: inset 0 0 0 1.5px var(--dim); } .ftags i :global(svg) { width: 13px; height: 13px; stroke-width: 3; opacity: 0; } .ftags .on i { background: var(--accent); color: var(--on); box-shadow: none; } .ftags .on i :global(svg) { opacity: 1; }
  .ftags .tno { min-width: 34px; justify-content: center; padding: 0 6px 0 2px; color: var(--dim); } .ftags .tno :global(svg) { width: 14px; height: 14px; } .ftags .tno:hover { color: var(--bad); }
  @media (pointer: coarse) { .ftags button { min-height: 44px; } .ftags .tno { min-width: 44px; } }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(46%, 186px), 1fr)); gap: 12px; margin: 0; padding: 0; list-style: none; }
  li { position: relative; min-width: 0; animation: up .35s ease-out both; animation-delay: calc(var(--i) * 30ms); }
  .fgo { display: block; width: 100%; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .fgo .pic { width: 100%; border-radius: calc(11px * var(--rs)); box-shadow: 0 0 0 2px var(--c); transition: box-shadow .18s, opacity .18s; }
  .fgo .pic::after { content: ""; position: absolute; inset: 55% 0 0; background: linear-gradient(transparent, #000a); }
  .fgo .len { position: absolute; z-index: 1; right: 8px; bottom: 5px; color: #fff; font-size: 12.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .fpen { position: absolute; right: 0; bottom: auto; display: grid; place-items: center; width: 40px; height: 44px; margin-top: -46px; padding: 0; border: 0; background: none; color: var(--dim); cursor: pointer; } .fpen :global(svg) { width: 17px; height: 17px; } .fpen:hover { color: var(--ink); } .fbare { min-height: 32px; padding: 0 2px; font-size: 14px; } @media (pointer: coarse) { .fbare { min-height: 44px; } }
  .ft1 { display: grid; align-content: start; min-width: 0; min-height: 46px; padding: 7px 40px 0 2px; } .ft1 b { overflow: hidden; font-weight: 620; font-size: 14.5px; text-overflow: ellipsis; white-space: nowrap; } .ft1 b::before { content: ""; display: inline-block; width: 8px; height: 8px; margin-right: 7px; border-radius: 50%; background: var(--c); vertical-align: 1px; } .ft1 small { color: var(--dim); } .ft1 .fmore { overflow: hidden; color: var(--ink); text-overflow: ellipsis; white-space: nowrap; }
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
