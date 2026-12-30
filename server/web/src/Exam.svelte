<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { api } from './lib/api'
  import { again, picture, word } from './lib/answering'
  import { ENDED, FEW, last, LEAVE, NONE, learns, others, pause, PAUSED, SAME, STEPS, told, VERDICTS, why, type Pair, type Pairs, type Panel, type Result, type Round, type Run, type Shot } from './lib/exam'
  import { num, time } from './lib/format'
  import type { Block } from './lib/screens'
  import Alike from './Alike.svelte'
  import { uncovered } from './lib/uncovered'
  import Empty from './Empty.svelte'
  /** A plugin learns from the answers about one thing, then is examined: people say what is in pictures it never saw. What it thinks of
   * them isn't told before, not even that a picture is there for it. */
  let { plugin, screen, block, name = 'it', about = '', means }: { plugin: string; /** The id of the page */ screen: string; block: Extract<Block, { block: 'exam' }>; name?: string; about?: string; /** What the plugin says another one is */ means?: (id: string) => string | undefined } = $props()
  const ask = <T,>(what: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${what}`, input)
  let runs = $state.raw<Run[]>([]), rounds = $state.raw<Round[]>([]), same = $state(false), there = $state(false), wrong = $state(''), busy = $state(false), gone = false
  const run = $derived(last(runs, 'run')), round = $derived(last(rounds.filter(r => r.run === run?.run), 'round')), step = $derived(STEPS.findIndex(s => s[0] === run?.state))
  const done = $derived(rounds.filter(r => r.state === 'done').sort((a, b) => b.round - a.round)), opened = $derived(!!round && round.state === 'open')
  const put = (r: Run) => (runs = [...runs.filter(x => x.run !== r.run), r]), hold = (r: Round) => (rounds = [...rounds.filter(x => x.round !== r.round), r])
  const wait = (ms: number) => new Promise(r => setTimeout(r, ms))
  /** The same again until it arrives: a lost answer mustn't count twice, so it keeps its word. */
  async function surely<T>(what: string, input: object): Promise<T> {
    const all = { request: word(), ...input }
    for (;;) {
      try { const r = await ask<T>(what, all); wrong = ''; return r } catch (e) { if (gone || !again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; await wait(4000); if (gone) throw e }
    }
  }
  type List = { runs: Run[]; rounds: Round[]; /** An exam was about just what it would learn from now */ unchanged?: boolean }
  async function look() { const r = await ask<List>(block.ask.list, block.with); if (!gone) { runs = r.runs; rounds = r.rounds; same = !!r.unchanged; wrong = '' } }
  onMount(() => { if (!block.waits) read(); return () => (gone = true) })
  async function read() {
    try { await Promise.all([look(), block.ask.pair && ask<Pairs>(block.ask.pair.list, block.with).then(p => (pairs = p))]); if (gone) return; there = true; if (moves) follow(); else if (opened) next(); else if (done[0]) show(done[0].round) } catch (e) { wrong = (e as Error).message }
  }
  let going = false, held = $state(false)
  const moves = $derived(learns(run) || round?.state === 'drawing')
  /** Alcova goes on with it by itself. The page only looks how far it is, and now and then says again that it should, in case that failed. */
  async function follow() {
    if (going) return
    going = true
    try {
      for (let n = 0; !gone && run && moves; n++) {
        try {
          if (n % 30 === 0) held = (await api.post<{ paused: boolean }>(`/screens/${plugin}/${screen}/learn`, { run: run.run, draw: !learns(run) })).paused
          await wait(pause(run)); if (gone) return
          await look(); if (gone) return
        } catch (e) { if (gone) return; if (!again(e)) throw e; wrong = `${(e as Error).message}. Trying again.`; n = -1; await wait(4000) }
      }
      if (!gone && opened) { queue = []; past = new Set(); next() }
    } catch (e) { if (!gone) wrong = (e as Error).message } finally { going = false }
  }
  async function press(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f() } catch (e) { if (!gone) wrong = (e as Error).message } finally { busy = false } }
  const learn = () => press(async () => { put(await surely<Run>(block.ask.start, block.with)); follow() })
  const stop = () => press(async () => { put(await surely<Run>(block.ask.stop, { run: run!.run })) })
  const draw = () => press(async () => {
    hold(await surely<Round>(block.ask.draw, { run: run!.run }))
    if (moves) follow(); else if (opened) { queue = []; past = new Set(); next() }
  })

  // Two things that look alike, compared by someone who isn't told why a picture is there.
  let comparing = $state(false), peer = $state(''), signs = $state({ target: '', peer: '' })
  const peers = $derived(block.ask.compare && run && ['ready', 'blocked'].includes(run.state) ? (run.answers?.apart ?? []).filter(a => a.pair) : []), against = $derived(peers.find(p => p.class === (run?.panel?.peer ?? peer)) ?? peers[0])
  const panelled = (p: Panel) => put({ ...run!, panel: { signs: run!.panel?.signs, ...p } })
  const compare = () => press(async () => { const t = { target: signs.target.trim(), peer: signs.peer.trim() }; panelled(await surely<Panel>(block.ask.compare!.start, { run: run!.run, peer: against!.class, ...(t.target && t.peer ? { signs: t } : {}) })); comparing = true })

  // A short round about two things that get mixed up, for it to learn from.
  let pairs = $state.raw<Pairs>({ peers: [], more: false }), pairing = $state(false), chosen = $state('')
  const free = $derived(others(pairs)), mate = $derived(free.find(p => p.class === chosen) ?? free[0]), latest = $derived(pairs.round), named = (id: string) => pairs.peers.find(p => p.class === id)?.name ?? 'the other'
  const paired = (round: Pair) => (pairs = { ...pairs, round })
  const pair = () => press(async () => { paired(await surely<Pair>(block.ask.pair!.start, { ...block.with, peer: mate!.class })); pairing = true })
  /** What was said may allow another round, and is new to learn from. */
  const unpair = () => press(async () => { pairing = false; const [p] = await Promise.all([ask<Pairs>(block.ask.pair!.list, block.with), look()]); pairs = p })

  // The exam. What was said is sent behind the next picture, in order.
  let queue = $state.raw<Shot[]>([]), past = new Set<number>(), jobs = $state.raw<{ item: Shot; answer: string; request: string }[]>([]), seen = $state(''), broken = $state(''), sending = false, asking = false, given = -Infinity
  const shot = $derived(queue[0]), src = $derived(shot ? picture(shot) : ''), ready = $derived(!!shot && seen === src), said = $derived((round?.done ?? 0) + jobs.length)
  async function next() {
    if (asking || !round) return
    asking = true
    try { const r = await ask<{ items: Shot[] }>(block.ask.next, { round: round.round }); if (!gone) { const had = new Set(queue.map(i => i.item)); queue = [...queue, ...r.items.filter(i => !had.has(i.item) && !past.has(i.item))]; wrong = '' } } catch (e) { if (!gone) wrong = (e as Error).message } finally { asking = false }
  }
  const TWICE = 350
  function say(answer: string) {
    // A second tap right after an answer was meant for the picture before. One that can't be shown can only be unsure.
    if (!shot || !(ready || (broken === src && answer === 'unsure')) || performance.now() - given < TWICE) return
    given = performance.now(); jobs = [...jobs, { item: shot, answer, request: word() }]; past.add(shot.item); queue = queue.slice(1); send()
  }
  async function send() {
    if (sending) return
    sending = true
    try {
      while (jobs.length && round) {
        const j = jobs[0], r = await surely<Round>(block.ask.answer, { request: j.request, round: round.round, item: j.item.item, answer: j.answer })
        jobs = jobs.slice(1); hold(r)
        if (r.state === 'done') show(r.round); else if (queue.length < 3) next()
      }
    } catch (e) {
      // It wasn't taken, such as when another device answered meanwhile: what the plugin has counts.
      if (!gone) { jobs = []; queue = []; past = new Set(); await read(); wrong = `Not saved: ${(e as Error).message}` }
    } finally { sending = false }
  }
  const undo = () => press(async () => { if (!round || jobs.length || !round.done) return; hold(await surely<Round>(block.ask.undo, { round: round.round, done: round.done })); queue = []; past = new Set(); await next() })
  const ahead = $derived(ready ? queue.slice(1, 3).map(picture) : [])

  let result = $state.raw<Result | undefined>(), which = $state(0)
  async function show(n: number) { which = n; try { const r = await ask<Result>(block.ask.result, { round: n }); if (which === n) result = r } catch (e) { wrong = (e as Error).message } }
  const numbered = $derived(new Map([...done].reverse().map((r, i) => [r.round, i + 1] as const)))
  const WORDS: [string, string, string][] = [['no', 'No', 'n'], ['unsure', 'Unsure', 'u'], ['yes', 'Yes', 'y']]
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || !opened || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open]')) return
    const w = WORDS.find(w => w[2] === e.key.toLowerCase())
    if (w) say(w[0]); else if (e.key === 'z') undo(); else return
    e.preventDefault()
  }
  $effect(() => { void src; untrack(() => (broken = '')) })
</script>

<svelte:window onkeydown={key} />
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if block.waits}<Empty text="Choose something above to begin." />
{:else if !there}<div class="box1" aria-busy="true"></div>
{:else if comparing && run?.panel && against && block.ask.compare}<Alike {plugin} ask={block.ask.compare} of={{ run: run.run }} panel={run.panel} {name} other={against.name} put={panelled} /><button class="do leave1" onclick={() => (comparing = false)}>{run.panel.state === 'done' ? 'Close' : 'Go on later'}</button>
{:else if pairing && latest && block.ask.pair}<Alike {plugin} ask={block.ask.pair} of={{ round: latest.round }} panel={latest} {name} other={named(latest.peer)} about={{ target: about, peer: means?.(latest.peer) ?? '' }} put={paired} /><button class="do leave1" onclick={unpair}>{latest.state === 'done' ? 'Close' : 'Go on later'}</button>
{:else if opened && round}
  <section class="exam1" aria-label="Exam">
    <div class="ask1"><h2>{name}?</h2><p role="status">{Math.min(said + 1, round.total)} of {round.total}</p>{#if about}<p class="what1">{about}</p>{/if}<i class="meter" aria-hidden="true"><i style:width="{(said / round.total) * 100}%"></i></i></div>
    <div class="shot1" {@attach uncovered} class:ready>{#if shot}{#key src}<img {src} alt="The scene at {time(shot.at)}" onload={() => (seen = src)} onerror={() => (broken = src)} />{/key}{#if broken === src}<p>This picture can’t be shown. Say unsure to go on.</p>{/if}{/if}</div>
    {#each ahead as a (a)}<img class="ahead1" src={a} alt="" />{/each}
    <div class="says1" data-bar role="group" aria-label="Answer">{#each WORDS as [w, text, k] (w)}<button class="do {w}1" disabled={!ready && !(broken === src && w === 'unsure')} onclick={() => say(w)}>{text}<kbd aria-hidden="true">{k.toUpperCase()}</kbd></button>{/each}
      <button class="do back1" disabled={!round.done || !!jobs.length || busy} onclick={undo}>Undo<kbd aria-hidden="true">Z</kbd></button></div>
  </section>
{:else}
  <div class="exam1">
    {#if learns(run) && run}
      <section class="box1" aria-label="Learning"><h2>It is learning {name}</h2>
        <ol>{#each STEPS as [s, text], i (s)}<li class:on1={i === step} class:off1={i > step} aria-current={i === step ? 'step' : undefined}>{text}{#if i === step && run.total > 1}<small>{num(run.done)} of {num(run.total)}</small><i class="meter" aria-hidden="true"><i style:width="{(run.done / run.total) * 100}%"></i></i>{:else if i < step}<small>Done</small>{/if}</li>{/each}</ol>
        <p class="dim2" role="status">{held ? PAUSED : run.note === 'waiting' ? 'Your machine is busy with other work, such as indexing. This goes on after it.' : 'This takes some minutes.'} {LEAVE}</p>
        <button class="do" disabled={busy} onclick={stop}>Stop</button></section>
    {:else if round?.state === 'drawing' && run}<section class="box1"><h2>Choosing pictures for the exam</h2><p role="status">{held ? PAUSED : 'This can take some minutes when the vision model helps, and longer when your machine is busy.'} {LEAVE}</p></section>
    {:else if run?.state === 'ready' && !(round?.state === 'done')}
      <section class="box1"><h2>{(round && NONE[round.state]?.(round)[0]) || 'Ready for the exam'}</h2>
        <p>{(round && NONE[round.state]?.(round)[1]) || 'You get pictures from studios it never learned from, and say whether each shows it. You only hear afterwards what it thought.'}</p>{#if run.hybrid === 'few-checks'}<p class="dim2">{FEW}</p>{/if}{#if same}<p class="same1">{SAME}</p>{/if}
        <div class="row1">{#if !round || !NONE[round.state]}<button class="do" class:main={!same} disabled={busy} onclick={draw}>Start the exam</button>{/if}<button class="do" disabled={busy} onclick={learn}>Learn again</button></div></section>
    {:else if !(round?.state === 'done')}
      <section class="box1"><h2>{run?.state === 'blocked' ? 'It can’t learn this yet' : `Teach it ${name}`}</h2>
        <p>{run?.state === 'blocked' ? why(run) : 'It learns from the answers you gave and has the vision model look at more pictures. Then you examine it on pictures from studios it never saw.'}</p>
        <button class="do main" disabled={busy} onclick={learn}>{run ? 'Try again' : 'Start learning'}</button></section>
    {/if}
    {#if block.ask.pair && !learns(run) && (latest || mate)}<section class="box1" aria-label="Mixed up"><h2>{name} or {named(latest && latest.state === 'open' ? latest.peer : (mate?.class ?? latest!.peer))}?</h2>
      {#if latest?.state === 'open'}<p>You looked at {num(latest.done)} of {num(latest.total)} pictures.</p><button class="do main" disabled={busy} onclick={() => (pairing = true)}>Go on</button>
      {:else}{#if mate}<p>{latest?.peer === mate.class ? 'You found some that it mixes up. A few more like these help the most.' : 'Say which of the two is in a few pictures. It learns from these answers, for both.'}</p>
        {#if free.length > 1}<label><span>Together with</span><select bind:value={() => mate.class, v => (chosen = v)}>{#each free as p (p.class)}<option value={p.class}>{p.name}</option>{/each}</select></label>{/if}{:else}<p>You did this round. Learn again when you have given more answers, or right away.</p>{/if}
        <div class="row1">{#if mate}<button class="do" class:main={same || !run} disabled={busy} onclick={pair}>{latest?.peer === mate.class ? 'Some more' : 'Look at some'}</button>{/if}{#if latest}<button class="do" disabled={busy} onclick={() => (pairing = true)}>What you said</button>{/if}</div>{/if}</section>{/if}
    {#if against}<section class="box1" aria-label="Look-alikes"><h2>{name} or {against.name}?</h2>
      {#if run?.panel}<p>{run.panel.state === 'done' ? 'You compared them.' : `You looked at ${num(run.panel.done)} of ${num(run.panel.total)} pictures.`}</p><button class="do" class:main={run.panel.state !== 'done'} disabled={busy} onclick={() => (comparing = true)}>{run.panel.state === 'done' ? 'What you saw' : 'Go on'}</button>
      {:else}<p>Say which of the two is in some pictures. That shows whether it can tell them apart, or why not. It learns nothing from these answers.</p>
        {#if peers.length > 1}<label><span>Compare with</span><select bind:value={peer}>{#each peers as p (p.class)}<option value={p.class}>{p.name}</option>{/each}</select></label>{/if}
        <label><span>How can you see it is {name}?</span><input type="text" bind:value={signs.target} maxlength="60" autocomplete="off" placeholder="Not needed" /></label>
        <label><span>How can you see it is {against.name}?</span><input type="text" bind:value={signs.peer} maxlength="60" autocomplete="off" placeholder="Not needed" /></label>
        <button class="do" disabled={busy} onclick={compare}>Compare them</button>{/if}</section>{/if}
    {#if result && which}
      <section class="box1" aria-label="Result"><p class="dim2">Exam {numbered.get(which) ?? ''}</p><h2 class="v1 {result.verdict}1">{VERDICTS[result.verdict] ?? VERDICTS.unknown}</h2>
        {#each told(result) as t (t)}<p>{t}</p>{/each}
        {#if round?.state === 'done' && which === round.round && !learns(run)}<div class="row1"><button class="do" class:main={result.verdict === 'unknown'} disabled={busy} onclick={draw}>Another exam</button><button class="do" class:main={result.verdict === 'fail' && !same} disabled={busy} onclick={learn}>Learn again</button></div>
          {#if same && result.verdict !== 'unknown'}<p class="same1">{SAME}</p>{:else if result.verdict === 'fail'}<p class="dim2">It does better after more answers, above all about what is easily taken for it.</p>{/if}{/if}</section>
    {/if}
    {#if done.length > 1}<div class="row1" role="group" aria-label="Exams">{#each done as r (r.round)}<button class="do" aria-pressed={which === r.round} onclick={() => show(r.round)}>Exam {numbered.get(r.round)}</button>{/each}</div>{/if}
  </div>
{/if}

<style>
  .exam1 { display: grid; gap: 14px; max-width: 1100px; } .exam1 h2 { margin: 0; font-size: 20px; }
  .box1 { display: grid; gap: 12px; justify-items: start; max-width: 640px; padding: 18px; border-radius: calc(18px * var(--rs)); background: var(--bg2); } .box1:empty { min-height: 180px; } .box1 p { max-width: 60ch; }
  .dim2, .box1 small { color: var(--dim); font-size: 14px; } .row1 { display: flex; flex-wrap: wrap; gap: 8px; } .row1 [aria-pressed=true] { box-shadow: inset 0 0 0 2px var(--accent); }
  ol { display: grid; gap: 10px; width: 100%; margin: 0; padding: 0; list-style: none; } li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; } li .meter { flex: 1 0 100%; } .on1 { font-weight: 600; } .on1 small { font-weight: 400; } .off1 { color: var(--dim); }
  .box1 label { display: grid; gap: 6px; width: 100%; font-weight: 600; font-size: 15px; } .box1 :is(input, select) { width: 100%; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font: inherit; font-size: 16px; font-weight: 500; } .leave1 { margin-top: 12px; }
  .same1 { padding-left: 12px; border-left: 3px solid var(--accent); }
  .v1 { font-size: 26px !important; } .pass1 { color: var(--accent); }
  .ask1 { display: grid; grid-template-columns: 1fr auto; gap: 4px 12px; align-items: baseline; } .ask1 p { color: var(--dim); font-variant-numeric: tabular-nums; } .what1, .ask1 .meter { grid-column: 1 / -1; } .what1 { max-width: 80ch; font-size: 14px; }
  .shot1 { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); place-items: center; width: 100%; height: min(52dvh, 62vw); overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); } .shot1 img { grid-area: 1/1; width: 100%; height: 100%; object-fit: contain; opacity: 0; } .shot1.ready img { opacity: 1; } .shot1 p { grid-area: 1/1; padding: 16px; text-align: center; }
  .ahead1 { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .says1 { position: sticky; z-index: 14; bottom: 0; display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; padding: 10px 0; background: var(--bg); } .says1 .do { min-height: 56px; font-size: 17px; user-select: none; -webkit-user-select: none; touch-action: manipulation; } .says1 .back1 { grid-column: 1; min-height: 44px; font-size: 15px; } .says1 .do:disabled { opacity: .45; }
  kbd { display: none; margin-left: 8px; color: var(--dim); font: inherit; font-size: 13px; } @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } .shot1 { height: min(60dvh, 46vw); } }
  @media (max-width: 760px) { .says1 { bottom: calc(76px + env(safe-area-inset-bottom)); } .shot1 { height: min(40dvh, 62vw); } }
</style>
