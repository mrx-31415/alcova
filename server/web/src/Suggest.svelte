<script lang="ts">
  import { uncovered } from './lib/uncovered'
  import { onMount } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { again, picture, word } from './lib/answering'
  import { LEAVE, PAUSED } from './lib/exam'
  import { num, time } from './lib/format'
  import type { Block } from './lib/screens'
  import { below, came, looks, LOOKS, unseen, why, type Counts, type Find, type Finds, type Next, type Said, type Shown, type Suggestion } from './lib/suggest'
  import { byId, load, store } from './lib/tags.svelte'
  import Empty from './Empty.svelte'
  /** Scenes a plugin found for a tag, one after another. It only suggests: the tag goes on here, as the change of whoever says so. */
  let { plugin, screen, block, name = 'it' }: { plugin: string; /** The id of the page */ screen: string; block: Extract<Block, { block: 'suggest' }>; name?: string } = $props()
  type Scene = Schemas['Scene']
  type Job = Said & { request: string; put?: boolean }
  const ask = <T,>(what: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${what}`, input)
  let now = $state.raw<Finds | undefined>(), wrong = $state(''), busy = $state(false), held = $state(false), view = $state<Shown>('open'), gone = false, going = false
  const find = $derived(now?.find ?? null), tag = $derived(find?.tag ?? now?.tag ?? null), called = $derived((tag == null ? undefined : byId().get(tag)?.name) ?? name), stopped = $derived(now ? why(now) : '')
  const kinds = $derived(below(store.all?.tags ?? [], tag)), mine = $derived([tag, ...kinds.map(k => k.id)])
  const put = (f: Find) => (now = { ...now, find: f }), count = (c: Counts) => { if (find) put({ ...find, counts: c }) }
  const wait = (ms: number) => new Promise(r => setTimeout(r, ms))
  /** The same again until it arrives: a lost answer mustn't count twice, so it keeps its word. */
  async function surely<T>(f: () => Promise<T>): Promise<T> {
    for (;;) { try { const r = await f(); wrong = ''; return r } catch (e) { if (gone || !again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; await wait(4000); if (gone) throw e } }
  }
  const told = <T,>(what: string, input: object) => { const all = { request: word(), ...input }; return surely(() => ask<T>(what, all)) }
  async function press(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { if (!gone) wrong = (e as Error).message } finally { busy = false } }
  onMount(() => { load().catch(() => { /* It goes by its own name then. */ }); if (!block.waits) press(read); return () => (gone = true) })
  async function read() { now = await ask<Finds>(block.ask.list, block.with); if (looks(find)) follow(); await next() }
  /** Alcova goes on with it by itself. The page looks how far it is, and now and then says again that it should. */
  async function follow() {
    if (going) return
    going = true
    try {
      for (let n = 0; !gone && find && looks(find); n++) {
        try {
          if (n % 30 === 0) held = (await api.post<{ paused: boolean }>(`/screens/${plugin}/${screen}/learn`, { run: find.find })).paused
          await wait(find.note === 'waiting' ? 5000 : 2000); if (gone) return
          // What was just said isn't in an answer that was asked for before it.
          const r = await ask<Finds>(block.ask.list, block.with); if (gone) return
          if (!jobs.length) now = r
          // More is found all the while, also before where the last look ended.
          after = undefined; end = false; if (queue.length < 4) await next()
          wrong = ''
        } catch (e) { if (gone) return; if (!again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; n = -1; await wait(4000) }
      }
    } catch (e) { if (!gone) wrong = (e as Error).message } finally { going = false }
  }
  const start = () => press(async () => { put(await told<Find>(block.ask.start, block.with)); had = []; view = 'open'; fresh(); follow(); await next() })
  const more = () => press(async () => { put(await told<Find>(block.ask.more!, { find: find!.find })); view = 'open'; fresh(); follow(); await next() })
  const stop = () => press(async () => { put(await told<Find>(block.ask.stop, { find: find!.find })) })

  // What was said is sent behind the next picture, in order. The tag goes on first: if telling the plugin fails, it only finds the scene tagged.
  let queue = $state.raw<Suggestion[]>([]), scenes = $state.raw<Record<number, Scene | null>>({}), past = new Set<number>(), jobs = $state.raw<Job[]>([]), had = $state.raw<Said[]>([]), seen = $state(''), broken = $state(''), after: number | null | undefined, end = $state(false), asking = false, sending = false, given = -Infinity
  const it = $derived(queue[0]), scene = $derived(it ? scenes[it.scene] : undefined), src = $derived(it ? picture(it) : ''), ready = $derived(!!it && !!scene && (seen === src || broken === src)), left = $derived(Math.max(0, (find?.counts[view === 'later' ? 'later' : 'open'] ?? 0) - jobs.length))
  function fresh() { queue = []; past = new Set(); after = undefined; end = false }
  async function next() {
    if (asking || !find) return
    asking = true
    try {
      // Some may have got the tag meanwhile, or can't be seen any more. Those are left out, so it may take more than one try.
      while (!gone && queue.length < 4 && !end) {
        const which = view, r = await ask<Next>(which === 'added' ? block.ask.added! : block.ask.next, { find: find.find, ...(which === 'added' ? {} : { later: which === 'later' }), limit: 6, ...(after == null ? {} : { after }) })
        if (gone || which !== view) return
        after = r.after; end = r.after == null; if (!jobs.length && r.counts) count(r.counts)
        const not = which === 'added' ? mine.slice(1) : mine, got = unseen(r.items, [...queue.map(i => i.scene), ...past]), cards = await Promise.all(got.map(i => scenes[i.scene] ?? api.get<Scene>(`/scenes/${i.scene}`).catch(() => null)))
        scenes = { ...scenes, ...Object.fromEntries(got.map((i, n) => [i.scene, cards[n]])) }
        queue = [...queue, ...got.filter((_, n) => cards[n] && !cards[n]!.tags.some(t => not.includes(t.id)))]
      }
    } finally { asking = false }
  }
  const TWICE = 350
  function say(answer: string, on?: number) {
    // A second tap right after an answer was meant for the picture before.
    if (!it || !ready || busy || performance.now() - given < TWICE) return
    given = performance.now(); jobs = [...jobs, { item: it, answer, from: view, tag: on, request: word() }]; past.add(it.scene); queue = queue.slice(1); send()
  }
  async function send() {
    if (sending) return
    sending = true
    try {
      while (jobs.length && find) {
        const j = jobs[0], f = find.find
        if (j.answer === 'added' && !j.put) { j.run = (await surely(() => api.change<Schemas['Edited']>(`/scenes/${j.item.scene}`, { add_tags: [j.tag] }))).run; j.put = true }
        // In a second look the plugin has its answer already.
        const r = j.from === 'added' ? undefined : await surely(() => ask<{ revision: number; counts: Counts }>(block.ask.decide, { request: j.request, find: f, item: j.item.item, revision: j.item.revision, answer: j.answer }))
        // The scene as it is now, so it isn't offered again as one without.
        if (j.answer === 'added') { const { [j.item.scene]: _, ...rest } = scenes; scenes = rest }
        had = [...had, { item: { ...j.item, revision: r?.revision ?? j.item.revision }, answer: j.answer, from: j.from, tag: j.tag, run: j.run }]
        jobs = jobs.slice(1); if (!jobs.length && r) count(r.counts)
        if (queue.length < 4) await next()
      }
    } catch (e) {
      // It wasn't taken, such as when another device answered meanwhile: what the plugin has counts.
      if (!gone) { const m = (e as Error).message; jobs = []; fresh(); await read().catch(() => { /* Said below. */ }); wrong = `Not saved: ${m}` }
    } finally { sending = false }
  }
  const undo = () => press(async () => {
    const s = had.at(-1)
    if (!s || jobs.length || !find) return
    if (s.answer === 'added') {
      if (s.run != null) await api.post(`/runs/${s.run}/undo`, {})
      const now = await api.get<Scene>(`/scenes/${s.item.scene}`)
      // Its tags were changed again since, or it had the tag before.
      scenes = { ...scenes, [now.id]: now }
      if (now.tags.some(t => t.id === s.tag)) { had = had.slice(0, -1); throw new Error(`${now.title} keeps the tag, because its tags were changed since. Take it off on the scene’s page.`) }
    }
    const r = s.from === 'added' ? undefined : await told<{ revision: number; counts: Counts }>(block.ask.undo, { find: find.find, item: s.item.item, revision: s.item.revision }), to: Shown = s.from === 'added' ? 'added' : 'open'
    had = had.slice(0, -1); if (r) count(r.counts); past.delete(s.item.scene)
    if (view !== to) { view = to; fresh() }
    queue = [{ ...s.item, revision: r?.revision ?? s.item.revision }, ...queue]; if (!scenes[s.item.scene]) scenes = { ...scenes, [s.item.scene]: await api.get<Scene>(`/scenes/${s.item.scene}`) }; await next()
  })
  const turn = (to: Shown) => press(async () => { view = to; fresh(); await next() })
  const ahead = $derived(ready ? queue.slice(1, 3).map(picture) : [])
  /** What can be pressed: each tag with a button and key of its own, and what adds none. */
  const adds = $derived([...(view === 'added' || tag == null ? [] : [{ id: tag, name: called, key: 'y' }]), ...kinds.map((k, i) => ({ id: k.id, name: k.name, key: String(i + 1) }))])
  const nots = $derived(view === 'added' ? [['left', 'Leave it', 'n']] : [['rejected', 'Reject', 'n'], ['later', 'Later', 'l']])
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || !it || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open]')) return
    const k = e.key.toLowerCase(), on = adds.find(a => a.key === k), not = nots.find(n => n[2] === k)
    if (on) say('added', on.id); else if (not) { if (not[0] !== view) say(not[0]) } else if (e.key === 'z') undo(); else return
    e.preventDefault()
  }
</script>

<svelte:window onkeydown={key} />
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if block.waits}<Empty text="Choose something above to begin." />
{:else if !now}<div class="box4" aria-busy="true"></div>
{:else}
  <div class="sug4">
    {#if it}
      <section class="one4" aria-label="Suggestion">
        <div class="ask4"><h2>{view === 'added' ? `Which kind of ${called}?` : `${called}?`}</h2><p role="status">{view === 'added' ? 'It has this tag already' : `${num(Math.max(left, queue.length))} ${view === 'later' ? 'for later' : 'to look at'}`}</p></div>
        <a class="to4" href="#/scene/{it.scene}/{Math.floor(it.at)}"><b>{scene?.title ?? ''}</b><small>Open it at {time(it.at)}</small></a>
        <div class="shot4" {@attach uncovered} class:ready>{#key src}<img {src} alt="The scene at {time(it.at)}" onload={() => (seen = src)} onerror={() => (broken = src)} />{/key}{#if broken === src}<p>This picture can’t be shown. Open the scene to look.</p>{/if}</div>
        {#each ahead as a (a)}<img class="ahead4" src={a} alt="" />{/each}
      </section>
    {:else if !looks(find)}
      <section class="box4" aria-label="Find scenes">
        <h2>{find?.state === 'ready' ? (view === 'later' ? 'Nothing is left for later' : view === 'added' ? 'That was the second look' : 'You looked at all of them') : `Find scenes with ${called}`}</h2>
        {#if stopped}<p>{stopped}</p>{:else if find?.state !== 'ready'}<p>It looks for scenes without this tag where it is sure to see it, and shows them to you. No scene gets the tag until you say so. Scenes from studios set aside for exams are left out.</p>{/if}
        {#if find && came(find.counts)}<p>{came(find.counts)}.</p>{/if}
        {#if find?.state === 'ready' && block.ask.more}{#if find.more}<button class="do main" disabled={busy || !!jobs.length} onclick={more}>Find more</button>{:else}<p class="dim4">It has nothing more to suggest now.</p>{/if}
        {:else if !now.why || now.why === 'ok'}<button class="do" class:main={find?.state !== 'ready'} disabled={busy} onclick={start}>{find ? 'Look again' : 'Find scenes'}</button>{/if}
      </section>
    {/if}
    {#if it || had.length}<div class="says4" data-bar role="group" aria-label="Answer">{#if it}<div class="adds4">{#each adds as a (a.id)}<button class="do main" disabled={!ready || busy} onclick={() => say('added', a.id)}>Add {a.name}<kbd aria-hidden="true">{a.key.toUpperCase()}</kbd></button>{/each}</div>
        {#each nots as [w, text, k] (w)}<button class="do" disabled={!ready || busy || w === view} onclick={() => say(w)}>{text}<kbd aria-hidden="true">{k.toUpperCase()}</kbd></button>{/each}{/if}
      <button class="do back4" disabled={!had.length || !!jobs.length || busy} onclick={undo}>Undo<kbd aria-hidden="true">Z</kbd></button></div>{/if}
    {#if find && looks(find)}
      <section class="box4" aria-label="Looking"><h2>{LOOKS[find.state] ?? 'Looking for scenes'}</h2>
        {#if find.total > 1}<i class="meter" aria-hidden="true"><i style:width="{(find.done / find.total) * 100}%"></i></i><p class="dim4">{num(find.done)} of {num(find.total)}</p>{/if}
        <p class="dim4" role="status">{held ? PAUSED : find.note === 'waiting' ? 'Your machine is busy with other work, or asleep. This goes on after it.' : 'What it finds shows here as it comes.'} {LEAVE}</p>
        <button class="do" disabled={busy} onclick={stop}>Stop</button></section>
    {/if}
    {#if find}<div class="sw4">
      {#if view !== 'open'}<button class="do" disabled={busy || !!jobs.length} onclick={() => turn('open')}>Back to the others</button>{/if}
      {#if view !== 'later' && find.counts.later}<button class="do" disabled={busy || !!jobs.length} onclick={() => turn('later')}>Look at those for later ({num(find.counts.later)})</button>{/if}
      {#if view !== 'added' && block.ask.added && kinds.length && find.counts.added}<button class="do" disabled={busy || !!jobs.length} onclick={() => turn('added')}>Say which kind the added ones are</button>{/if}
    </div>{/if}
  </div>
{/if}

<style>
  .sug4, .one4 { display: grid; gap: 14px; max-width: 1100px; } .sug4 h2 { margin: 0; font-size: 20px; } .sw4 { display: flex; flex-wrap: wrap; gap: 8px; } .sw4:empty { display: none; }
  .box4 { display: grid; gap: 12px; justify-items: start; max-width: 640px; padding: 18px; border-radius: calc(18px * var(--rs)); background: var(--bg2); } .box4:empty { min-height: 180px; } .box4 p { max-width: 60ch; } .box4 .meter { width: 100%; } .dim4 { color: var(--dim); font-size: 14px; }
  .ask4 { display: grid; grid-template-columns: 1fr auto; gap: 4px 12px; align-items: baseline; } .ask4 p { color: var(--dim); font-variant-numeric: tabular-nums; }
  .shot4 { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); place-items: center; width: 100%; height: min(52dvh, 62vw); overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); } .shot4 img { grid-area: 1/1; width: 100%; height: 100%; object-fit: contain; opacity: 0; } .shot4.ready img { opacity: 1; } .shot4 p { grid-area: 1/1; padding: 16px; text-align: center; }
  .to4 { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 12px; justify-self: start; min-width: 0; min-height: 44px; margin: -8px 0; max-width: 100%; color: var(--ink); text-decoration: none; } .to4 b { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .to4 small { color: var(--accent); font-size: 14px; }
  .ahead4 { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .says4 { position: sticky; z-index: 14; bottom: 0; display: flex; flex-wrap: wrap; gap: 8px; padding: 10px 0; background: var(--bg); } .says4 .do { min-height: 56px; font-size: 17px; user-select: none; -webkit-user-select: none; touch-action: manipulation; } .adds4 { flex: 1 0 100%; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(140px, 45%), 1fr)); gap: 8px; } .says4 > .do { flex: 1; min-height: 48px; } .says4 .do:disabled { opacity: .45; }
  kbd { display: none; margin-left: 8px; font: inherit; font-size: 13px; opacity: .7; } @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } .shot4 { height: min(48dvh, 46vw); } }
  @media (max-width: 760px) { .says4 { bottom: calc(76px + env(safe-area-inset-bottom)); } .shot4 { height: min(38dvh, 62vw); } }
</style>
