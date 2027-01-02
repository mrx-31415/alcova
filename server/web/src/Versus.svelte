<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, picture, type Schemas } from './lib/api'
  import { again, trying, word } from './lib/answering'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { confetti, middle, shout, sparks } from './lib/juice'
  import { after as next, ask, begin, FINALS, over, PLACED, two as keyFor, type Run, type Two, type World } from './lib/matchups'
  import { keyOf, KEYS, left, moves, QUESTIONS, tells, type Job, type Kind, type Moved, type Pair, type Way } from './lib/versus'
  import { closed, opened, scored, tier, type Round } from './lib/quick'
  import { address, icon } from './lib/screens'
  import { everyone, whoAsks, whoSays, whoWas, type Who } from './lib/who'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  import VersusBoard from './VersusBoard.svelte'
  import VersusModes from './VersusModes.svelte'
  import VersusLadder from './VersusLadder.svelte'
  import VersusProgress from './VersusProgress.svelte'
  import VersusRate from './VersusRate.svelte'
  import VersusSide from './VersusSide.svelte'
  import VersusStandings from './VersusStandings.svelte'
  /** Two to choose between, one pair after another. The next one is there at once: what was said is sent behind it, and kept until
   * the server has it. */
  let { kind }: { kind: Kind } = $props()
  const store = $derived(`picks/${app.me?.profile}/${kind}`)
  type Next = { run: Run; two: Two | null }
  let jobs = $state.raw<Job[]>([]), done = $state.raw<{ id?: number; job: Job }[]>([]), picked = $state(0), sending = false, undoing = $state(false), wrong = $state(''), stuck = $state(''), chosen = $state<Way | ''>('')
  let ladder = $state.raw<Schemas['Ladder'] | null>(null), moved = $state.raw<Moved[]>([]), sound = $state({ left: false, right: false }), rating = $state(false), said = $state(''), asks = 0
  // Who can come up, how the two are chosen, who is asked about now, and what comes after each answer to that.
  let who = $state.raw<Who>(everyone()), world = $state.raw<World | null>(null), run = $state.raw<Run>(begin.mixed()), pair = $state.raw<Pair | null>(null), after = $state.raw<Partial<Record<Way, Next>>>({}), ready = $state.raw(new Map<string, Pair>()), loading = $state(true)
  /** What each pick on the way here was made in, for Undo. */
  const was = new Map<string, { run: Run; met?: number; round: Round | null }>()
  const at = $derived(new Map(ladder?.rungs.map((r, i) => [r.id, { r, place: i + 1 }])))
  // Picks in a row, what the last one did, and the minute of a quick round.
  let streak = $state(0), ended = $state(0), told = $state.raw<ReturnType<typeof tells>>(null), round = $state.raw<Round | null>(null), clock = $state(0), high = $state(0), since = 0, matches = $state(false)
  const base = $derived(`#/screen/${app.path[1]}/${app.path[2]}`), page = $derived(`${base}/%7B%7D/ladder`), whole = $derived(app.path[4] === 'ladder'), bests = $derived(`matchups/quick/${app.me?.profile}/${kind}`)
  const counts = $derived(new Map(ladder?.rungs.map(r => [r.id, r.won + r.lost + r.same])))
  const others = $derived((app.me?.screens ?? []).filter(s => s.plugin === app.path[1] && s.id !== app.path[2]).map(s => ({ name: s.name, to: address(s.plugin, s.id), icon: icon(s.icon) })))
  /** How much is above the two. Their clips take what is left, so that both end above the buttons: two under each other, or a large one where two would be small. */
  let above = $state(0), clips = $state(1), low = $state(false), clip = $state(0)
  let around: HTMLElement | undefined
  const look = () => { let y = 0; for (let e = around?.querySelector<HTMLElement>('.vsnow .vspair') ?? null; e; e = e.offsetParent as HTMLElement | null) y += e.offsetTop; if (!y) return
    if (Math.abs(y - above) > 1) above = y
    const phone = innerWidth <= 760, left = innerHeight - above - 84, tall = (head: number, n: number) => Math.floor((left - head - 10 * n) / n)
    low = !phone && tall(124, 2) < 190; clips = phone || (low && tall(56, 2) < 190) ? 1 : 2; clip = Math.max(120, tall(low ? 56 : 124, clips)) }
  /** When a pair comes, before it is drawn: else its clips have no height until the next look. */
  const came = (pair: HTMLElement) => { around ??= pair.closest<HTMLElement>('.versus') ?? undefined; untrack(look) }
  const room = (box: HTMLElement) => {
    around = box
    let f = 0; const w = new ResizeObserver(() => { cancelAnimationFrame(f); f = requestAnimationFrame(look) }); w.observe(document.body); w.observe(box); addEventListener('resize', look); untrack(look)
    return () => { around = undefined; w.disconnect(); removeEventListener('resize', look); cancelAnimationFrame(f) }
  }
  let given = -Infinity, turn = 0, step = 0
  /** What was pressed before the page knew what comes next, and what is said while something takes long. */
  let soon: Way | '' = '', slow = $state(''), misses = 0, resend: ReturnType<typeof setTimeout> | undefined
  const rest = (ms: number) => new Promise(r => setTimeout(r, ms))
  /** Asks again a few times when the server is busy, as long as someone still waits for it. */
  async function patient<T>(ask: () => Promise<T>, still: () => boolean): Promise<T> {
    for (let missed = 1; ; missed++) try { const r = await ask(); if (still()) slow = ''; return r } catch (e) {
      if (!still() || missed > 4 || !again(e) || (e as { status?: number }).status === 401) throw e
      slow = trying(e, missed); await rest(600 * 2 ** missed); if (!still()) throw e
    }
  }
  $effect(() => () => clearTimeout(resend))
  const sides = ['left', 'right'] as const, still = matchMedia('(prefers-reduced-motion: reduce)'), ways = ['left', 'right', 'tie', 'later'] as const
  /** The pairs that can come next are made already, so that their clips are on their way. */
  const ahead = $derived.by(() => { const l = new Map<string, Pair>(); for (const w of ways) { const t = after[w]?.two, p = t && ready.get(keyFor(...t)); if (p && p !== pair) l.set(keyOf(p), p) } return [...l.values()].slice(0, 2) })

  $effect(() => { const s = store; untrack(() => {
    turn++; clearTimeout(resend); misses = 0; soon = chosen = ''; slow = ''; done = []; was.clear(); wrong = stuck = said = ''; ladder = null; moved = []; streak = ended = 0; told = null; round = null; high = +(localStorage.getItem(bests) ?? 0) || 0; world = null; pair = null; run = begin.mixed(); who = whoWas(localStorage.getItem(`matchups/${s}`))
    try { jobs = left(localStorage.getItem(s)) } catch { jobs = [] }
    if (jobs.length) send()
    gather()
  }) })
  /** Everyone who can come up, and the first two. The run starts again: it was made for others. */
  async function gather() {
    const mine = turn, me = ++step, k = kind, still = () => mine === turn && me === step; loading = true; wrong = slow = ''
    try {
      const all = Promise.all([patient(() => api.post<Schemas['ChoicesFrom']>('/me/pairs/from', whoAsks(k, who)), still), patient(() => api.get<Schemas['PairsNext']>(`/me/pairs?kind=${k}&limit=20`), still), ladder ? undefined : climb([])])
      all.catch(() => {})
      // Mostly all of it is there at once. When it isn't, the first two don't wait for the rest.
      let first: Two | undefined
      if (!pair && !world && whoSays(who) === whoSays(everyone()) && !(await Promise.race([all.then(() => true, () => true), rest(400)])) && still()) {
        const one = (await Promise.race([all.then(() => null), api.get<Schemas['PairsNext']>(`/me/pairs?kind=${k}&limit=1`).catch(() => null)]))?.pairs[0]
        if (still() && one && !jobs.some(j => keyOf(j.pair) === keyOf(one))) { pair = one; first = [one.left.id, one.right.id] }
      }
      const [from, made] = await all
      if (!still()) return
      if (!done.length && !jobs.length) picked = made.picked
      const w: World = { all: from.all, by: new Map(from.all.map(o => [o.id, o])), ladder: [], picks: new Map(), met: new Map(from.met.map(([a, b, x]) => [keyFor(a, b), x])), later: new Set(from.later.map(([a, b]) => keyFor(a, b))), given: made.pairs.map(p => [p.left.id, p.right.id]) }
      ready = new Map(made.pairs.map(p => [keyOf(p), p]))
      // What was said but isn't saved yet, the server doesn't know.
      for (const j of jobs) knows(w, j.pair, j.says)
      if (first && pair) ready.set(keyOf(pair), pair)
      stands(w); world = w; await go({ run: begin.mixed(), two: first ?? ask(begin.mixed(), w) })
    } catch (e) { if (still()) { if (!world) pair = null; soon = chosen = ''; slow = ''; wrong = (e as Error).message; loading = false } }
  }
  function stands(w: World) { w.ladder = ladder?.rungs.map(r => r.id) ?? []; w.picks = new Map(ladder?.rungs.map(r => [r.id, r.won + r.lost + r.same])) }
  function knows(w: World, p: Pair, says: Way) { const k = keyOf(p); if (says === 'later') w.later.add(k); else w.met.set(k, says === 'left' ? p.left.id : says === 'right' ? p.right.id : 0) }
  /** Has what is needed to show these, all in one question. */
  async function fetch(l: (Two | null | undefined)[], still: () => boolean) {
    const need = [...new Map(l.filter(t => !!t).filter(t => !ready.has(keyFor(...t))).map(t => [keyFor(...t), t])).values()]
    if (!need.length) return
    const k = kind, got = await patient(() => api.post<Pair[]>('/me/pairs/show', { kind: k, pairs: need }), still)
    ready = new Map([...[...ready].slice(-60), ...got.map(p => [keyOf(p), p] as const)])
    for (const p of got) for (const s of sides) { const h = p[s].scenes[0]?.cover; if (h) new Image().src = picture(h, 960) }
  }
  /** Asks about these two, and makes ready what can come after. */
  async function go(n: Next) {
    const me = ++step, w = world!, still = () => me === step
    run = n.run; loading = true; slow = ''
    try {
      // One that is gone meanwhile can't be shown. Then it is as if it was left out.
      for (let i = 0; n.two && i < 20; i++) {
        await fetch([n.two], still); if (me !== step) return
        if (ready.has(keyFor(...n.two))) break
        w.later.add(keyFor(...n.two)); const r = next(n.run, w, n.two, 'later'); n = { run: r, two: ask(r, w) }
      }
      if (n.run.mode !== 'quick') round = null
      run = n.run; pair = n.two && turned(ready.get(keyFor(...n.two)), n.two); after = {}; loading = false; since = performance.now()
      const t = n.two; if (!t) { if (round && !round.done) finish(); return }
      after = Object.fromEntries(ways.map(says => { const r = next(n.run, w, t, says); return [says, { run: r, two: ask(r, w) }] }))
      if (soon) { const says = soon; soon = chosen = ''; given = -Infinity; give(says) }
      else await fetch(ways.map(says => after[says]?.two), still)
    } catch (e) { if (me === step) { slow = ''; wrong = (e as Error).message; loading = false } }
  }
  const turned = (p: Pair | undefined, [l]: Two): Pair | null => (!p ? null : p.left.id === l ? p : { ...p, left: p.right, right: p.left })
  async function start(r: Run) {
    said = ''; matches = false; round = null; if (whole) location.hash = base
    if (!world) return
    await go({ run: r, two: ask(r, world) })
    if (r.mode === 'quick' && run === r && pair) { round = opened(Date.now(), high); clock = Date.now(); since = performance.now(); shout('Go!') } else if (r.mode === 'cup' && run === r && pair) shout(FINALS[r.round.length] ?? `Last ${r.round.length}`)
  }
  $effect(() => { if (!round || round.done) return; const t = setInterval(() => { clock = Date.now(); if (round && clock >= round.ends) finish() }, 100); return () => clearInterval(t) })
  function finish() {
    if (!round || round.done) return
    round = closed(round); step++; pair = null; after = {}; loading = false; chosen = ''; run = { ...begin.quick(), over: true }
    if (round.record) { high = round.score; try { localStorage.setItem(bests, String(high)) } catch { /* It is the best of this visit. */ } }
  }
  function choose(w: Who) { who = w; try { localStorage.setItem(`matchups/${store}`, JSON.stringify(w)) } catch { /* Then it is chosen for this visit. */ } gather() }
  const keep = () => { try { if (jobs.length) localStorage.setItem(store, JSON.stringify(jobs)); else localStorage.removeItem(store) } catch { /* Then a reload loses what wasn't sent. */ } }
  function give(says: Way) {
    // A second tap right after a pick was meant for the pair before.
    const w = world, n = after[says]
    if (pair && !w && !wrong) { soon = chosen = says; return }
    if (!pair || !w || !n || chosen || performance.now() - given < 350) return
    given = performance.now(); const p = pair, mine = turn, me = step, request = word()
    was.set(request, { run, met: w.met.get(keyOf(p)), round }); knows(w, p, says)
    jobs = [...jobs, { request, pair: p, says, cup: run.mode === 'cup' && run.round.length === 2 ? run.size : undefined }]; if (says !== 'later') picked++
    if (round) round = scored(round, performance.now() - since, says)
    if (says === 'later') { ended = streak; streak = 0 } else { streak++; ended = 0 }
    const was1 = run, to = n.run; if (was1.mode === 'cup' && to.mode === 'cup' && to.round.length < was1.round.length && to.round.length > 1) shout(FINALS[to.round.length] ?? `Last ${to.round.length}`)
    else if (was1.mode === 'crown' && to.mode === 'crown' && to.id !== was1.id) shout('New crown!')
    else if (round && tier(round.combo).times > tier(round.combo - 1).times) shout(`${tier(round.combo).name}! ×${tier(round.combo).times}`)
    keep(); said = ''; if (says !== 'later') lift(p); send()
    const on = () => { chosen = ''; if (mine === turn && me === step) go(n) }
    // What was chosen lights up for a moment, so that it is clear what was pressed.
    if (says === 'later' || still.matches) on(); else { chosen = says; setTimeout(on, 220) }
  }
  async function send() {
    if (sending) return
    sending = true; clearTimeout(resend); const mine = turn, k = kind
    try {
      while (jobs.length && mine === turn) {
        const j = jobs[0], two = { kind: k, left: j.pair.left.id, right: j.pair.right.id }
        try {
          const id = j.says === 'later' ? (await api.post('/me/pairs/skip', two), undefined) : (await api.post<{ id: number }>('/me/picks', { request: j.request, ...two, says: j.says, scene: j.pair.scene?.id ?? null, ...(j.cup ? { cup: j.cup } : {}) })).id
          if (mine !== turn) return
          if (j.says !== 'later') climb(j.says === 'right' ? [two.right, two.left] : [two.left, two.right], j.says === 'tie')
          done = [...done.slice(-19), { id, job: j }]
        } catch (e) {
          if (mine !== turn) return
          // It stays here until the server has it. One miss is common on a busy computer.
          if (again(e)) { if (++misses > 1) stuck = (e as Error).message; resend = setTimeout(send, Math.min(1000 * 2 ** misses, 30000)); return }
          // Refused for good, such as when one of the two is gone.
          if (j.says !== 'later') picked--
          wrong = (e as Error).message
        }
        misses = 0; stuck = ''; jobs = jobs.slice(1); keep()
      }
    } finally { sending = false; if (mine !== turn && jobs.length) send() }
  }
  async function back() {
    const last = done.at(-1), mine = turn
    if (!last || jobs.length || undoing || chosen) return
    undoing = true; wrong = ''; const p = last.job.pair
    try {
      if (last.id == null) await api.post('/me/pairs/skip', { kind, left: p.left.id, right: p.right.id, back: true })
      else { await api.delete(`/me/picks/${last.id}`); if (mine === turn) { picked--; streak = Math.max(0, streak - 1); climb([]) } }
      if (mine === turn && world) {
        done = done.slice(0, -1); const k = keyOf(p), b = was.get(last.job.request); world.later.delete(k)
        if (b?.met == null) world.met.delete(k); else world.met.set(k, b.met)
        // Asked again as it was, in the run it was asked in.
        ready = new Map(ready).set(k, p); const on = round && !round.done, r = b?.run ?? run; if (on && b?.round && r.mode === 'quick') round = { ...b.round, ends: round!.ends }
        go({ run: r.mode === 'quick' && !on ? begin.mixed() : r, two: [p.left.id, p.right.id] })
      }
    } catch (e) { if (mine === turn) wrong = (e as Error).message } finally { undoing = false }
  }
  /** The ladder as it is after a pick, best of the two first. */
  async function climb(ids: number[], tie = false) {
    const mine = turn, me = ++asks
    try {
      const l = await api.get<Schemas['Ladder']>(`/me/ladder?kind=${kind}`)
      if (mine !== turn || me !== asks) return
      told = ladder && ids.length ? tells(ladder.rungs, l.rungs, ids, tie, PLACED) : null; if (told?.big) confetti({ x: innerWidth / 2, y: innerHeight * 0.4 }, 80, 340)
      const first = !ladder?.rated && l.follows && ids.length ? l.rated : 0; moved = ladder ? moves(ladder.rungs.map(r => r.id), l.rungs.map(r => r.id), ids) : []; ladder = l; if (world) stands(world); if (first) said = `${num(first)} ratings follow your picks now. “Ratings…” on the ladder page can turn that off or put the old ones back.`
      await tick(); land(ids)
    } catch { /* The pick is saved. The ladder comes along with the next one. */ }
  }
  /** Pictures on their way from the pair to their places on the ladder. */
  let flying: { id: number; e: HTMLElement }[] = [], left1: { id: number; at: ReturnType<typeof middle> }[] = []
  function lift(p: Pair) {
    for (const f of flying) f.e.remove()
    flying = []; left1 = [p.left.id, p.right.id].map((id, i) => ({ id, at: middle(document.querySelectorAll('.vs.vsnow .vsclip')[i ? document.querySelectorAll('.vs.vsnow .side:first-child .vsclip').length : 0]) }))
    if (still.matches || !Element.prototype.animate) return
    for (const id of [p.left.id, p.right.id]) {
      const face = document.querySelector<HTMLElement>(`.vs.vsnow [data-face="${id}"]`), b = face?.getBoundingClientRect()
      if (!face || !b?.width) continue
      const e = face.cloneNode(true) as HTMLElement
      Object.assign(e.style, { position: 'fixed', zIndex: '30', left: `${b.left}px`, top: `${b.top}px`, width: `${b.width}px`, height: `${b.height}px`, margin: '0', pointerEvents: 'none' }); e.removeAttribute('data-face'); e.setAttribute('aria-hidden', 'true')
      document.querySelector('.versus')?.append(e); flying.push({ id, e }); setTimeout(() => e.remove(), 2000)
    }
  }
  function land(ids: number[]) {
    for (const { id, at } of left1) if (ids.includes(id)) sparks(at, middle(document.querySelector(`[data-slot="${id}"]`) ?? document.querySelector('.vsmeter')))
    left1 = []
    for (const { id, e } of flying) {
      const to = ids.includes(id) ? document.querySelector(`[data-rung="${id}"] .pic`)?.getBoundingClientRect() : undefined, b = e.getBoundingClientRect()
      if (!to?.width) { e.remove(); continue }
      e.animate([{ transform: 'none', opacity: 1 }, { transform: `translate(${to.left - b.left}px, ${to.top - b.top}px) scale(${to.width / b.width}, ${to.height / b.height})`, opacity: 0.85 }], { duration: 520, easing: 'cubic-bezier(.3,.7,.2,1)', fill: 'forwards' }).finished.finally(() => e.remove())
    }
    flying = []
  }
  $effect(() => () => { for (const f of flying) f.e.remove() })
  const named = (id: number) => world?.by.get(id)?.name ?? ladder?.rungs.find(r => r.id === id)?.name ?? ''
  /** How the run goes, in a line above the two. */
  const goes = $derived.by(() => {
    const r = run
    if (r.mode === 'climb') return [named(r.id), `climbs. Between #${r.lo + 1} and #${r.hi + 1} of ${num(r.order.length + 1)}`]
    if (r.mode === 'crown') return [named(r.id), `has the crown${r.streak ? `, ${r.streak} held` : ''} · ${r.left.length} to go`]
    if (r.mode === 'cup') return ['', `${FINALS[r.round.length] ?? `Last ${r.round.length}`}${r.round.length > 2 ? ` · Match ${r.through.length + 1} of ${r.round.length >> 1}` : ''}`]
  })
  /** What came out of it. */
  const ends = $derived.by(() => {
    const r = run, place = (id: number) => at.get(id)?.place
    if (pair || loading || !over(r)) return
    if (r.mode === 'quick') return round?.done ? { id: 0, title: round.record ? 'New best score!' : 'Time!', text: `${num(round.answers)} ${round.answers === 1 ? 'pick' : 'picks'}${round.best > 1 ? `, with a combo of ${round.best}` : ''}. ${round.record ? (round.high ? `Your best was ${num(round.high)}.` : 'That is the one to beat.') : `Your best is ${num(round.high)}.`}` } : undefined
    if (r.mode === 'climb') return { id: r.id, title: r.n ? `#${place(r.id) ?? r.lo + 1} on your ladder` : 'Nobody to meet', text: r.n ? `After ${r.n} ${r.n === 1 ? 'pick' : 'picks'}` : 'There is nobody else to pick between.' }
    if (r.mode === 'crown') return { id: r.id, title: r.kings.length < 2 ? 'Still has the crown' : 'Has the crown now', text: r.kings.length < 2 ? `After ${r.n} ${r.n === 1 ? 'pick' : 'picks'}` : `It went from ${r.kings.map(named).join(' to ')}.` }
    if (r.mode === 'cup') return { id: r.round[0], title: r.final === 'later' ? 'Ahead without a final' : r.final === 'tie' ? 'Shared first place' : 'Won the tournament', text: r.final === 'later' ? `Out of ${r.size}. There is no trophy without a final.` : r.final === 'tie' ? `Out of ${r.size}, with ${named(r.lost)}. Both get a trophy.` : `Out of ${r.size}, with ${named(r.lost)} in second place` }
  })
  let cheered: Run | undefined
  $effect(() => { if (ends) untrack(() => { if (cheered === run) return; cheered = run; const c = { x: innerWidth / 2, y: innerHeight * 0.4 }; if (run.mode !== 'quick' || round?.record) confetti(c, 90, 380); else confetti(c, 40, 260) }) })
  /** Steps of the run: how many, and how many are behind us. */
  const steps = $derived(run.mode === 'crown' ? [run.of, run.of - run.left.length] : run.mode === 'cup' ? [run.round.length >> 1, run.through.length] : null)
  function reset() { said = 'The ladder is empty again'; done = []; was.clear(); picked = 0; streak = ended = 0; told = null; moved = []; ladder = null; location.hash = base; gather() }
  function rerun() { const w = world!, r = run; start(r.mode === 'quick' ? begin.quick() : r.mode === 'crown' ? begin.crown(w) : r.mode === 'cup' ? begin.cup(w, r.size, picked + 1) : begin.new()) }
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || document.documentElement.classList.contains('tv') && e.key.startsWith('Arrow') || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open], [popover]:popover-open')) return
    const what = KEYS[e.key]
    if (!what || whole || !(pair || what === 'back')) return
    e.preventDefault()
    if (what === 'back') back(); else give(what)
  }
