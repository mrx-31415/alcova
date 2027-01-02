<script lang="ts">
  import FindDetails from './FindDetails.svelte'
  import { sceneMatches } from './lib/find-details'
  import Compare from './Compare.svelte'
  import Improve from './Improve.svelte'
  import { bothOf, type Pair } from './lib/better'
  import { untrack } from 'svelte'
  import Help from './Help.svelte'
  import { demo, EXAMPLE } from './lib/demo.svelte'
  import { startHelp, tour, tried } from './lib/tour.svelte'
  import MomentPicture from './MomentPicture.svelte'
  import Wash from './Wash.svelte'
  import Rating from './Rating.svelte'
  import { api, only, outside, poster, type Schemas } from './lib/api'
  import { keep } from './lib/saving.svelte'
  import { captions } from './lib/captions'
  import { player, type Player } from './lib/player'
  import { ask } from './lib/pages'
  import { play } from './lib/stream'
  import { day, lines, num, time, together } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import Custom from './Custom.svelte'
  import Databases from './Databases.svelte'
  import Collect from './Collect.svelte'
  import { going } from './lib/collections.svelte'
  import Did from './Did.svelte'
  import Editor, { type Draft } from './Editor.svelte'
  import Found from './Found.svelte'
  import MomentEditor from './MomentEditor.svelte'
  import { at as at1 } from './lib/screens'
  import ExampleEditor from './ExampleEditor.svelte'
  import QuickMoment from './QuickMoment.svelte'
  import Icon from './Icon.svelte'
  import Empty from './Empty.svelte'
  import { moods } from './lib/moods.svelte'
  import Photo from './Photo.svelte'
  import PlayOn from './PlayOn.svelte'
  import type { Row } from './lib/acts'
  import Tabs, { type Tab } from './Tabs.svelte'
  import Tracks from './Tracks.svelte'
  import SceneCard from './SceneCard.svelte'
  import SparkPlaces from './SparkPlaces.svelte'
  import Sparks from './Sparks.svelte'
  let { id }: { id: number } = $props()
  type S = Schemas['Scene']
  /** Asked for, but not in the mood this device is in: shown when they say so */ let outsider = $state<S | null>(null)
  let s = $state<S | null>(null), problem = $state(''), rest = $state<Schemas['Card'][]>([]), now = $state(-1), long = $state(false), view = $state.raw<Player | null>(null)
  let ended = $state<Schemas['In'] | null>(null)
  let sheet = $state<{ w: number; h: number } | null>(null)
  const back = () => (history.length > 1 ? history.back() : (location.hash = '#/scenes'))
  
  $effect(() => { load(id) })
  let anyway = 0
  // Another mood, or none, can have it after all.
  let turned = moods.turn
  $effect(() => { const t = moods.turn; untrack(() => { if (t === turned) return; turned = t; if (outsider) void load(id) }) })
  async function load(i: number) {
    s = null; outsider = null; rest = []; problem = ''; sheet = null; intro = null; finding = null; kept = null
    try {
      const x = await ask<S>('/scenes/' + i)
      if (i !== id) return
      if (outside.has(x) && anyway !== i) { outsider = x; return }
      s = x
      // The page doesn't wait for the sheet of small pictures: the player gets it when it is here.
      if (x.sprites) new Promise<{ w: number; h: number } | null>(ok => { const im = new Image(); im.onload = () => ok({ w: im.naturalWidth / 9, h: im.naturalHeight / 9 }); im.onerror = () => ok(null); im.src = x.sprites! })
        .then(d => { if (i !== id || !d) return; sheet = d; view?.sprite({ url: x.sprites!, ...d }) })
      const who = x.cast.some(p => p.gender !== 'MALE') ? x.cast.filter(p => p.gender !== 'MALE') : x.cast
      if (who.length) { const r = await api.post<Schemas['Page']>('/scenes/query', { filter: { field: 'performers', op: 'any', value: who.map(p => p.id) }, sort: 'date', desc: true, limit: 25 }); if (i === id) rest = r.items.filter(c => c.id !== i).slice(0, 24) }
    } catch (e) { if (i === id) problem = (e as Error).message }
  }

  // Where the intro ends. The player can come after it, and the other way round.
  let intro = $state<number | null>(null), looked = $state(0), made = $state(true)
  // What a plugin sees in the video: whether it looks right now, what there is, and the stretch pointed at.
  let looking = $state(false), seen = $state.raw<Row[]>([]), lit = $state.raw<{ label: string; from: number; to: number } | null>(null)
  const still = (at: number, exact: boolean, near = false) => `/api/v1/scenes/${id}/frame?at=${at}${exact ? '&exact=true' : near ? '&near=true' : ''}`
  $effect(() => { view?.skip(intro, (app.me?.settings as Record<string, unknown> | undefined)?.skip_intro === true) })
  // Below the video one part shows at a time: the one opened last, on this device. Someone sent here for what a plugin found gets that.
  let part = $state(app.path[2] === 'found' ? 'plugin' : localStorage.sceneTab ?? 'about'), waits = $state(0), far = $state<number | null>(null), sparked = $state(0)
  $effect(() => { if (app.path[2] === 'found') part = 'plugin' })
  const maker = $derived(s?.duration ? app.me?.made_by.find(m => m.kind === 'moments') : undefined)
  const tabs = $derived<Tab[]>([{ key: 'about', name: 'About' }, ...(s?.moments_list.length || app.me?.can_edit ? [{ key: 'moments', name: 'Moments', n: s?.moments_list.length }] : []), ...(s?.my.sparks ? [{ key: 'sparks', name: 'Sparks', n: s.my.sparks }] : []),
    ...(maker ? [{ key: 'plugin', name: maker.name, dot: waits > 0, done: far }] : [])])
  const shown = $derived(tabs.some(t => t.key === part) ? part : 'about')
  const turn = (key: string) => (part = localStorage.sceneTab = key)
  let finding = $state<number | null>(null), editing = $state(false), collecting = $state(false), saved = $state<number | null>(null)
  const edited = (e: Schemas['Edited']) => { if (!s || e.scene.id !== s.id || s.id !== id) return; editing = false; kept = null; s = { ...e.scene, my: s.my }; saved = e.run ?? null }
  // Help with editing shows an example in the same window. What was changed so far waits, and is there again afterwards.
  let draft = $state.raw<{ id: number; d: Draft } | null>(null), kept = $state.raw<Draft | null>(null)
  function explain(d: Draft) { draft = { id, d }; editing = false; startHelp('edit') }
  $effect(() => { if (draft && tour.at < 0 && !demo.edit) untrack(() => { if (draft!.id === id) { kept = draft!.d; editing = true } draft = null }) })
  async function unsave(run: number) { await api.post(`/runs/${run}/undo`, {}); saved = null; await again() }
  /** Reads it again after a change, without taking the page down meanwhile. */
  // Adding a moment starts where the video is; the video waits meanwhile.
  let marking = $state<{ id?: number; at: number; first?: number[] } | null>(null), gone1 = $state<Schemas['MomentEdit'] | null>(null)
  // Help shows an example among them, also on the line.
  const moments = $derived(demo.moments ?? s?.moments_list ?? []); let shown1 = false, was: { at: number; paused: boolean } | null = null
  $effect(() => { const l = demo.moments, v = view; untrack(() => { if (v && s && (l || shown1)) {
    v.marks(l ?? s.moments_list); shown1 = !!l
    // Afterwards the video is where it was, as trying the example isn't watching.
    if (l) was ??= { at: v.video.currentTime, paused: v.video.paused }
    else if (was) { if (was.paused) v.video.pause(); v.video.currentTime = was.at; was = null }
  } }) })
  function mark(id?: number) { if (demo.moments) { if (!id) { demo.adding = { at: view?.video.currentTime ?? 0, tag: null }; tried() } return } const v = view?.video; if (v && !v.paused) v.pause(); marking = { id, at: v?.currentTime ?? 0 } }
  // A quick one asks only for its tag, and the video goes on afterwards if it was playing.
  let quick = $state<{ at: number; playing: boolean } | null>(null)
  function quickly() { const v = view?.video; if (!v || quick || marking || editing) return; quick = { at: v.currentTime, playing: !v.paused }; v.pause() }
  // The picture there becomes an example of a tag.
  let showing = $state<number | null>(null), showed = $state<{ id: number; name: string } | null>(null)
  function show1() { const v = view?.video; if (v && !v.paused) v.pause(); showed = null; showing = v?.currentTime ?? 0 }
  function goOn() { const was = quick; quick = null; if (was?.playing) view?.video.play().catch(() => {}) }
  async function marked(saved: Schemas['MomentSaved'] | null, removed?: Schemas['MomentEdit']) {
    marking = null; gone1 = removed ?? null
    await again()
    if (s) view?.marks(s.moments_list)
  }
  async function putBack() { if (!gone1) return; const b = gone1; gone1 = null; await api.post('/moments', b); await again(); if (s) view?.marks(s.moments_list) }
  // The cover can be made sharper, where a plugin does that. Before the video plays it is all that shows of it, so one that was just made is shown by itself.
  let better = $state<Schemas['BetterOne'] | null>(null), pair = $state<Pair | null>(null)
  $effect(() => { void id; pair = null })
  // Another cover, however it came: the player shows it too, without the page being opened again.
  $effect(() => { const c = s?.id === id ? s.cover : null; if (view && c) view.cover(poster(c)) })
  const improver = $derived(!!app.me?.can_edit && app.me.made_by.some(m => m.kind === 'better-picture')), cover = $derived(s?.cover)
  $effect(() => { better = null; if (!improver || !cover) return; let off = false; api.get<Schemas['BetterOne']>(`/better-pictures/scene/${id}`).then(r => { if (!off) better = r }, () => {}); return () => { off = true } })
  async function again() { const i = id; try { const x = await api.get<S>('/scenes/' + i); if (i === id && s) s = { ...x, my: s.my } } catch { /* what is shown stays */ } }

  /** Puts the player in the page, and tells the server what is watched. */
  function stage(box: HTMLElement, x: S) {
    const f = x.file, p = player({ title: x.title, poster: x.cover ? poster(x.cover) : null, duration: x.duration ?? null, ratio: f?.width && f.height ? f.width / f.height : 16 / 9, markers: [...x.moments_list], sprite: x.sprites && sheet ? { url: x.sprites, ...sheet } : null, back, frame: x.missing ? null : (at, exact, near) => `/api/v1/scenes/${x.id}/frame?at=${at}${exact ? '&exact=true' : near ? '&near=true' : ''}` })
    const v = p.video
    box.prepend(p.box); view = p
    let watched = 0, at = 0, started = true, stop = () => {}, silent = () => {}, saved = Promise.resolve()
    const tell = (last = false) => {
      // What was watched before help opened is told after it.
      if (only.looking || !watched && !last || started && !watched) return
      // A short look from the start doesn't lose where one was.
      if (started && x.my.resume_at > 0 && watched < 10) return
      p.resume(null)
      const b = { scene: x.id, position: v.currentTime, watched: Math.round(watched * 10) / 10, started }
      watched = 0; started = false
      saved = api.post('/me/plays', b, { keepalive: last }).then(() => {}, () => {})
    }
    const clock = setInterval(() => { const n = performance.now(); if (!only.looking && !v.paused && !v.seeking && v.readyState > 2) watched += (n - at) / 1000; at = n; if (watched >= 10) tell() }, 1000)
    at = performance.now()
    v.addEventListener('pause', () => tell())
    // Only while going through a collection: elsewhere a scene that ends has simply ended.
    ended = null
    v.addEventListener('ended', () => { ended = s?.collections.find(k => k.id === going.id && k.next) ?? null })
    v.addEventListener('play', () => (ended = null))
    const leaving = () => { if (document.visibilityState === 'hidden') tell(true) }
    document.addEventListener('visibilitychange', leaving)
    p.onmoment(i => (now = i))
    if (app.me?.can_edit) p.also('Add a moment', 'a', 'marker', quickly)
    if (x.missing) p.fail('The file is missing from disk.')
    else {
      if (device.sfw) hush(v)
      if (x.my.resume_at > 0) p.resume(x.my.resume_at, () => (x.my.resume_at = 0))
      p.start(Number(app.path[2]), device.autoplay || app.path[3] === 'play')
      silent = captions(v, x.id, p.captions)
      stop = play(v, x.id, p.fail, h => (v.dataset.how = h))
    }
    return { destroy() { tell(true); clearInterval(clock); document.removeEventListener('visibilitychange', leaving); p.close(); silent(); stop(); p.box.remove(); view = null; void saved } }
  }
  function hush(v: HTMLVideoElement) { if (!v.muted) { v.muted = true; v.dataset.hushed = '1' } }
  $effect(() => { const v = view?.video, on = device.sfw; if (!v) return; if (on) hush(v); else if (v.dataset.hushed) { v.muted = false; delete v.dataset.hushed } })
  /** What plugins offer to do with what the video shows. It is near the title, as the player's bar has no room to spare. */
  const can = $derived(app.offers('player')), alike = $derived(can.length > 1 ? 'More to do' : can[0]?.name)
  const frame = (t: number) => { const i = Math.min(80, Math.floor((81 * t) / (s?.duration || 1))); return `background:url(${s?.sprites}) ${12.5 * (i % 9)}% ${12.5 * Math.floor(i / 9)}%/900% 900%` }

  function rate(r: number | null) { if (!s) return; const it = s, was = it.my.rating, at = `/me/ratings/scene/${it.id}`; it.my.rating = r; keep({ key: at, name: 'Your rating', was, now: r, send: v => (v ? api.put(at, { rating: v }) : api.delete(at)), back: v => (it.my.rating = v) }) }
  function like() { if (!s) return; const it = s, was = it.my.favorite, at = `/me/favorites/scene/${it.id}`; it.my.favorite = !was; keep({ key: at, name: 'Your favourite', was, now: !was, send: v => (v ? api.put(at) : api.delete(at)), back: v => (it.my.favorite = v) }) }
  // Groups of one or two would each take a line, so they share the last one.
  const KINDS: Record<string, string> = { PEOPLE: 'People', SCENE: 'Scene', ACTION: 'Action' }, ORDER = ['People', 'Scene', 'Action', 'Other']
  const groups = $derived.by(() => {
    const g = new Map<string, S['tags']>(), all = (s?.tags ?? []).filter(t => !t.name.startsWith('['))
    for (const t of all) g.set(t.group ?? 'Other', [...(g.get(t.group ?? 'Other') ?? []), t])
    const big = [...g].filter(([n, t]) => n !== 'Other' && t.length > 2).sort((a, b) => b[1].length - a[1].length), small = [...g].filter(([n, t]) => n === 'Other' || t.length < 3).flatMap(x => x[1])
    const rare = (t: S['tags']) => t.toSorted((a, b) => a.scenes - b.scenes)
    // Sorted the way a database such as StashDB does, when it told: what it is about, then what kind.
    if (all.some(t => t.category)) {
      const k = new Map<string, Map<string, S['tags']>>()
      for (const t of all) { const o = KINDS[t.category_group ?? ''] ?? 'Other', m = k.get(o) ?? new Map(); m.set(t.category ?? '', [...(m.get(t.category ?? '') ?? []), t]); k.set(o, m) }
      return [...k].sort((a, b) => ORDER.indexOf(a[0]) - ORDER.indexOf(b[0])).map(([n, m]) => [n, [...m].sort((a, b) => (a[0] ? 0 : 1) - (b[0] ? 0 : 1) || a[0].localeCompare(b[0])).map(([c, t]) => [c, rare(t)] as const)] as const)
    }
    return (small.length ? [...big, [big.length ? 'Also' : 'All', small] as [string, S['tags']]] : big).map(([n, t]) => [n, [['', rare(t)] as const]] as const)
  })
  // The one being gone through comes first; a scene in many shows a few, and all of them are listed further down.
  const turns = $derived((s?.collections ?? []).filter(k => k.of > 1).toSorted((a, b) => +(b.id === going.id) - +(a.id === going.id)).slice(0, 3))
  const links = $derived([...new Map((s?.links ?? []).filter(u => /^https?:/.test(u)).flatMap(u => { try { const x = new URL(u); return [[x.hostname.replace(/^www\./, ''), [u, x.host]] as const] } catch { return [] } }))])
