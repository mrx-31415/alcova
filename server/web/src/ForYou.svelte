<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ask, known, saved, since } from './lib/pages'
  import { ago, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { close, closed } from './lib/seen'
  import { steady } from './lib/steady'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import SceneCard from './SceneCard.svelte'
  /** Scenes one hasn't watched, best first, each with why it is here. */
  type Pick = Schemas['Suggestion']
  type Suggestions = Schemas['Suggestions']
  const PART = 40, at = (n: number) => `/me/for-you?offset=${n}&limit=${PART}${lane ? `&lane=${lane}` : ''}`
  /** The list of the plugin's that is open, by the address, so going back works. Empty is its first, or the simple order. */
  let lane = $derived(app.page === 'for-you' ? (app.path[1] ?? '') : '')
  let lanes = $state.raw<Suggestions['lanes']>([]), shown = $state(''), by = $state.raw<Suggestions['by']>(null), asking = $state(false), sure = $state(false)
  let items = $state.raw<Pick[] | null>(null), total = $state(0), wrong = $state(''), busy = false, end = $state<HTMLElement>()
  /** Reads a part, or from the top. The order can change between two parts, by a rating given on another device: then all that was shown is read again. */
  async function read(n: number) {
    busy = true
    const mine = ++turn, of = lane
    try {
      let p = await ask<Suggestions>(at(n)), all = p.items
      if (n && p.revision === order) all = [...(items ?? []), ...p.items]
      else if (n) { all = []; for (let o = 0; o <= n; o += PART) { p = await api.get<Suggestions>(at(o)); all.push(...p.items) } }
      if (mine !== turn || of !== lane) return
      const had = new Set<number>()
      items = all.filter(x => !had.has(x.scene.id) && had.add(x.scene.id)); total = p.total; order = p.revision; next = n + PART; wrong = ''; busy = false; lanes = p.lanes; shown = p.lane ?? ''; by = p.by
      // On a large screen one part may not reach the bottom.
      tick().then(more)
    } catch (e) { if (mine !== turn) return; if (of && (e as { status?: number }).status === 404) location.replace('#/for-you'); else wrong = (e as Error).message } finally { if (mine === turn) busy = false }
  }
  const more = () => { if (!busy && next < total && end && end.getBoundingClientRect().top < innerHeight + 900) read(next) }
  let turn = 0
  let order = 0
  let next = 0
  const start = () => { const k = known<Suggestions>(at(0)); if (k) { items = k.items; total = k.total; order = k.revision; lanes = k.lanes; shown = k.lane ?? ''; by = k.by } read(0) }
  untrack(start)
  let was = untrack(() => lane)
  $effect(() => { const l = lane; untrack(() => { if (l !== was && app.page === 'for-you') { was = l; start() } }) })
  // While the first lists are made, it looks now and then.
  $effect(() => { if (by?.state !== 'building' || app.page !== 'for-you') return; const t = setInterval(() => { if (!document.hidden && !busy) read(0) }, 5000); return () => clearInterval(t) })
  async function want(on: boolean) {
    asking = true
    try { by = await api.put<NonNullable<Suggestions['by']>>('/me/for-you', { on }); wrong = ''; if (lane) location.replace('#/for-you'); await read(0) } catch (e) { wrong = (e as Error).message } finally { asking = false }
  }
  /** What it can be brought, such as answers from elsewhere. Offered on top until it is given or put off; after that it is at the bottom. */
  let pick = $state<HTMLInputElement>(), bringing = $state(false), said = $state('')
  const given = $derived(by?.brings?.given), offer = $derived(!!by?.brings && !given && !closed('brings', 1))
  async function bring(file: File | null | undefined) {
    if (file === undefined) return
    bringing = true; said = ''
    try { by = file ? await api.upload<NonNullable<Suggestions['by']>>('/me/for-you/brought', new Blob([file], { type: 'application/json' })) : await api.remove<NonNullable<Suggestions['by']>>('/me/for-you/brought') } catch (e) { said = (e as Error).message } finally { bringing = false }
  }
  // While it looks at what it was given, this looks now and then, until it says how much it could use.
  $effect(() => { if (!given || given.used != null || by?.done == null && by?.error || app.page !== 'for-you') return; const t = setInterval(() => { if (!document.hidden && !busy) read(0) }, 5000); return () => clearInterval(t) })
  // A rating or a favourite given elsewhere changes the order: it is read again, from the top.
  const changed = since(() => app.revision)
  $effect(() => { void app.revision; untrack(() => { if (changed()) saved().then(() => read(0)) }) })
  $effect(() => { if (!end) return; const o = new IntersectionObserver(more, { rootMargin: '900px' }); o.observe(end); return () => o.disconnect() })
  // Its other pages come and go with its lists.
  const mine = $derived((app.me?.pages ?? []).filter(p => p.plugin === by?.plugin)), made = $derived(`${by?.state} ${by?.at}`)
  let had = ''
  $effect(() => { const m = made; if (!by || m === had) return; had = m; untrack(() => app.morePages().catch(() => {})) })
  type Reason = Schemas['SuggestionReason']
  const kind = (r: Reason) => (r.why === 'liked_before' ? 'scene' : r.why.split('_').at(-1))
  const word = (r: Reason) => (r.why.startsWith('favorite') ? 'Favourite' : r.why.startsWith('rated') ? 'Rated high' : r.why.startsWith('like_') ? 'Like' : '')
  const open1 = $derived(lanes.find(l => l.id === shown))
</script>
<div class="head"><h1>{app.forYou}</h1>{#each mine as p (p.id)}<a class="headb words" href="#/page/{p.plugin}/{p.id}"><Icon name="chart" />{p.name}</a>{/each}</div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if by && by.state !== 'ready'}
  <section class="ask1" aria-label={by.name}>
    {#if by.state === 'off'}
      <div><h2>{by.name} can make lists for you</h2><p>It looks at what you watched, rated and marked as a favourite, and at the scenes you can see. That stays on this server, and only you see your lists.</p></div>
      <button class="do main" disabled={asking} onclick={() => want(true)}>Make lists for me</button>
    {:else if by.state === 'building'}
      <div role="status"><h2>{by.name} is making your first lists{by.done ? `, ${Math.round(by.done * 100)}%` : ''}</h2><p>This can take a few minutes. They show here when they are ready.</p></div>
      <button class="do" disabled={asking} onclick={() => want(false)}>Stop</button>
    {:else}
      <div><h2>{by.name} couldn't make your lists</h2><p>{by.error}</p></div>
      <div class="two1"><button class="do main" disabled={asking} onclick={async () => { await want(false); await want(true) }}>Try again</button><button class="do" disabled={asking} onclick={() => want(false)}>Turn off</button></div>
    {/if}
  </section>
{/if}
{#if by?.brings}<input type="file" accept=".json,application/json" hidden bind:this={pick} aria-label={by.brings.name} onchange={e => { const it = e.currentTarget, f = it.files?.[0]; it.value = ''; if (f) bring(f) }} />{/if}
{#if by?.brings && offer}
  <section class="ask1" aria-label={by.brings.name}>
    <div><h2>{by.brings.name}</h2><p>{by.brings.about}</p>{#if said}<p class="wrong" role="alert">{said}</p>{/if}</div>
    <div class="two1"><button class="do main" disabled={bringing} onclick={() => pick?.click()}>Choose the file…</button><button class="do" disabled={bringing} onclick={() => close('brings', 1)}>Not now</button></div>
  </section>
{/if}
{#if lanes.length}
  <nav class="lanes1" aria-label="Lists">{#each lanes.filter(l => l.total || l.id === shown) as l (l.id)}<a href={l.id === lanes[0].id ? '#/for-you' : `#/for-you/${l.id}`} aria-current={l.id === shown ? 'page' : undefined}>{l.name} <small>{num(l.total)}</small></a>{/each}</nav>
{/if}
{#if items}
  {#if lanes.length}<p class="hint2">{open1?.about}</p>{/if}
  {#if items.length}{#if !lanes.length}<p class="hint2">Scenes you haven't watched, by your favourites and ratings. Only you see this list.{#if by?.state === 'ready'} {by.name} has nothing to go by yet: its lists come once you have watched or rated a few.{/if}</p>{/if}
    <div class="grid" {@attach steady}>{#each items as p (p.scene.id)}<div class="pick"><SceneCard scene={p.scene} />
      <p class="why1">{#if p.reasons.length}{#each p.reasons as r, i (r.why + r.item.id)}{i ? ', ' : ''}{#if r.why === 'liked_before'}You liked it before{:else}{#if word(r) === 'Like'}{i ? 'like' : 'Like'}{:else if word(r)}<span title={word(r)}>{word(r) === 'Favourite' ? '♥' : '★'}</span>{/if} <a href="#/{kind(r)}/{r.item.id}" aria-label={word(r) ? `${word(r)}: ${r.item.name}` : r.item.name}>{r.item.name}</a>{/if}{/each}{:else if !lanes.length}New to you{/if}</p></div>{/each}</div>
    <div bind:this={end}></div>
  {:else if lanes.length}<Empty text="Nothing in this list right now." />
  {:else}<Empty text="You have watched everything here. New scenes show up as they are added." />{/if}
{/if}
{#if by?.state === 'ready'}<p class="made1">{lanes.length ? `Made by ${by.name}` : `${by.name} last looked`} {ago(by.at!)}{by.done != null ? '. Newer lists are on their way' : ''}.{#if by.error} The last try didn't work: {by.error}.{/if} <button class="link1" disabled={asking} onclick={() => (sure ? want(false) : (sure = true))}>{sure ? 'Delete my lists and what it knows about me' : 'Turn off'}</button></p>{/if}
{#if by?.brings && !offer}<p class="made1 mine1" role="status">{by.brings.name}: {#if !given}not given.{:else if given.used == null}{by.done != null || !by.error ? 'given, and being looked at.' : 'given, but not used yet.'}{:else}{num(given.used)} used{given.missing ? `, ${num(given.missing)} about things that aren't here` : ''}.{/if}
  <button class="link1" disabled={bringing} title={by.brings.about} onclick={() => pick?.click()}>{given ? 'Choose another file' : 'Choose the file'}</button>{#if given}<button class="link1" disabled={bringing} onclick={() => bring(null)}>Take back</button>{/if}{#if said}<span class="wrong" role="alert"> {said}</span>{/if}</p>{/if}
<style>
  .ask1 { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px 20px; margin-bottom: 18px; padding: 14px; border-radius: calc(14px * var(--rs)); background: var(--pane); }
  .ask1 > div:first-child { flex: 1 1 280px; min-width: 0; } .ask1 h2 { margin: 0 0 4px; font-size: 17px; } .ask1 p { margin: 0; color: var(--dim); overflow-wrap: anywhere; } .two1 { display: flex; gap: 8px; }
  .lanes1 { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
  .lanes1 a { display: flex; align-items: center; gap: 6px; min-height: 40px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--pane); color: inherit; text-decoration: none; } .lanes1 small { color: var(--dim); }
  .lanes1 a[aria-current] { color: var(--accent); font-weight: 600; box-shadow: inset 0 0 0 1px var(--accent); }
  .made1 { margin-top: 26px; color: var(--dim); font-size: 13px; } .link1 { padding: 4px; border: 0; background: none; color: var(--accent); font: inherit; cursor: pointer; }
  .made1 + .mine1 { margin-top: 4px; }
  .hint2 { margin-bottom: 14px; }
  .pick { min-width: 0; }
  .why1 { margin-top: 4px; overflow: hidden; color: var(--dim); font-size: 13px; text-overflow: ellipsis; white-space: nowrap; }
  .why1 a { color: inherit; } .why1 a:hover { color: var(--accent); }
</style>
