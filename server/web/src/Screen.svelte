<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { chosen, parts, question } from './lib/filter'
  import { time } from './lib/format'
  import { ask, known, since } from './lib/pages'
  import { address, chosenIn, DRAWS, type Block, type Time, type Values } from './lib/screens'
  import { app } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import type { Saved } from './lib/saved'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Answering from './Answering.svelte'
  import Exam from './Exam.svelte'
  import Suggest from './Suggest.svelte'
  import Given from './Given.svelte'
  import Listing from './Listing.svelte'
  import NewListed from './NewListed.svelte'
  import PickListed from './PickListed.svelte'
  import { itemOf, type Item, type Link } from './lib/listed'
  import { byId } from './lib/tags.svelte'
  import SceneCard from './SceneCard.svelte'
  import ThingCard from './ThingCard.svelte'
  /** An interactive page of a plugin. It says what the page is for, the server works out what shows, and here it is only drawn. */
  let { plugin, id }: { plugin: string; id: string } = $props()
  type Shown = Schemas['ShownScreen']
  type Things = Extract<Block, { things: unknown }>
  type Filter = Extract<Block, { block: 'filter' }>
  let shown = $state.raw<Shown | null>(null), wrong = $state(''), gone = $state(false), busy = $state(false), sheet = $state(false), turn = 0, here = ''
  const path = $derived(`/screens/${plugin}/${id}/query`), kept = $derived(app.path[3] ?? '')
  const body = (values: Values) => ({ values, draws: DRAWS })
  /** What there was stays until the answer is here. */
  async function get(p: Promise<Shown>, moves = false) {
    const mine = ++turn
    busy = true
    try {
      const s = await p
      if (mine !== turn) return
      shown = s; wrong = ''; gone = false
      if (moves) { const to = address(plugin, id, s.values); here = to.split('/')[4] ?? ''; if (location.hash !== to) location.hash = to; if (scrollY > 300) scrollTo(0, 0) }
    } catch (e) { if (mine !== turn) return; if ((e as { status?: number }).status === 404) { gone = true; shown = null } else wrong = (e as Error).message }
    finally { if (mine === turn) busy = false }
  }
  const read = () => { here = kept; const b = body(chosenIn(kept)); shown = known<Shown>(path, b) ?? shown; get(ask<Shown>(path, b)) }
  $effect(() => { void path; const k = kept; untrack(() => { if (!shown || k !== here) read() }) })
  const changed = since(() => app.revision)
  $effect(() => { void app.revision; untrack(() => { if (changed()) read() }) })
  const set = (name: string, v: unknown) => get(api.post<Shown>(path, body({ ...shown!.values, [name]: v })), true)
  const press = (block: string, thing: Time, action?: number) => get(api.post<Shown>(path, { ...body(shown!.values), press: { block, action, thing } }), true)
  async function more(b: Things) {
    const mine = turn
    try {
      const r = await api.post<Shown>(path, { ...body(shown!.values), more: { block: b.id, offset: b.next } })
      const add = r.main.find((x): x is Things => x.id === b.id && 'things' in x)
      if (mine !== turn || !shown || !add) return
      const had = new Set(b.things.map(t => t.scene.id))
      shown = { ...shown, main: shown.main.map(x => (x.id === b.id && 'things' in x ? { ...x, things: [...x.things, ...add.things.filter(t => !had.has(t.scene.id))], next: add.next, problem: add.problem } : x)) }
    } catch (e) { if (mine === turn) wrong = (e as Error).message }
  }
  /** Asks for more when the end of a list comes near, and again while it is still there. */
  const ending = (b: Things) => (at: HTMLElement) => { const w = new IntersectionObserver(es => { if (es.some(e => e.isIntersecting)) more(b) }, { rootMargin: '900px' }); w.observe(at); return () => w.disconnect() }

  // Which scenes: all, those of a filter that was saved, or as the Scenes page is filtered now.
  let saved = $state.raw<Saved[]>([])
  $effect(() => { api.get<Saved[]>('/me/filters').then(l => (saved = l.filter(f => f.page === 'scenes' && f.query && (f.query as { filter?: unknown }).filter)), () => {}) })
  const NOW = $derived(chosen(app.scenes).map(s => parts(s).map(p => (p.not ? 'not ' : '') + p.text).join(', ')).join(' or ').slice(0, 120))
  const filters = (b: Filter) => {
    const all = [...(NOW ? [{ name: `As on Scenes: ${NOW}`, filter: question(app.scenes).filter as object }] : []), ...saved.map(f => ({ name: f.name, filter: (f.query as unknown as { filter: object }).filter }))]
    return b.now && !all.some(f => f.name === b.now!.name) ? [b.now, ...all] : all
  }
  // Lists of the plugin's own to choose from.
  type From = Extract<Block, { block: 'pick' }>['from']
  let lists = $state.raw<Record<string, Item[]>>({})
  $effect(() => {
    const p = plugin, all = [...(shown?.controls ?? []), ...(shown?.main ?? [])].flatMap(b => (b.block === 'pick' || b.block === 'list' ? [b.from] : []))
    untrack(() => { for (const f of all) if (!lists[`${p} ${f.ask}`]) list(p, f).catch(e => (wrong = (e as Error).message)) })
  })
  async function list(p: string, f: From) {
    const r = await api.post<Record<string, Record<string, unknown>[]>>(`/plugins/${p}/api/${f.ask}`, {}), all = r[f.list].map(x => itemOf(x, f))
    lists = { ...lists, [`${p} ${f.ask}`]: all }
    return all
  }
  /** Adds one under this name, for this tag if one is given, and chooses it. */
  async function add(b: Extract<Block, { block: 'pick' | 'list' }>, request: string, name: string, tag?: number) {
    const p = plugin, had = new Set(lists[`${p} ${b.from.ask}`]?.map(o => o.id))
    await api.post(`/plugins/${p}/api/${b.from.new}`, { request, [b.from.name]: name, ...(tag != null && b.from.tag ? { [b.from.tag]: tag } : {}) })
    const all = await list(p, b.from), one = all.find(o => !had.has(o.id) && o.name === name) ?? all.find(o => o.name === name)
    if (one && tag == null && b.from.alone) await link(b.from, [{ request: `${request}-alone`, item: one.id, tag: null, alone: true }])
    if (one && p === plugin) await set(b.value, one.id)
  }
  /** Says which tag these stand for, one after another. What went well stays when a later one doesn't. */
  async function link(from: From, all: Link[]) {
    const p = plugin
    try { for (const l of all) await api.post(`/plugins/${p}/api/${from.link}`, { request: l.request, [from.id]: l.item, [from.tag!]: l.tag, ...(from.alone && l.tag == null ? { [from.alone]: !!l.alone } : {}) }) } finally { await list(p, from) }
  }
  async function mark(from: From, request: string, item: string, field: string, on: boolean) {
    const p = plugin
    try { await api.post(`/plugins/${p}/api/${from.mark}`, { request, [from.id]: item, [field]: on }) } finally { await list(p, from) }
  }
  // What answers are about is one of the list on the same page.
  const subject = (id: string | undefined) => { const l = shown?.main.find(b => b.block === 'list'); return l?.block === 'list' && l.now === id ? lists[`${plugin} ${l.from.ask}`]?.find(i => i.id === id) : undefined }
  // In an exam it is chosen above, and goes by its tag's name.
  /** What another of the same list says it is. */
  const meaning = (now: string | undefined, id: string) => { const p = shown?.controls.find(b => b.block === 'pick' && b.now === now); return p?.block === 'pick' ? lists[`${plugin} ${p.from.ask}`]?.find(i => i.id === id)?.about : undefined }
  const chosenItem = (id: string | undefined) => { const p = shown?.controls.find(b => b.block === 'pick' && b.now === id), i = id && p?.block === 'pick' ? lists[`${plugin} ${p.from.ask}`]?.find(i => i.id === id) : undefined, t = i?.tag == null ? undefined : byId().get(i.tag); return i && t ? { ...i, name: t.name } : i }
  const refresh = () => { for (const b of shown?.main ?? []) if (b.block === 'list') list(plugin, b.from).catch(() => { /* The numbers stay as they were. */ }) }
  /** The plugin's other pages. The menu has one line for all of them. */
  const pages = $derived((app.me?.screens ?? []).filter(s => s.plugin === plugin))
  /** What results are compared with. Where the choices are in a sheet, it shows above them. */
  const compared = $derived(shown?.controls.flatMap(b => (b.block === 'chosen' && b.times.length ? [b] : [])) ?? [])
  const picks = $derived(shown?.controls.reduce((n, b) => n + (b.block === 'chosen' ? b.times.length : b.block === 'filter' && b.now ? 1 : 0), 0) ?? 0)