</script>
<svelte:window onkeydown={e => { if (e.key === 'Escape' && !document.fullscreenElement && !app.finding && !document.querySelector('dialog[open]')) back() }} />
{#if problem}<p class="end">Couldn't load this page: {problem}</p>
{:else if outsider}<Empty text="Not in this mood"><button class="do" onclick={() => { anyway = id; void load(id) }}>Show anyway</button><button class="do" onclick={back}>Go back</button></Empty>
{:else if s}
  {#key s.id}
  <Wash hash={s.cover} />
  <div class="scene">
    <Tracks on={!!maker} scene={s.id} length={s.duration ?? 0} player={view} frame={s.sprites ? frame : undefined} exact={s.missing || !s.file ? undefined : still} seek={t => view?.seek(t)} skip={t => (intro = t)} again={looked} done={made} live={looking} {lit} bind:rows={seen}>
    {#snippet children(line, more)}{#if s}
    <div class="stage" use:stage={s}>{@render line()}</div>
    <div class="facts2">
      <p class="from">{#if s.studio}<a href="#/studio/{s.studio.id}">{s.studio.name}</a>{/if}{#if s.date}<time>{day(s.date)}</time>{/if}</p>
      <h1>{demo.edit?.title ?? s.title}</h1>
      <p class="quick">{#each [time(s.duration), lines(s.height), s.my.plays > 0 && `watched ${s.my.plays === 1 ? 'once' : s.my.plays + ' times'}`].filter(Boolean) as t (t)}<span>{t}</span>{/each}</p>
      {#each turns as k (k.id)}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions --><nav class="turn" aria-label={k.name} onclick={() => (going.id = k.id)}>
        {#if k.previous}<a class="step" href="#/scene/{k.previous}" aria-label="Previous in {k.name}" title="Previous"><Icon name="back" /></a>{:else}<span class="step" aria-hidden="true"><Icon name="back" /></span>{/if}
        <a class="place" href="#/collection/{k.id}" aria-label="{k.name}, {num(k.part)} of {num(k.of)}"><b>{k.name}</b><small>{num(k.part)} of {num(k.of)}</small></a>
        {#if k.next}<a class="step on1" href="#/scene/{k.next}" aria-label="Next in {k.name}" title="Next"><Icon name="back" /></a>{:else}<span class="step on1" aria-hidden="true"><Icon name="back" /></span>{/if}</nav>{/each}
      <div class="rrow"><div class="mine"><Rating value={s.my.rating} set={rate} /><button class="heart" aria-label="Favourite" aria-pressed={s.my.favorite} onclick={like}>{s.my.favorite ? '♥' : '♡'}</button></div><Sparks scene={s.id} cast={s.cast} {view} length={s.duration ?? 0} bind:total={s.my.sparks} bind:saved={sparked} />{#if can.length && !s.missing}<button class="do edit1" title="{alike}, from what the video shows now" onclick={() => { const v = view?.video; v?.pause(); app.offer('player', at1(s!.id, v?.currentTime ?? 0)) }}><Icon name={can.length > 1 ? 'plug' : can[0].icon} /><span class="say">{alike}</span></button>{/if}{#if app.me?.can_edit}<button class="do edit1 editit" onclick={() => { if (demo.edit) { demo.edit.open = true; tried() } else editing = true }}><Icon name="pen" /><span class="say">Edit</span></button><button class="do" onclick={() => (finding = s!.id)}><Icon name="search" />Find details</button>{#if saved || demo.edit?.title}<span class="strip" role="status"><span>Saved</span><button class="do" onclick={() => { if (!demo.edit) unsave(saved!) }}>Undo</button></span>{/if}{/if}</div>
      {#if improver && s.cover}{#if pair}<div class="covnew">{#key pair.after}<Compare fresh={pair.fresh && !pair.old} old={pair.old} before={pair.before} after={pair.after} alt="the cover" />{/key}</div>{/if}<Improve bind:one={better} bind:pair id={s.id} of="scene" place="page" changed={again} />{/if}
      {#if s.cast.length}<div class="cast">{#each s.cast as p (p.id)}<a class="fp" href="#/performer/{p.id}"><Photo name={p.name} hash={p.picture} sizes="90px" /><span>{p.name}{#if p.age != null}<small>{p.age} at the time</small>{/if}</span></a>{/each}</div>{/if}
    </div>
    <div class="under">
      {#if tabs.length > 1}<Tabs {tabs} at={shown} go={turn} label="About this scene" />{/if}
      {#if maker}
        <div role="tabpanel" id="part-plugin" aria-labelledby="tab-plugin" hidden={shown !== 'plugin'}><section class="inside">{#if app.me?.can_edit}<Found scene={s.id} length={s.duration ?? null} gone={!s.file || s.missing} open={shown === 'plugin'} bind:waits bind:far frame={s.sprites ? frame : undefined} rows={seen} bind:looking bind:lit seek={t => { view?.seek(t); if (innerWidth > 760) scrollTo({ top: 0, behavior: 'smooth' }) }} ended={done => { made = done; looked++ }} changed={async () => { await again(); if (s) view?.marks(s.moments_list) }}>{@render more()}</Found>{:else}{@render more()}{/if}</section></div>
      {/if}
      {#if shown === 'moments'}<div role="tabpanel" id="part-moments" aria-labelledby="tab-moments"><section class="marks">{#if app.me?.can_edit}<div class="mhead mtop"><button class="do" onclick={() => mark()}><Icon name="plus" />Add a moment</button>{#if s.file && !s.missing}<button class="do" onclick={show1}><Icon name="tag" />Example of a tag</button>{/if}<button class="help6" aria-label="Help with moments" title="Help with moments" onclick={() => startHelp('moments')}>?</button></div>{/if}
        {#if s.moments_list.length}<Help of="moments" title="This video has moments" says="Want a quick look at what you can do with them?" />{/if}
        {#if moments.length}<div class="mgrid">{#each moments as m, i (m.id)}<div class="mk" class:now={i === now} class:example={m.id === EXAMPLE}><button class="mkgo" onclick={() => { view?.seek(m.seconds); if (!demo.moments && innerWidth > 760) scrollTo({ top: 0, behavior: 'smooth' }) }}><span class="pic"><MomentPicture id={m.id} at={m.seconds} near={s.sprites ? frame(m.seconds) : undefined} /><span class="len">{time(m.seconds)}{#if m.end_seconds}–{time(m.end_seconds)}{/if}</span></span><span class="what">{m.title || 'Moment'}</span></button>{#if app.offers('moment').length}{@const l = app.offers('moment')}<button class="mkedit offer1" class:beside={app.me?.can_edit} title={l.length > 1 ? 'More to do' : l[0].name} aria-label="{l.length > 1 ? 'More to do' : l[0].name}: {m.title || 'moment'} at {time(m.seconds)}" onclick={() => app.offer('moment', at1(s!.id, m.seconds, m.end_seconds))}><Icon name="plug" /></button>{/if}{#if app.me?.can_edit}<button class="mkedit" aria-label="Edit {m.title || 'moment'} at {time(m.seconds)}" onclick={() => mark(m.id)}><Icon name="pen" /></button>{/if}</div>{/each}</div>
        {:else}<p class="hint2">Mark a time in this scene to find it again: play to it and add a moment.</p>{/if}</section></div>{/if}
      {#if shown === 'sparks'}<div role="tabpanel" id="part-sparks" aria-labelledby="tab-sparks"><section class="marks"><SparkPlaces scene={s.id} cast={s.cast} total={s.my.sparks} changed={sparked} seek={t => { view?.seek(t); if (innerWidth > 760) scrollTo({ top: 0, behavior: 'smooth' }) }} /></section></div>{/if}
      {#if gone1}<div class="strip" role="status"><span>Moment removed</span><button class="do" onclick={putBack}>Undo</button><button class="ex" aria-label="Close" onclick={() => (gone1 = null)}><Icon name="close" /></button></div>{/if}
      {#if showed}<div class="strip" role="status"><span>Kept as an example of <a href="#/tag/{showed.id}">{showed.name}</a></span><button class="ex" aria-label="Close" onclick={() => (showed = null)}><Icon name="close" /></button></div>{/if}
      {#if showing != null}<ExampleEditor scene={s.id} at={showing} length={s.duration ?? null} tags={s.tags.map(t => ({ id: t.id, name: t.name }))} close={() => (showing = null)} done={t => { showing = null; showed = t }} />{/if}
      {#if demo.adding}<MomentEditor scene={s.id} at={demo.adding.at} length={s.duration ?? null} close={() => (demo.adding = null)} />{:else if marking}<MomentEditor scene={s.id} id={marking.id} at={marking.at} first={marking.first} length={s.duration ?? null} close={() => (marking = null)} done={marked} />{/if}
      {#if quick}<QuickMoment scene={s.id} at={quick.at} close={goOn} done={m => { goOn(); marked(m) }} more={first => { marking = { at: quick!.at, first }; quick = null }} />{/if}
      {#if shown === 'about'}<div role="tabpanel" id="part-about" aria-labelledby="tab-about">
      {#if s.details}<section><p class="about" class:cut={s.details.length > 420 && !long}>{s.details}</p>{#if s.details.length > 420 && !long}<button class="every" onclick={() => (long = true)}>Read more</button>{/if}</section>{/if}
      {#if groups.length}<section class="tagged"><h2>Tags <span class="n">{groups.reduce((n, g) => n + g[1].reduce((m, c) => m + c[1].length, 0), 0)}</span></h2>{#each groups as [name, cats] (name)}<div class="tg"><h3>{name}</h3><div class="cats">{#each cats as [c, tags] (c)}<div class="cat">{#if c}<span class="cn">{c}</span>{/if}{#each tags as t (t.id)}<button class="ft" onclick={() => app.only({ kind: 'tags', id: t.id, name: t.name })}>{t.name}</button>{/each}</div>{/each}</div></div>{/each}</section>{/if}
      {#if s.collections.length || app.me?.can_edit}<section class="incol"><div class="mhead"><h2>Collections</h2>{#if app.me?.can_edit}<button class="do" onclick={() => (collecting = true)}><Icon name="plus" />Add to a collection</button>{/if}</div>
        <Did changed={again} />
        {#if s.collections.length}<div class="cat">{#each s.collections as k (k.id)}<a class="ft" href="#/collection/{k.id}">{k.name}</a>{/each}</div>{/if}</section>{/if}
      {#if links.length}<section class="weblinks"><h2>Links <span class="n">{links.length}</span></h2><p class="links">{#each links as [h, [u, host]] (h)}<a href={u} target="_blank" rel="noreferrer noopener">{#if s.link_icons}<img src="/api/v1/link-icon?host={encodeURIComponent(host)}" alt="" loading="lazy" fetchpriority="low" onerror={e => e.currentTarget.remove()} />{/if}{h}</a>{/each}</p></section>{/if}
      <Databases id={s.id} length={s.duration} known={s.services} unknown={s.unknown_to} changed={again} />
      <Custom kind="scene" id={s.id} />
      <section class="file"><h2>File</h2><p>{#if s.file}{[s.file.width && `${s.file.width} × ${s.file.height}`, s.file.video_codec, s.file.audio_codec, s.file.frame_rate && `${Math.round(s.file.frame_rate * 100) / 100} frames/s`, `${num(Math.round(s.file.size / 1e7) / 100)} GB`].filter(Boolean).join(' · ')}{:else}This scene has no file.{/if}</p>
</section>
      </div>{/if}
      {#if rest.length}<section class="same"><h2>More with {together(s.cast.slice(0, 3).map(p => p.name))}</h2><div class="row wide">{#each rest as c (c.id)}<SceneCard scene={c} />{/each}</div></section>{/if}
    </div>
    {/if}{/snippet}
    </Tracks>
  </div>
  {/key}
  {#if ended && view}{#key ended.id}<PlayOn k={ended} into={view.box} stop={() => (ended = null)} />{/key}{/if}
  {#if collecting}<Collect n={1} what={{ scenes: [s.id] }} within={s.collections.map(k => k.id)} close={() => (collecting = false)} done={() => { collecting = false; again() }} />{/if}
  {#if finding === s.id && s.id === id}<FindDetails search={words => sceneMatches(id, words, s?.duration)} close={() => (finding = null)}
    save={async b => edited(await api.change<Schemas['Edited']>(`/scenes/${id}`, b))} />{/if}
  {#key !!demo.edit}{#if editing || demo.edit?.open}<Editor {s} draft={demo.edit ? null : kept} help={demo.edit ? undefined : explain} bind:better compare={() => { pair = bothOf(better); setTimeout(() => document.querySelector('.cmp')?.scrollIntoView({ block: 'nearest' }), 100) }} changed={again} ask={s.services.length + s.unknown_to.length > 0} done={edited} close={() => { editing = false; kept = null; if (demo.edit) demo.edit.open = false }} />{/if}{/key}
{/if}
<style>
  /* Before and after in a collection. An end keeps its place, so the other doesn't move under the finger. */
  .turn { display: flex; align-items: center; margin: 12px 0 0; background: var(--up); border-radius: calc(12px * var(--rs)); overflow: hidden; }
  .step { flex: none; display: grid; place-items: center; width: 48px; min-height: 52px; }
  .step.on1 :global(svg) { transform: scaleX(-1); }
  .step :global(svg) { width: 20px; height: 20px; }
  span.step { opacity: .25; }
  .place { flex: 1; min-width: 0; display: grid; gap: 1px; padding: 7px 0; text-align: center; }
  .place b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .place small { color: var(--dim); }
  .turn a:hover { color: var(--accent); }
  .mtop { justify-content: flex-start; }
  .under [role=tabpanel] > :global(section:first-child) { padding-top: 18px; }
</style>