</script>

<svelte:window onkeydown={key} ononline={() => { if (jobs.length) send() }} />
{#if wrong}<p class="wrong" role="alert">{wrong} <button class="do" onclick={() => (world ? (wrong = '', go({ run, two: ask(run, world) })) : gather())}>Try again</button></p>{/if}
{#if stuck}<p class="wrong" role="alert">{jobs.length === 1 ? 'One pick isn’t' : `${jobs.length} picks aren’t`} saved yet. {stuck} <button class="do" onclick={send}>Try again</button></p>{/if}
{#if whole && ladder}<VersusStandings {ladder} {kind} back={base} climb={id => world && start(begin.climb(world, id))} fill={() => start(begin.new())} rate={() => (rating = true)} cleared={reset} />{:else}
<VersusModes {kind} {world} mode={run.mode} {who} {high} whole={page} {others} {start} {choose} />
<div class="versus" class:with={!!ladder || (loading && !!pair)} class:vstimed={!!round && !round.done} class:vsknown={picked > 0} style:--above={above ? `${above}px` : undefined} style:--clip={clip ? `${clip}px` : undefined} {@attach room}><div class="vsmain">
{#if round && !round.done}{@const t = tier(round.combo)}{@const rest = Math.max(0, round.ends - clock)}<div class="vsquick t{t.times}" role="group" aria-label="Quick round"><Icon name="bolt" /><b class="vspts">{num(round.score)}</b>{#key round.answers}{#if round.gained}<span class="vsgain" aria-hidden="true">+{round.gained}</span>{/if}{/key}<b class="vsclock" class:vshurry={rest < 10000}>0:{String(Math.min(59, Math.ceil(rest / 1000))).padStart(2, '0')}</b>
  {#key round.combo}{#if round.combo > 1}<span class="vscombo">×{round.combo}{t.name ? ` ${t.name}` : ''}</span>{/if}{/key}<button class="do" onclick={finish}>Stop</button><span class="vstime" style:transform="scaleX({rest / 60000})"></span></div>{/if}
{#if matches && run.mode === 'cup' && pair}<VersusBoard {run} by={world!.by} now={[pair.left.id, pair.right.id]} />{/if}
{#if pair}
  {#each [pair, ...ahead] as p, i (keyOf(p))}<div class="vs" class:vsnow={!i} hidden={i > 0}>
    <h2>{QUESTIONS[kind]}</h2>{#if !i && goes}<p class="goes" role="status">{#if goes[0]}<b>{goes[0]}</b>{/if}{goes[0] ? ` ${goes[1]}` : goes[1]}{#if run.mode === 'cup'}{' '}<button class="lnk vsmatches" aria-expanded={matches} onclick={() => (matches = !matches)}>{matches ? 'Hide' : 'Show'} all matches</button>{/if}</p>{#if steps}<div class="vssteps" aria-hidden="true">{#each { length: steps[0] } as _, k (k)}<i class:on={k < steps[1]} class:now={k === steps[1]}></i>{/each}</div>{:else if run.mode === 'climb'}<div class="vsrange" aria-hidden="true"><i style:left="{(run.lo / (run.order.length + 1)) * 100}%" style:width="{((run.hi - run.lo + 1) / (run.order.length + 1)) * 100}%"></i></div>{/if}{/if}
    {#if p.scene}<a class="both" href="#/scene/{p.scene.id}">{#if p.scene.cover}<span class="pic"><Picture hash={p.scene.cover} sizes="96px" /></span>{/if}<span><small>Both are in</small> {p.scene.title}</span></a>{/if}
    <div class="vspair" {@attach came}>{#each sides as s (p[s].id)}{@const on = at.get(p[s].id)}<VersusSide x={p[s]} {kind} way={s} many={clips} {low} live={!i && !rating} chosen={i ? '' : chosen} rung={on?.r} place={on?.place ?? 0} sound={sound[s]} onsound={o => (sound[s] = o)} {give} />{/each}</div>
  </div>{/each}
{:else if loading}<div class="vs" aria-busy="true"><div class="vspair"><span class="vsblank"></span><span class="vsblank"></span></div></div>
{:else if ends}{@const o = world?.by.get(ends.id)}<section class="ends" aria-label="Result"><span class="vsmedal"><Icon name={run.mode === 'quick' ? 'bolt' : run.mode === 'mixed' || run.mode === 'new' ? 'heart' : run.mode} /></span>{#if run.mode === 'quick'}<strong class="vsscore">{num(round?.score ?? 0)}</strong><small>points</small>{/if}{#if o?.picture}<span class="pic" class:vslogo={kind === 'studio'}><Picture hash={o.picture} sizes="240px" /></span>{/if}{#if ends.id}<h2>{named(ends.id)}</h2>{/if}<h3>{ends.title}</h3><p>{ends.text}</p>{#if run.mode === 'cup' && (at.get(ends.id)?.r.cups ?? 0) > 1}<p class="vscups"><Icon name="cup" />{num(at.get(ends.id)!.r.cups)} trophies now</p>{/if}
  <div>{#if run.mode !== 'climb'}<button class="do main" onclick={rerun}>Another one</button>{/if}<button class="do" class:main={run.mode === 'climb'} onclick={() => start(begin.mixed())}>Go on mixed</button><a class="do" href={page}>See the ladder</a></div></section>{#if run.mode === 'cup'}<div class="vsafter"><VersusBoard {run} by={world!.by} now={[]} /></div>{/if}
{:else if !wrong}<Empty text={(world?.all.length ?? 0) < 2 ? 'There are fewer than two to choose between. Let more come up, with the first button above.' : 'You picked between all of these. Let others come up, with the first button above.'} />{/if}
{#if pair || done.length}<div class="act2" role="group" aria-label="Answer">
  <button class="do" disabled={!done.length || !!jobs.length || undoing} onclick={back}><Icon name="undo" />Undo<kbd aria-hidden="true">Z</kbd></button>
  {#if pair || loading}<button class="do main2" disabled={!pair} onclick={() => give('tie')}><Icon name="same" />Both the same<kbd aria-hidden="true">↓</kbd></button>
  <button class="do" disabled={!pair} onclick={() => give('later')}><Icon name="later" />Not now<kbd aria-hidden="true">S</kbd></button>{/if}
</div>
{#if picked > 0}<p class="vscount" role="status">{num(picked)} {picked === 1 ? 'pick' : 'picks'} so far</p>{/if}{/if}
{#if slow}<p class="vscount" role="status">{slow}</p>{/if}
{#if said}<p class="vscount" role="status">{said}</p>{/if}
</div>{#if pair && !world}<div class="vsaside"><span class="vshold" style:height="{(ladder?.of ?? 100) > 50 ? 68 : 57}px" aria-hidden="true"></span></div>{/if}{#if ladder}<div class="vsaside">{#if world}<VersusProgress {world} {counts} {kind} everyone={run.mode === 'new'} asked={pair ? [pair.left.id, pair.right.id] : []} {streak} {ended} tells={told} climb={id => world && start(begin.climb(world, id))} />{/if}<VersusLadder {ladder} {kind} asked={pair ? [pair.left.id, pair.right.id] : []} {moved} rate={() => (rating = true)} {page} /></div>{/if}</div>{/if}
{#if rating}<VersusRate {kind} rated={ladder?.rated ?? 0} follows={!!ladder?.follows} changed={() => climb([])} close={() => (rating = false)} done={t => { rating = false; said = t; climb([]) }} />{/if}

<style>
  /* On a phone what goes above the two comes later. Its room, with one row of slots or two, is there already, so that nothing moves under a finger. */
  .vshold { display: none; } @media (max-width: 1079px) { .vshold { display: block; order: -1; } }
  .versus { display: grid; gap: 20px; } .vsmain { min-width: 0; } @media (min-width: 1080px) { .versus.with { grid-template-columns: minmax(0, 1fr) 290px; align-items: start; } .vsaside { position: sticky; top: 88px; display: flex; flex-direction: column; gap: 12px; max-height: calc(100dvh - 104px); } } @media (max-width: 1079px) { .vsaside { display: contents; } .vsaside > :global(.vsfill) { order: -1; } }
  .wrong { margin-bottom: 14px; } .vs { display: grid; gap: 14px; } .vs[hidden] { display: none; } h2 { margin: 0; font-size: 20px; text-align: center; text-wrap: balance; }
  .both { display: flex; align-items: center; justify-self: center; gap: 10px; max-width: 100%; font-size: 14px; } .both .pic { position: relative; flex: none; width: 72px; aspect-ratio: 16 / 9; overflow: hidden; border-radius: calc(8px * var(--rs)); background: var(--up); } .both .pic :global(img) { width: 100%; height: 100%; object-fit: cover; } .both small { display: block; color: var(--dim); font-size: 13px; } .both > span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .vspair { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 24px; width: 100%; max-width: 1800px; margin-inline: auto; } .vsblank { height: min(54dvh, 480px); border-radius: calc(16px * var(--rs)); background: var(--up); }
  .vsnow .vspair { animation: vsnext .26s cubic-bezier(.2,.9,.3,1); } @keyframes vsnext { from { opacity: .2; transform: translateY(14px) scale(.985); } }
  .vssteps { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; margin-top: -6px; } .vssteps i { width: 22px; height: 6px; border-radius: 3px; background: var(--up); transition: background .3s; } .vssteps .on { background: var(--accent); } .vssteps .now { background: color-mix(in srgb, var(--accent) 45%, var(--up)); } .vsrange { position: relative; justify-self: center; width: min(420px, 100%); height: 8px; margin-top: -4px; border-radius: 4px; background: var(--up); } .vsrange i { position: absolute; inset: 0 auto 0 0; min-width: 6px; border-radius: 4px; background: var(--accent); box-shadow: 0 0 12px var(--accent); transition: left .5s cubic-bezier(.2,.8,.2,1), width .5s cubic-bezier(.2,.8,.2,1); } .vsmatches { margin-left: 10px; }
  .vsquick { position: sticky; z-index: 13; top: 76px; display: flex; align-items: center; gap: 12px; margin-bottom: 12px; padding: 8px 10px 12px 14px; overflow: hidden; border-radius: calc(16px * var(--rs)); background: var(--bg2); box-shadow: 0 6px 24px #0007, inset 0 0 0 1px var(--line); font-variant-numeric: tabular-nums; } .vsquick > :global(svg) { color: var(--accent3); fill: currentColor; } .vspts { font-size: 24px; } .vsclock { font-size: 20px; } .vshurry { color: #ff7a6b; animation: vsbeat 1s infinite; } @keyframes vsbeat { 50% { transform: scale(1.14); } } .vsquick .do { margin-left: auto; min-height: 40px; }
  .vsgain { color: var(--good); font-weight: 750; animation: vsgain .9s ease-out forwards; } @keyframes vsgain { 0% { opacity: 0; transform: translateY(10px) scale(.7); } 25% { opacity: 1; transform: none; } to { opacity: 0; transform: translateY(-16px); } } .vscombo { padding: 2px 12px; border-radius: 99px; background: var(--up); color: var(--accent3); font-weight: 780; white-space: nowrap; animation: vspop .4s cubic-bezier(.2,1.8,.4,1); } .t2 .vscombo { background: #ff8c2e40; color: #ffab5e; } .t3 .vscombo { background: linear-gradient(90deg, #ff5a36, #ff9a3d); color: #1a0d06; } .t4 .vscombo { background: linear-gradient(90deg, #7a4cf0, #d92fb4); color: #fff; } .t3, .t4 { box-shadow: 0 0 26px #ff8c2e80; } @keyframes vspop { 0% { transform: scale(.7); } 50% { transform: scale(1.25); } }
  .vstime { position: absolute; inset: auto 0 0; height: 5px; background: linear-gradient(90deg, var(--accent3), var(--accent)); transform-origin: left; transition: transform .1s linear; }
  .vsmedal { display: grid; place-items: center; width: 68px; height: 68px; border-radius: 50%; background: color-mix(in srgb, var(--accent3) 22%, transparent); color: var(--accent3); box-shadow: 0 0 30px color-mix(in srgb, var(--accent3) 40%, transparent); animation: vspop .6s cubic-bezier(.2,1.8,.4,1); } .vsmedal :global(svg) { width: 38px; height: 38px; } .vsscore { font-size: 58px; line-height: 1; font-variant-numeric: tabular-nums; } .vsafter { margin-top: 14px; } .ends a.do { display: inline-flex; align-items: center; }
  kbd { display: none; margin-left: 8px; color: var(--dim); font: inherit; font-size: 13px; }
  .act2 { position: sticky; z-index: 14; bottom: 0; display: flex; justify-content: center; gap: 8px; margin-top: 14px; padding: 10px 0; pointer-events: none; } .act2 .do { display: flex; align-items: center; justify-content: center; gap: 6px; min-height: 48px; padding-inline: 16px; pointer-events: auto; box-shadow: 0 4px 18px #0006; } .act2 .do :global(svg) { width: 19px; height: 19px; } .act2 .do:disabled { background: color-mix(in srgb, var(--up) 70%, var(--bg)); color: color-mix(in srgb, var(--ink) 45%, var(--up)); }
  .goes { margin: -8px 0 0; color: var(--dim); font-size: 15px; text-align: center; font-variant-numeric: tabular-nums; } .goes b { color: var(--ink); }
  .vscups { display: flex; align-items: center; gap: 6px; } .ends .vscups { color: var(--accent3); font-weight: 650; } .vscups :global(svg) { width: 20px; height: 20px; }
  .ends { display: grid; justify-items: center; gap: 8px; padding: 28px 16px; border-radius: calc(20px * var(--rs)); background: var(--pane); text-align: center; } .ends .pic { position: relative; overflow: hidden; width: 180px; aspect-ratio: 3 / 4; border-radius: calc(16px * var(--rs)); background: var(--up); } .ends .pic :global(img) { width: 100%; height: 100%; object-fit: cover; } .ends .vslogo { aspect-ratio: 16 / 10; } .ends .vslogo :global(img) { padding: 8%; object-fit: contain; } .ends h3 { margin: 0; color: var(--accent); font-size: 18px; } .ends p { margin: 0; color: var(--dim); } .ends div { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 10px; } .ends .do { min-height: 46px; }
  :global([data-sfw][data-words]) :is(.goes b, .ends h2) { filter: blur(.5em); }
  .vscount { margin: 2px 0 0; color: var(--dim); font-size: 14px; text-align: center; font-variant-numeric: tabular-nums; }
  @media (max-width: 760px) { .versus { gap: 10px; } h2 { font-size: 17px; } .vs { gap: 10px; } .vspair { grid-template-columns: minmax(0, 1fr); gap: 8px; } h2 + .goes { margin-top: 0; font-size: 14px; } .vs { position: relative; } .act2 { bottom: calc(76px + env(safe-area-inset-bottom)); margin-top: 6px; } .act2 .do { flex: 1; padding-inline: 8px; } .act2 .do :global(svg) { display: none; } .vstimed .vsaside > :global(.vsfill) { display: none; } .vsknown .vs h2 { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } .vsquick { top: 60px; gap: 8px; margin-bottom: 8px; } .vscombo { padding: 2px 8px; font-size: 13px; } }
  /* No title above it there: it ends in the window without scrolling. */
  @media (min-width: 1080px) and (max-height: 960px) { .vsaside { max-height: calc(100dvh - 152px); } }
  @media (max-height: 960px) { .vsknown .vs h2 { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } .vs { position: relative; } .goes { margin-top: 0; } }
  @media (max-width: 760px) and (max-height: 720px) { .vssteps, .vsrange { display: none; } }
  @media (prefers-reduced-motion: reduce) { .vsnow .vspair, .vsmedal, .vsgain, .vscombo, .vshurry { animation: none; } .vsgain { display: none; } }
  @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } :global(.tv) kbd { display: none; } }
</style>
