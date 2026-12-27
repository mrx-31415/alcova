<script module lang="ts">
  import type { Schemas } from './lib/api'
  type Show = 'all' | 'waiting' | 'added' | 'nothing' | 'failed'
  // As it was when one comes back from a scene.
  const was: { show: Show; label: string; r: Schemas['Results'] | null } = { show: 'all', label: '', r: null }
</script>
<script lang="ts">
  import { untrack } from 'svelte'
  import { api, picture } from './lib/api'
  import { ago, num, time } from './lib/format'
  import { app } from './lib/state.svelte'
  import { begin, counted } from './lib/walk.svelte'
  import Icon from './Icon.svelte'
  /** Every scene the plugin that finds moments went through: what is on when, what came of it, and what waits. */
  type Item = Schemas['SceneResult']
  let show = $state<Show>(was.show), label = $state(was.label), r = $state<Schemas['Results'] | null>(was.r), wrong = $state(''), busy = $state(0), end = $state<HTMLElement>(), asked = 0, loading = false
  /** What was just done in a scene, to take it back. */
  let did = $state<Record<number, { said: string; run: number | null; refuse: number[]; refuse_tags: string[]; was: Item }>>({}), run: number | null = null
  const url = (offset: number, limit = 24) => `/moments/results?show=${show}&offset=${offset}&limit=${limit}${label ? '&label=' + encodeURIComponent(label) : ''}`
  async function read(size = 24) {
    const mine = ++asked; loading = true
    try { const x = await api.get<Schemas['Results']>(url(0, size)); if (mine === asked) { r = x; did = {}; wrong = '' } } catch (e) { if (mine === asked) wrong = (e as Error).message } finally { if (mine === asked) loading = false }
  }
  async function more() {
    if (loading || !r || r.items.length >= r.total) return
    const mine = asked; loading = true
    try { const x = await api.get<Schemas['Results']>(url(r.items.length)); if (mine !== asked) return; const had = new Set(r.items.map(i => i.scene.id)); r.items.push(...x.items.filter(i => !had.has(i.scene.id))); if (!x.items.length) r.total = r.items.length } catch (e) { wrong = (e as Error).message } finally { if (mine === asked) loading = false }
  }
  $effect(() => { untrack(() => read(Math.min(60, Math.max(24, r?.items.length ?? 0)))) })
  $effect(() => { was.show = show; was.label = label; was.r = r })
  $effect(() => { if (!end) return; void r?.items.length; const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '900px' }); o.observe(end); return () => o.disconnect() })
  const pick = (s: Show) => { show = s; read() }
  const TABS = $derived<[Show, string, number][]>(r ? [['all', 'All', r.scenes.all], ['waiting', 'Waiting', r.scenes.waiting], ['added', 'Added', r.scenes.added], ['nothing', 'Nothing found', r.scenes.nothing], ['failed', 'Failed', r.scenes.failed]] : [])
  const word = (w: Schemas['WordCount']) => w.tag?.name ?? w.label
  const waits = (i: Item) => i.moments.open + i.tags.open, sure = (i: Item) => i.sure.length + i.sure_tags.length
  const says = (i: Item) => [i.moments.added + i.tags.added ? counted(i.moments.added, i.tags.added) + ' added' : '', waits(i) ? counted(i.moments.open, i.tags.open) + (waits(i) === 1 ? ' waits' : ' wait') : '', !i.error && i.at && !(i.moments.added + i.moments.open + i.moments.refused + i.tags.added + i.tags.open + i.tags.refused) ? 'Nothing found' : ''].filter(Boolean).join(' · ')
  async function act(i: Item, f: () => Promise<void>) { if (busy) return; busy = i.scene.id; wrong = ''; try { await f() } catch (e) { wrong = (e as Error).message } finally { busy = 0 } }
  /** Adds what it is sure of, or nothing. What it isn't sure of waits on, unless all of it is refused. */
  const answer = (i: Item, yes: boolean) => act(i, async () => {
    const add = yes ? i.sure : [], add_tags = yes ? i.sure_tags : [], refuse = yes ? [] : [...i.sure, ...i.unsure], refuse_tags = yes ? [] : [...i.sure_tags, ...i.unsure_tags]
    const x = await api.post<Schemas['Answered']>(`/scenes/${i.scene.id}/found`, { add, add_tags, refuse, refuse_tags, run })
    run = x.run ?? run
    did[i.scene.id] = { said: yes ? `Added ${counted(x.added, x.tags)}` : "They won't be proposed again", run: yes ? x.run ?? null : null, refuse, refuse_tags, was: $state.snapshot(i) as Item }
    put(i, yes ? { moments: { ...i.moments, open: i.unsure.length, added: i.moments.added + x.added }, tags: { ...i.tags, open: i.unsure_tags.length, added: i.tags.added + x.tags }, sure: [], sure_tags: [] } : { moments: { ...i.moments, open: 0, refused: i.moments.refused + refuse.length }, tags: { ...i.tags, open: 0, refused: i.tags.refused + refuse_tags.length }, sure: [], sure_tags: [], unsure: [], unsure_tags: [] })
  })
  function put(i: Item, change: Partial<Item>) {
    const k = r!.items.findIndex(x => x.scene.id === i.scene.id), before = r!.items[k], now = { ...before, ...change }
    for (const of of ['moments', 'tags'] as const) for (const n of ['open', 'added', 'refused'] as const) r![of][n] += now[of][n] - before[of][n]
    r!.scenes.waiting += +!!waits(now) - +!!waits(before); r!.scenes.added += +!!(now.moments.added + now.tags.added) - +!!(before.moments.added + before.tags.added)
    r!.items[k] = now
  }
  const back = (i: Item) => act(i, async () => {
    const d = did[i.scene.id]
    if (d.run) await api.post(`/runs/${d.run}/undo`, { scenes: [i.scene.id], changed: true }); else await api.post(`/scenes/${i.scene.id}/found`, { reopen: d.refuse, reopen_tags: d.refuse_tags })
    delete did[i.scene.id]; put(i, d.was)
  })
  /** What an earlier run added here: that is asked anew, as it wasn't on this page. */
  const undo = (i: Item) => act(i, async () => { await api.post(`/runs/${i.run}/undo`, { scenes: [i.scene.id] }); await read(Math.min(60, r!.items.length)) })
  const again = (i: Item) => act(i, async () => { await api.post(`/scenes/${i.scene.id}/found/look`, {}); did[i.scene.id] = { said: `${r!.plugin} goes through it again`, run: null, refuse: [], refuse_tags: [], was: i } })
  /** On the line one goes to where one taps. */
  function go(e: MouseEvent, i: Item) { const b = (e.currentTarget as HTMLElement).getBoundingClientRect(), long = i.scene.duration ?? 0; if (!long || !e.clientX || e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); location.hash = `#/scene/${i.scene.id}/${Math.max(1, Math.round(((e.clientX - b.left) / b.width) * long))}` }
  async function walk() { const x = await api.get<Schemas['FoundWaiting']>('/moments/found?limit=0&ids=true'); if (x.ids?.length) { begin(x.ids); location.hash = `#/scene/${x.ids[0]}/found` } }