</script>

{#snippet picker(b: Extract<Block, { block: 'pick' | 'list' }>, grows = false)}<PickListed {grows} title={b.title} items={lists[`${plugin} ${b.from.ask}`]} now={b.now} choose={id => set(b.value, id)} add={b.from.new ? (r, n, t) => add(b, r, n, t) : undefined} link={b.from.link ? l => link(b.from, l) : undefined} alone={!!b.from.alone} marks={b.from.marks ?? []} mark={b.from.mark ? (...m) => mark(b.from, ...m) : undefined} />{/snippet}
{#snippet draw(b: Block)}
  {#if b.block === 'text'}<p class="said">{b.text}</p>
  {:else if b.block === 'chosen'}
    {#if b.times.length}<section aria-label={b.title}><h2>{b.title}</h2>
      <ul class="picks">{#each b.times as t (`${t.scene} ${t.at} ${t.to}`)}<li>
        <a href="#/scene/{t.scene}/{Math.floor(t.at)}" aria-label="{t.title} at {time(t.at)}"><span class="pic"><img src={t.picture} alt="" loading="lazy" /><span class="len">{time(t.at)}{#if t.to}–{time(t.to)}{/if}</span></span></a>
        <span class="ptext"><b>{t.title}</b>{#if t.problem}<small>{t.problem}</small>{/if}</span>
        <button class="no" disabled={busy} aria-label="Take out {t.title} at {time(t.at)}" title="Take out" onclick={() => press(b.id, { scene: t.scene, at: t.at, ...(t.to == null ? {} : { to: t.to }) })}><Icon name="close" /></button>
      </li>{/each}</ul></section>{/if}
  {:else if b.block === 'filter'}{@const all = filters(b)}
    <label class="ctl1"><span>{b.title}</span><select value={b.now?.name ?? ''} onchange={e => { const f = all.find(x => x.name === e.currentTarget.value); set(b.value, f ? { name: f.name, filter: f.filter } : null) }}><option value="">All scenes</option>{#each all as f (f.name)}<option value={f.name}>{f.name}</option>{/each}</select></label>
  {:else if b.block === 'choice'}
    <label class="ctl1"><span>{b.title}</span><select value={b.now} onchange={e => set(b.value, e.currentTarget.value)}>{#each b.of as o (o)}<option>{o}</option>{/each}</select></label>
  {:else if b.block === 'pick' && b.from.tag}
    {#key `${plugin} ${b.id}`}{@render picker(b)}{/key}
  {:else if b.block === 'pick'}
    <label class="ctl1"><span>{b.title}</span><select value={b.now ?? ''} onchange={e => set(b.value, e.currentTarget.value || null)}><option value="">Choose…</option>{#each lists[`${plugin} ${b.from.ask}`] ?? [] as o (o.id)}<option value={o.id}>{o.name}</option>{/each}</select></label>
    {#if b.from.new && lists[`${plugin} ${b.from.ask}`]}{#key `${plugin} ${b.id}`}<NewListed title={b.title} open={!lists[`${plugin} ${b.from.ask}`].length} add={(r, n) => add(b, r, n)} />{/key}{/if}
  {:else if b.block === 'review'}<Answering {plugin} block={b} />
  {:else if b.block === 'exam'}{@const about = chosenItem(b.with[b.key])}{#key `${plugin} ${JSON.stringify(b.with)}`}<Exam {plugin} screen={id} block={b} name={about?.name} about={about?.about} means={id => meaning(b.with[b.key], id)} />{/key}
  {:else if b.block === 'suggest'}{#key `${plugin} ${JSON.stringify(b.with)}`}<Suggest {plugin} screen={id} block={b} name={chosenItem(b.with[b.key])?.name} />{/key}
  {:else if b.block === 'list'}
    {#snippet its()}{#if b.from.tag}{@render picker(b)}{/if}{/snippet}{#snippet more()}{#if b.from.new}{@render picker(b, true)}{/if}{/snippet}
    {#key `${plugin} ${b.id}`}<Listing {plugin} block={b} items={lists[`${plugin} ${b.from.ask}`]} to={id => address(plugin, shown!.id, { ...shown!.values, [b.value]: id ?? undefined })} reload={() => list(plugin, b.from)} pick={its} grow={more} />{/key}
  {:else if b.block === 'answers'}
    {#if !b.waits}{@const about = subject(b.with[b.key])}{@const tag = about?.tag == null ? undefined : byId().get(about.tag)}{#key `${plugin} ${b.id} ${JSON.stringify(b.with)}`}<Given {plugin} block={b} item={about && tag ? { ...about, name: tag.name } : about} {tag} sort={n => set(b.order!.value, n)} changed={refresh} />{/key}{/if}
  {:else}
    {#if b.problem}<p class="wrong" role="alert">{b.problem}</p>{:else if !b.things.length && !b.id.startsWith('start')}<Empty text="Nothing fits. Choose something else, or fewer conditions." />{/if}
    <div class="grid" class:mgrid={b.block === 'moments'} class:things={b.block === 'moments'} {@attach steady}>{#each b.things as t (t.scene.id)}{#if b.block === 'scenes' && t.at == null}<SceneCard scene={t.scene} />{:else}<ThingCard {t} actions={b.actions} {busy} press={i => press(b.id, { scene: t.scene.id, at: t.at ?? 0 }, i)} />{/if}{/each}</div>
    {#if b.next != null}{#key b.next}<div class="end" {@attach ending(b)}></div>{/key}{/if}
  {/if}
{/snippet}

<div class="head"><h1>{shown?.name ?? app.me?.screens.find(s => s.plugin === plugin && s.id === id)?.name ?? ''}</h1>
  {#if shown?.controls.length && shown.shape !== 'review'}<button class="headb opens" aria-expanded={sheet} aria-controls="picks" onclick={() => (sheet = !sheet)}><Icon name="filter" />Choices{#if picks}<b>{picks}</b>{/if}</button>{/if}</div>
{#if pages.length > 1}<nav class="tabs3" aria-label="Pages">{#each pages as p (p.id)}<a href={address(plugin, p.id)} aria-current={p.id === id ? 'page' : undefined}>{p.name}</a>{/each}</nav>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if gone}<Empty text="This page isn’t there. Its plugin may be off." />{/if}
{#if shown}
  {#if compared.length}<button class="compared" aria-label="What was chosen" onclick={() => (sheet = true)}>{#each compared as b (b.id)}<span><small>{b.title}</small>{#each b.times.slice(-6).reverse() as t (`${t.scene} ${t.at} ${t.to}`)}<img src={t.picture} alt="" />{/each}</span>{/each}</button>
  {:else if shown.about}<p class="hint2">{shown.about}</p>{/if}
  <div class="screen1" class:beside={shown.controls.length > 0 && shown.shape !== 'review'} aria-busy={busy}>
    {#if shown.shape === 'review'}{#if shown.controls.length}<div class="above">{#each shown.controls as b (b.id)}{@render draw(b)}{/each}</div>{/if}
    {:else if shown.controls.length}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      {#if sheet}<div class="shade1" onclick={() => (sheet = false)}></div>{/if}
      <aside id="picks" class:open={sheet} aria-label="Choices"><div class="stop"><b>Choices</b><button class="no" aria-label="Close" onclick={() => (sheet = false)}><Icon name="close" /></button></div>{#each shown.controls as b (b.id)}{@render draw(b)}{/each}</aside>
    {/if}
    <div class="results1">{#each shown.main as b (b.id)}{@render draw(b)}{/each}</div>
  </div>
{/if}
<svelte:window onkeydown={e => { if (e.key === 'Escape' && sheet) sheet = false }} />

<style>
  .tabs3 { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; } .tabs3 a { display: flex; align-items: center; min-height: 40px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--bg2); } .tabs3 a[aria-current] { color: var(--accent); font-weight: 600; box-shadow: inset 0 0 0 1px var(--accent); }
  .hint2 { margin-bottom: 14px; } .said { max-width: 62ch; margin-bottom: 18px; white-space: pre-line; }
  .compared { display: flex; gap: 18px; width: 100%; margin-bottom: 14px; padding: 0; border: 0; background: none; color: inherit; overflow: hidden; text-align: left; }
  .compared span { display: flex; flex: 0 1 auto; align-items: center; gap: 6px; min-width: 0; overflow: hidden; } .compared small { flex: none; margin-right: 2px; color: var(--dim); font-size: 14px; } .compared img { flex: none; width: 64px; height: 36px; object-fit: cover; border-radius: calc(7px * var(--rs)); background: var(--up); }
  aside { display: grid; gap: 18px; align-content: start; } aside h2 { margin: 0 0 8px; font-size: 15px; }
  .picks { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; } .picks li { display: grid; grid-template-columns: 104px 1fr auto; align-items: center; gap: 10px; }
  .picks .pic { position: relative; display: block; aspect-ratio: 16 / 9; overflow: hidden; border-radius: calc(8px * var(--rs)); background: var(--up); } .picks img { width: 100%; height: 100%; object-fit: cover; }
  .ptext { min-width: 0; } .ptext b { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; font-size: 14px; font-weight: 550; } .ptext small { color: var(--accent); }
  .ctl1 { display: grid; gap: 6px; font-weight: 600; font-size: 15px; } .ctl1 select { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .head .opens { width: auto; padding: 0 14px; font-size: inherit; }
  .opens b { min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--accent); color: var(--on); font-size: 13px; text-align: center; }
  .above { display: flex; flex-wrap: wrap; align-items: end; gap: 12px; margin-bottom: 14px; } .above .ctl1 { flex: 1 1 220px; max-width: 420px; }
  .things { grid-template-columns: repeat(auto-fill, minmax(min(270px, 100%), 1fr)); }
  .stop { display: flex; align-items: center; justify-content: space-between; font-size: 18px; }
  @media (min-width: 1080px) { .beside { display: grid; grid-template-columns: 290px minmax(0, 1fr); gap: 24px; align-items: start; } aside { position: sticky; top: 96px; max-height: calc(100vh - 110px); overflow-y: auto; padding: 4px; } .opens, .stop, .compared { display: none; } }
  @media (max-width: 1079px) {
    aside { position: fixed; z-index: 60; left: 0; right: 0; bottom: 0; max-height: 82dvh; overflow-y: auto; padding: 16px 16px calc(20px + env(safe-area-inset-bottom)); border-radius: calc(24px * var(--rs)) calc(24px * var(--rs)) 0 0; background: var(--bg2); visibility: hidden; transform: translateY(105%); transition: transform .22s, visibility .22s; } aside.open { visibility: visible; transform: none; }
    .shade1 { position: fixed; z-index: 59; inset: 0; background: rgb(0 0 0 / .5); }
  }
  @media (prefers-reduced-motion: reduce) { aside { transition: none; } }
</style>