</script>
<div class="head"><h1>{r?.plugin ? `${r.plugin} results` : 'Results'}</h1>{#if r?.unsure}<a class="do main" href="#/results/unsure">Review {num(r.unsure)} unsure</a>{/if}{#if r?.scenes.waiting}<button class="do" class:main={!r.unsure} onclick={walk}>Go through {num(r.scenes.waiting)} {r.scenes.waiting === 1 ? 'scene' : 'scenes'}</button>{/if}</div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if r && !r.plugin}<p class="mock">No plugin that finds moments is on.</p>
{:else if r}
  <p class="rsum">{num(r.scenes.all)} {r.scenes.all === 1 ? 'scene' : 'scenes'} · {counted(r.moments.added, r.tags.added) || 'nothing'} added · {counted(r.moments.open, r.tags.open) || 'nothing'} waiting{#if r.moments.refused + r.tags.refused} · {num(r.moments.refused + r.tags.refused)} refused{/if}</p>
  <div class="gbar" role="group" aria-label="Which scenes">{#each TABS as [s, name, n] (s)}{#if n || s === 'all' || s === show}<button class:on={show === s} aria-pressed={show === s} onclick={() => pick(s)}>{name}<small>{num(n)}</small></button>{/if}{/each}</div>
  {#if r.words.length}<label class="rword sel"><span>With</span><select aria-label="Only scenes with" bind:value={label} onchange={() => read()}><option value="">anything</option>{#each r.words as w (w.label)}<option value={w.label}>{word(w)} ({num(w.n)})</option>{/each}</select></label>{/if}
  <ul class="res" aria-label="Scenes">{#each r.items as i (i.scene.id)}{@const d = did[i.scene.id]}{@const long = i.scene.duration || 1}
    <li aria-busy={busy === i.scene.id}>
      <a class="rpic" href="#/scene/{i.scene.id}" tabindex="-1" aria-hidden="true">{#if i.scene.cover}<img src={picture(i.scene.cover, 480)} alt="" loading="lazy" decoding="async" />{/if}{#if i.scene.duration}<small>{time(i.scene.duration)}</small>{/if}</a>
      <div class="rtext"><a class="ft1" href="#/scene/{i.scene.id}"><b>{i.scene.title}</b></a><small>{says(i)}{says(i) && i.at ? ' · ' : ''}{i.at ? ago(i.at) : ''}</small>{#if i.error}<small class="rbad">It didn't work the last time: {i.error}</small>{/if}</div>
      {#if i.line.length}<a class="rline" href="#/scene/{i.scene.id}" onclick={e => go(e, i)} aria-label="Timeline of {i.scene.title}: {[...new Set(i.line.map(x => x.name))].join(', ')}">{#each i.line as x (x.from)}<i title="{x.name}, {time(x.from)}" style="left:{(100 * x.from) / long}%;width:{(100 * (x.to - x.from)) / long}%;background:{x.color ?? 'var(--accent)'}"></i>{/each}</a>{/if}
      {#if i.words.length}<p class="rwords">{#each i.words.slice(0, 6) as w (w.label)}<span>{word(w)}{#if w.n > 1}<small>{w.n}×</small>{/if}</span>{/each}{#if i.words.length > 6}<span class="rest">{i.words.length - 6} more</span>{/if}</p>{/if}
      <div class="ract">{#if d}<span role="status">{d.said}</span>{#if d.run || d.refuse.length + d.refuse_tags.length}<button class="do" disabled={!!busy} onclick={() => back(i)}>Undo</button>{/if}
        {:else}{#if sure(i)}<button class="do main" disabled={!!busy} onclick={() => answer(i, true)}>Add {counted(i.sure.length, i.sure_tags.length)}</button>{/if}{#if waits(i)}<a class="do" href="#/scene/{i.scene.id}/found">Look closer</a><button class="do" disabled={!!busy} onclick={() => answer(i, false)}>None of these</button>{:else if i.run}<button class="do" disabled={!!busy} onclick={() => undo(i)}>Undo what was added</button>{/if}{#if i.error}<button class="do" disabled={!!busy} onclick={() => again(i)}>Try again</button>{/if}{/if}</div>
    </li>{/each}</ul>
  {#if !r.items.length}<p class="mock">{r.scenes.all ? 'No scene fits that.' : `${r.plugin} hasn't gone through any scene yet. Choose some under Scenes with Select, or run it from a scene's own page.`}</p>{/if}
  <div bind:this={end}></div>
{/if}
<style>
  .rsum { margin: -8px 0 12px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .gbar button small { color: inherit; opacity: .75; font-variant-numeric: tabular-nums; }
  .rword { display: flex; align-items: center; gap: 8px; margin: 0 0 14px; color: var(--dim); } .rword select { min-width: 0; max-width: 100%; min-height: 40px; }
  .res { display: grid; gap: 10px; margin: 0; padding: 0; list-style: none; }
  .res li { display: grid; grid-template-columns: 168px minmax(0, 1fr) auto; grid-template-areas: 'pic text act' 'pic line line' 'pic words words'; align-content: start; gap: 8px 14px; padding: 12px; border-radius: calc(14px * var(--rs)); background: var(--bg2); }
  .rpic { grid-area: pic; position: relative; align-self: start; aspect-ratio: 16 / 9; border-radius: calc(10px * var(--rs)); overflow: hidden; background: var(--up); } .rpic img { width: 100%; height: 100%; object-fit: cover; } .rpic small { position: absolute; right: 5px; bottom: 5px; padding: 1px 6px; border-radius: 6px; background: #000b; color: #fff; font-size: 12px; font-variant-numeric: tabular-nums; }
  .rtext { grid-area: text; display: grid; gap: 2px; min-width: 0; align-content: start; } .rtext .ft1 { min-width: 0; color: inherit; text-decoration: none; } .rtext b { display: block; overflow: hidden; font-size: 16.5px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; } .rtext small { color: var(--dim); } .rtext .rbad { color: var(--ink); overflow-wrap: anywhere; } .rbad::before { content: ''; display: inline-block; width: 8px; height: 8px; margin-right: 7px; border-radius: 50%; background: var(--bad); }
  .rline { grid-area: line; position: relative; height: 18px; border-radius: 6px; background: var(--up); overflow: hidden; } .rline::before { content: ''; } .rline i { position: absolute; top: 0; bottom: 0; box-shadow: inset -1px 0 var(--bg2); }
  .rwords { grid-area: words; display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 0; font-size: 14px; } .rwords small, .rwords .rest { margin-left: 4px; color: var(--dim); }
  .ract { grid-area: act; display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; } .ract:empty { display: none; }
  @media (max-width: 760px) { .rsum { margin-top: 0; } .res li { grid-template-columns: 112px minmax(0, 1fr); grid-template-areas: 'pic text' 'line line' 'words words' 'act act'; } .rtext b { white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; } .rline { height: 26px; } .ract { justify-content: flex-start; } .ract .do { min-height: 44px; } .rword select { flex: 1; min-height: 44px; } }
</style>
