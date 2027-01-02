<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from './lib/api'
  import { num, time } from './lib/format'
  import { again, certain, face, fresh, groupsOf, inputOf, keyOf, left, lit, picture, placed, pressed, rated, spoken, turned, undressed, without, word, type Group, type Item, type Job, type Pack, type Says, type Tally, type View } from './lib/answering'
  import type { Block } from './lib/screens'
  import { app } from './lib/state.svelte'
  import { byId, load } from './lib/tags.svelte'
  import { below, beside, type Side } from './lib/wheel'
  import ButtonPicture from './ButtonPicture.svelte'
  import Empty from './Empty.svelte'
  import Icon from './Icon.svelte'
  import TagPick from './TagPick.svelte'
  import Wheel from './Wheel.svelte'
  /** Pictures to answer about, one after another. The plugin says which, and what can be said. The next one is there at once: what
   * was said is sent behind it, and comes back when that fails. */
  let { plugin, block }: { plugin: string; block: Extract<Block, { block: 'review' }> } = $props()
  const ask = <T,>(name: string, input: object) => api.post<T>(`/plugins/${plugin}/api/${name}`, input)
  // One short round instead of picture after picture: this or another that it can't be together with, looked for under two tags. What came is
  // kept here, so a reload goes on with the same ones, and nothing asks for more when they are done.
  type Of = { id: string; name: string; apart: string[]; parents: string[]; tag: number | null }
  const need = $derived(block.against), needs = $derived(need ? `${plugin} ${need.ask} ${JSON.stringify(block.with)}` : '')
  let list = $state.raw<{ of: string; all: Of[]; wrong?: string } | undefined>(), other = $state(''), picks = $state.raw<{ of: string; tags: number[] } | undefined>(), round = $state.raw<{ all: number } | undefined>()
  const could = $derived(need && list?.of === needs ? list : undefined), mine = $derived(could?.all.find(o => o.id === block.with[block.key])), others = $derived(could?.all.filter(o => mine?.apart.includes(o.id)) ?? [])
  const against = $derived(others.find(o => o.id === other) ?? others[0])
  // What only this one is under comes first: that is what tells the two apart.
  const under2 = $derived(picks?.of === needs ? picks.tags : [...new Set([...(mine?.parents ?? [])].sort((a, b) => +!!against?.parents.includes(a) - +!!against?.parents.includes(b)).flatMap(p => could?.all.find(o => o.id === p)?.tag ?? []))].slice(0, 2))
  const scope = $derived(need && against ? `round/${app.me?.profile}/${plugin}/${mine?.id}/${against.id}/${under2.join()}` : '')
  $effect(() => { const n = needs; if (n) untrack(() => { load().catch(() => {}); find(n) }) })
  // The tags someone chose are part of which round it is, so they are kept with it.
  const tagsAt = (of: string) => `round/tags/${app.me?.profile}/${of}`
  async function find(of: string) {
    const n = need!, text = (x: unknown) => String(x ?? ''), ids = (x: unknown) => (Array.isArray(x) ? x.map(text) : [])
    try {
      const all = ((await ask<Record<string, unknown>>(n.ask, {}))[n.list] ?? []) as Record<string, unknown>[]
      if (of !== needs) return
      try { const t = JSON.parse(localStorage.getItem(tagsAt(of)) ?? 'null') as number[] | null; if (t) picks = { of, tags: t } } catch { /* Then it looks where it would at first. */ }
      list = { of, all: all.map(x => ({ id: text(x[n.id]), name: text(x[n.name]), apart: ids(x[n.field]), parents: ids(x[n.parents]), tag: (x[n.tag] as number | null) ?? null })) }
    } catch (e) { if (of === needs) list = { of, all: [], wrong: (e as Error).message } }
  }
  async function draw() {
    if (loading || !against || under2.length < 2) return
    const n = need!, was = about; loading = true; wrong = ''
    try { const r = await ask<{ items: { scene: number; at: number }[] }>(n.draw, { ...block.with, [n.send]: against.id, [n.tags]: under2 }); if (was === about) { queue = r.items.map(({ scene, at }) => ({ views: [{ scene, at }] })); round = { all: r.items.length }; try { localStorage.setItem(tagsAt(needs), JSON.stringify(under2)) } catch { /* As above. */ } } }
    catch (e) { if (was === about) wrong = (e as Error).message } finally { if (was === about) loading = false }
  }
  function resume() { try { const r = JSON.parse(localStorage.getItem(scope) ?? 'null') as { all: number; queue: Item[] } | null; if (r) { round = { all: r.all }; queue = r.queue } } catch { /* Then it can begin again. */ } }
  $effect(() => { if (round && scope) try { localStorage.setItem(scope, JSON.stringify({ all: round.all, queue })) } catch { /* Then a reload loses the rest. */ } })
  const waits = $derived(block.waits || (!!need && !round))
  const more = $derived(JSON.stringify(block.with)), store = $derived(`review/${app.me?.profile}/${plugin}/${block.ask.save}`)
  let queue = $state.raw<Item[]>([]), view = $state(0), says = $state.raw<Says>({}), keep = $state(false), group = $state(0)
  let groups = $state.raw<Group[]>([]), packs = $state.raw<Pack[]>([]), wrong = $state(''), stuck = $state(''), seen = $state(''), broken = $state('')
  let jobs = $state.raw<Job[]>([]), done = $state.raw<{ receipt?: string; job: Job }[]>([]), sending = $state(false), loading = $state(false), ended = $state(false), unavailable = $state(false), undoing = $state(false), run = 0
  // The plugin looks at pictures itself first, and gives those that pass while it goes on.
  let checking = $state.raw<{ done: number; left: number; note?: string } | undefined>()
  // Where the pictures come from at first: tags the plugin suggests, or the ones chosen here instead.
  const start = $derived(block.start), first = (m: string) => !!start?.first.includes(m), soon = (m: string) => !!start?.soon?.includes(m)
  let how = $state(''), hints = $state.raw<number[]>([]), own = $state.raw<number[] | undefined>(), picking = $state(false), better = $state(false)
  const item = $derived(queue[0]), now = $derived(item?.views[view]), src = $derived(now ? picture(now) : ''), ready = $derived(!!now && seen === src)
  // They come with the picture, so they stay where they are while it is looked at. One that is likely in the next too keeps its place there.
  let places: string[] = []
  const likely = $derived.by(() => { const l = placed(places, now?.likely ?? []); if (l.length) places = l.map(keyOf); return l }), shown = $derived(likely.some(p => p.pictures?.length || faces.has(keyOf(p))))
  // Their pictures come after the one to judge.
  let begun = $state(false)
  $effect(() => { if (ready) begun = true })
  // What was put on a button here shows at once, also on the pictures that were loaded before.
  let faces = $state.raw(new Map<string, NonNullable<Pack['pictures']>[number]>()), framing = $state<{ view: View; to: Pack[]; more: Pack[]; now?: Pack } | undefined>()
  const alone = (id: string): Pack => ({ name: nameOf(id), says: { [id]: 'yes' } })
  function frame() {
    if (!now) return
    const kind = block.with[block.key], yes = said.flatMap(([k, v]) => (v === 'yes' ? [k] : [])), to = [...likely.filter(p => Object.values(p.says).every(v => v === 'yes'))]
    for (const id of [...yes, ...(kind ? [kind] : [])]) if (!to.some(p => keyOf(p) === keyOf(alone(id)))) to.push(alone(id))
    const had = new Set(to.map(keyOf)), chosen = likely.filter((_, i) => on1[i])
    framing = { view: now, to, more: [...names.keys()].map(alone).filter(p => !had.has(keyOf(p))), now: chosen.length === 1 ? to.find(p => p === chosen[0]) : undefined }
  }
  const wears = (p: Pack) => faces.get(keyOf(p)) ?? p.pictures?.[0] ?? (Object.keys(p.says).length === 1 ? every.get(Object.keys(p.says)[0])?.pictures?.[0] : undefined)
  async function dress(p: Pack, face: NonNullable<Pack['pictures']>[number] | null) {
    await ask(block.ask.picture!, { request: word(), button: Object.keys(p.says), picture: face })
    const next = new Map(faces); if (face) next.set(keyOf(p), face); else next.delete(keyOf(p)); faces = next
    if (face) return
    // The plugin finds one again. What came with the old one must not show it.
    const k = keyOf(p); queue = queue.map(i => undressed(i, k)); groups = groups.map(g => ({ ...g, choices: g.choices.map(c => (keyOf(alone(c.id)) === k ? { ...c, pictures: undefined } : c)) }))
    const was = about; try { const c = await ask<{ groups: never[] }>(block.ask.choices, block.with); if (was === about) groups = groupsOf(c.groups, block.key) } catch { /* It comes with the next ones. */ }
  }
  let tally = $state.raw<Tally | undefined>()
  const told = (r: Record<string, unknown>) => { const t = block.tally ? (r[block.tally] as Tally | undefined) : undefined; if (t) tally = t }
  const on1 = $derived(lit(likely, says))
  // A long list stays folded where the likely ones are, and is searched by name. It stays open for the next picture.
  const LONG = 24, count = $derived(groups.reduce((n, g) => n + g.choices.length, 0)), long = $derived(count > LONG)
  let unfolded = $state(false), typed = $state('')
  const found = $derived.by(() => { const q = typed.trim().toLowerCase(); return long && q ? groups.flatMap(g => g.choices).filter(c => c.name.toLowerCase().includes(q)) : undefined })
  // What has something below it opens as a wheel, when it is held or tapped. The one that is asked about comes first.
  const every = $derived(new Map(groups.flatMap(g => g.choices.map(c => [c.id, { ...c, pictures: faces.get(keyOf(alone(c.id))) ? [faces.get(keyOf(alone(c.id)))!] : c.pictures }] as const)))), kids = $derived(below([...every.values()]))
  const kinds = $derived.by(() => { const mine = String(block.with[block.key] ?? ''), top = [...kids.keys()].filter(k => k === mine || !every.get(k)?.parents?.some(p => every.has(p))); return [...every.keys()].filter(k => top.includes(k)).sort((a, b) => +(b === mine) - +(a === mine)) })
  /** `with`: the answer about what is asked, which what is chosen then goes with. */
  type Open = { id: string; sides: Side[]; with?: Pack }
  let wheel = $state.raw<(Open & { x: number; y: number; by?: number }) | undefined>()
  const inside = (id: string): Side[] => (kids.get(id)?.length ? [{ ids: kids.get(id)! }] : [])
  /** What is below it, else the others below what it is under. */
  const around = (id: string | undefined): Open | undefined => { const s = id ? [inside(id), beside(id, every, kids)].find(s => s.length) : undefined; return s && { id: id!, sides: s } }
  /** Yes, and which or what else. No, but one of these. */
  const besides = (p: Pack): Open | undefined => {
    const id = String(block.with[block.key] ?? ''), v = p.says[id], rest = kinds.filter(k => k !== id)
    if (Object.keys(p.says).length !== 1 || (v !== 'yes' && v !== 'no')) return
    const s = [v === 'yes' ? inside(id) : beside(id, every, kids), rest.length ? [{ ids: rest }] : []].find(s => s.length)
    return s && { id, sides: s, with: p }
  }
  function chosen(id: string) {
    const w = wheel; if (!w) return
    if (w.with) says = { ...says, ...w.with.says, ...(id === w.id ? {} : { [id]: 'yes' }) }
    // Another in the place of the one that was chosen.
    else if (id !== w.id && says[w.id] === 'yes' && !kids.get(w.id)?.length) says = { ...without(says, w.id), [id]: 'yes' }
    else toggle(id)
  }
  const middle = (e: Element) => { const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 } }
  function hold(node: HTMLElement, open: () => Open | undefined) {
    let of = open, wait: ReturnType<typeof setTimeout> | undefined, over: ReturnType<typeof setTimeout> | undefined, from = { x: 0, y: 0 }, held = false
    const off = () => { clearTimeout(wait); wait = undefined }
    const on = {
      pointerdown: (e: PointerEvent) => { held = false; clearTimeout(over); off(); const w = e.button || wheel ? undefined : of(); if (!w) return; from = { x: e.clientX, y: e.clientY }; wait = setTimeout(() => { wait = undefined; held = true; navigator.vibrate?.(8); wheel = { ...w, ...from, by: e.pointerId } }, 280) },
      pointermove: (e: PointerEvent) => { if (wait && Math.hypot(e.clientX - from.x, e.clientY - from.y) > 10) off() },
      pointerup: () => { off(); over = setTimeout(() => (held = false), 350) }, pointercancel: off,
      // Holding was the answer, so the click after it isn't another. It would also open a menu on a phone, and move the page.
      click: (e: Event) => { if (held) { held = false; e.preventDefault(); e.stopImmediatePropagation() } },
      // The other mouse button opens it too, and the menu key.
      contextmenu: (e: Event) => { if (wait || held) return e.preventDefault(); const w = of(); if (w) { e.preventDefault(); wheel = { ...w, ...middle(node) } } },
      touchmove: (e: Event) => { if (held && e.cancelable) e.preventDefault() },
    }
    for (const [k, f] of Object.entries(on)) node.addEventListener(k, f as EventListener, { passive: false })
    return { update: (open: () => Open | undefined) => (of = open), destroy: off }
  }
  const names = $derived(new Map(groups.flatMap(g => g.choices.map(c => [c.id, c.name] as const)))), said = $derived(Object.entries(says)), had = $derived(Object.entries(now?.rating?.says ?? {}))
  const from = $derived(item?.how ?? how), under = $derived.by(() => { const all = byId(); return (own ?? hints).flatMap(t => all.get(t) ?? []) })
  $effect(() => { if (start?.tags) load().catch(() => {}) })
  const tagName = (t: number) => byId().get(t)?.name ?? 'A tag'
  const nameOf = (id: string) => names.get(id) ?? packs.find(p => Object.keys(p.says).length === 1 && p.says[id] === 'yes')?.name ?? likely.find(p => Object.keys(p.says).length === 1 && id in p.says)?.name ?? id

  // First what an earlier visit left unsent, so those pictures aren't asked for again.
  $effect(() => { const s = store; untrack(() => { try { jobs = left(localStorage.getItem(s)) } catch { jobs = [] } if (jobs.length) send() }) })
  // What to look at and what can be said, again when something else is chosen above.
  // By its text: a new address with the same in it is not something else.
  const about = $derived(`${plugin} ${more} ${JSON.stringify(block.next_with ?? {})} ${need ? scope || '-' : ''}`)
  $effect(() => { void about; untrack(begin) })
  async function begin() {
    const was = about; run++
    how = ''; hints = []; own = undefined; picking = better = false
    queue = []; says = {}; keep = false; view = 0; group = 0; groups = []; packs = []; places = []; tally = undefined; done = []; wrong = ''; ended = loading = unavailable = false; checking = undefined; round = undefined
    if (need) { if (scope) resume(); if (mine && against) packs = [{ name: mine.name, says: { [mine.id]: 'yes', [against.id]: 'no' } }, { name: against.name, says: { [mine.id]: 'no', [against.id]: 'yes' } }, ...(['Both', 'yes', 'Neither', 'no', 'Can’t tell', 'unsure'].flatMap((x, i, l) => (i % 2 ? [] : [{ name: x, says: { [mine.id]: l[i + 1], [against.id]: l[i + 1] } }])) as Pack[])]; return }
    if (block.waits) return
    fill()
    try { const c = await ask<{ groups: never[]; sets: Pack[] }>(block.ask.choices, block.with); if (was === about) { told(c); groups = groupsOf(c.groups, block.key); packs = c.sets } } catch (e) { if (was === about) wrong = (e as Error).message }
  }
  /** Looks under these tags instead. What waited came from other ones. */
  function look(tags: number[]) { run++; own = tags; picking = loading = ended = better = false; queue = []; says = {}; view = 0; wrong = ''; checking = undefined; fill() }
  const AGAIN = 4
  async function fill() {
    if (need) { ended = true; return }
    if (loading || waits) return
    const mine = run, instead = better, waiting = [...(instead ? queue.slice(0, 1) : queue).map(i => i.views[0]), ...jobs.map(j => j.input), ...done.slice(-20).map(d => d.job.input)].slice(0, 50)
    loading = true
    try {
      const r = await ask<{ items: Item[]; unavailable?: boolean; checking?: typeof checking } & Record<string, unknown>>(block.ask.next, { ...block.with, ...block.next_with, ...(start?.tags && own ? { [start.tags]: own } : {}), count: 6, waiting: waiting.map(v => ({ scene: v.scene, at: v.at })) })
      if (mine !== run) return
      if (start) { how = String(r[start.mode] ?? ''); if (start.tags) hints = (r[start.tags] as number[] | undefined) ?? [] }
      // Better ones take the place of what waited. The one being looked at stays.
      if (instead && !soon(how)) { better = false; if (!first(how) && r.items.length) queue = queue.slice(0, 1) }
      const got = fresh(r.items, [...waiting.map(v => v.scene), ...queue.map(i => i.views[0].scene), ...jobs.map(j => j.input.scene)])
      if (got.length) queue = [...queue, ...got.map(i => (start ? { ...i, how } : i))]
      checking = r.checking; ended = !got.length && !checking?.left && !soon(how) && !instead; unavailable = !!r.unavailable
    } catch (e) { if (mine === run) { wrong = (e as Error).message; ended = true } }
    finally { if (mine === run) loading = false }
  }
  $effect(() => { if (queue.length < 4 && !ended) untrack(fill) })
  // The first look can take longer than a plugin may, as when the index was just made larger. What it read by then is kept, so asking again helps.
  let tries = $state(0)
  $effect(() => { if (!unavailable) tries = 0 })
  $effect(() => { if (!unavailable || !ended || tries >= AGAIN || waits) return; const t = setTimeout(() => { tries++; ended = false }, 1500); return () => clearTimeout(t) })
  // With enough to look at it isn't asked on, and the checking stops by itself.
  $effect(() => { if (ended || !(better || ((checking?.left || soon(how)) && queue.length < 4))) return; const t = setInterval(() => { if (!document.hidden) fill() }, 2000); return () => clearInterval(t) })
  // The next pictures, once the one to look at is there: it goes first.
  const ahead = new Map<string, HTMLImageElement>()
  $effect(() => {
    if (!ready) return
    const want = queue.slice(1, 4).map(i => picture(i.views[0]))
    for (const k of ahead.keys()) if (!want.includes(k)) ahead.delete(k)
    for (const w of want) if (!ahead.has(w)) { const i = new Image(); i.src = w; ahead.set(w, i) }
  })

  const remember = () => { try { if (jobs.length) localStorage.setItem(store, JSON.stringify(jobs)); else localStorage.removeItem(store) } catch { /* Then a reload loses what isn't sent. */ } }
  function on() { queue = queue.slice(1); view = 0; broken = ''; if (!keep) says = {} }
  function back(j: Job) { queue = [j.item, ...queue.filter(i => i.views[0].scene !== j.item.views[0].scene)]; view = j.view; says = j.says; broken = '' }
  function give(name: string, what?: Says) {
    if (!item || !now) return
    wrong = ''; given = performance.now()
    jobs = [...jobs, { ask: name, input: inputOf(block.with, now, what), item, view, says: what ?? {}, about }]
    remember(); on(); send()
  }
  async function send() {
    if (sending) return
    sending = true; stuck = ''
    while (jobs.length) {
      const j = jobs[0]
      try { const r = await ask<{ receipt?: string }>(j.ask, j.input); if (j.about === about) { told(r); done = [...done.slice(-49), { receipt: r.receipt, job: j }] } jobs = jobs.slice(1); remember(); if (j.about === about && first(how) && Object.values(j.says).includes('yes')) { better = true; ended = false; fill() } }
      catch (e) {
        if (again(e)) { stuck = (e as Error).message; break }
        jobs = jobs.slice(1); remember(); wrong = `Not saved: ${(e as Error).message}`; if (j.about === about) back(j)
      }
    }
    sending = false
  }
  $effect(() => { if (!stuck) return; const t = setInterval(send, 10000); return () => clearInterval(t) })
  function takeBack() { const j = jobs[0]; stuck = ''; jobs = jobs.slice(1); remember(); if (j.about === about) back(j); send() }
  async function undo() {
    const last = done.at(-1)
    if (!block.ask.undo || !last?.receipt || jobs.length || undoing) return
    undoing = true; wrong = ''; const was = about
    try { const r = await ask<{ rating?: View['rating'] }>(block.ask.undo, { request: word(), receipt: last.receipt }); if (was === about) { told(r); done = done.slice(0, -1); back({ ...last.job, item: rated(last.job.item, last.job.view, r.rating) }) } } catch (e) { if (was === about) wrong = (e as Error).message } finally { undoing = false }
  }
  const skip = () => { if (block.ask.skip) give(block.ask.skip); else on() }
  // A second tap right after an answer was meant for the picture before.
  const TWICE = 350
  let given = -Infinity
  /** With something chosen already, a set is added to it. Else it is the whole answer. */
  const pack = (p: Pack) => { if (!ready) return; if (said.length) says = { ...says, ...p.says }; else if (performance.now() - given > TWICE) give(block.ask.save, p.says) }
  const toggle = (id: string) => (says = says[id] ? without(says, id) : { ...says, [id]: 'yes' })
  // One that is nearly certain is saved by the same button, so the thumb stays where it is. Not at once after the last: that would be a second
  // tap on the one before.
  const sure = $derived(said.length ? undefined : certain(now?.likely))
  let since = 0
  $effect(() => { if (ready) since = performance.now() })
  // The few answers to what is asked stay under the thumb, by their word alone. Others have a place of their own.
  const brief = (p: Pack) => { const k = Object.keys(p.says); return k.length === 1 && k[0] === block.with[block.key] ? spoken(p.says[k[0]]) : '' }, quick = $derived(packs.length > 0 && packs.length <= 4 && packs.every(brief))
  const called = (p: Pack) => (p.name.includes(brief(p)) ? p.name : `${brief(p)}, ${p.name}`), sureOf = $derived(sure && packs.find(p => keyOf(p) === keyOf(sure)))
  const save = () => { if (ready && said.length) give(block.ask.save, says); else if (ready && sure && performance.now() - since > TWICE) give(block.ask.save, sure.says) }
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.repeat || !item || /INPUT|SELECT|TEXTAREA/.test((e.target as Element)?.tagName ?? '') || document.querySelector('dialog[open]')) return
    const p = /^[1-9]$/.test(e.key) ? packs[+e.key - 1] : undefined
    const l = /^[1-9]$/.test(e.key) ? +e.key - 1 - packs.length : -1
    if (p) pack(p); else if (l >= 0 && l < likely.length) says = pressed(likely, says, l); else if (e.key === 's') skip(); else if (e.key === 'u') undo(); else return
    e.preventDefault()
  }
</script>

<svelte:window onkeydown={key} ononline={() => { if (jobs.length) send() }} />
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if stuck}<p class="wrong stuck" role="alert"><span>{jobs.length === 1 ? 'One answer isn’t' : `${jobs.length} answers aren’t`} saved yet. {stuck}</span><button class="do" onclick={send}>Try again</button><button class="do" onclick={takeBack}>Take it back</button></p>{/if}
{#if start && !waits && start.names[from]}
  <div class="from1"><p>{#if first(from) && start.say}<b>{start.say}</b>{/if}<span role="status">{start.names[from]}</span></p>
    {#if first(from) && start.tags}<div class="seeds1" role="group" aria-label="Look under these tags first">{#each under as t (t.id)}<button aria-label="Don’t look under {t.name}" onclick={() => look(under.flatMap(u => (u.id === t.id ? [] : [u.id])))}>{t.name}<Icon name="close" /></button>{/each}
      {#if under.length < 20}<button class="adds1" aria-expanded={picking} onclick={() => (picking = !picking)}>{under.length ? 'Another tag' : 'Start from a tag'}</button>{/if}</div>
      {#if picking}<TagPick label="A tag to look under" not={under.map(t => t.id)} pick={t => look([...under.map(u => u.id), t])} />{/if}{/if}</div>
{/if}
{#if block.waits}<Empty text="Choose something above to begin." />
{:else if need && could && !against}<Empty text={could.wrong ?? 'Say first what this can’t be together with. That is on the page with the whole list.'} />{#if could.wrong}<button class="do" onclick={() => find(needs)}>Try again</button>{/if}
{:else if waits}{#if need && against}<section class="round1" aria-label="One round"><h2>{mine?.name} or {against.name}?</h2><p>One round of up to 12 pictures from scenes with these two tags. Then it stops, so that you can see first what came of it.</p>
    {#if others.length > 1}<label><span>Or which</span><select value={against.id} onchange={e => (other = e.currentTarget.value)}>{#each others as o (o.id)}<option value={o.id}>{o.name}</option>{/each}</select></label>{/if}
    <div class="seeds1" role="group" aria-label="Look under these tags">{#each under2 as t (t)}<button aria-label="Don’t look under {tagName(t)}" onclick={() => (picks = { of: needs, tags: under2.filter(x => x !== t) })}>{tagName(t)}<Icon name="close" /></button>{/each}</div>
    {#if under2.length < 2}<TagPick label="A tag to look under" not={under2} pick={t => (picks = { of: needs, tags: [...under2, t] })} />{/if}
    <button class="do main" disabled={loading || under2.length < 2} onclick={draw}>{loading ? 'Looking' : 'Begin'}</button></section>{/if}
{:else if round && !item}<Empty text={round.all ? `That was all of this round: ${round.all === 1 ? '1 picture' : `${round.all} pictures`}.` : 'Nothing new was found under these tags.'} />
{:else if item && now}
  <div class="rv">
    <section class="look" aria-label="Picture">
      {#if round}<p class="had" role="status">{round.all - queue.length + 1} of {round.all}</p>{/if}
      <div class="pic" class:ready>{#key src}<img {src} alt="The scene at {time(now.at)}" onload={() => { seen = src; broken = '' }} onerror={() => (broken = src)} />{/key}
        {#if broken === src}<p>This picture can’t be shown. {item.views.length > 1 ? 'Try another one of the scene, or skip it.' : 'Skip it for now.'}</p>{/if}<a class="len" href="#/scene/{now.scene}/{Math.floor(now.at)}" aria-label="Open the scene at {time(now.at)}">{time(now.at)}</a></div>
      {#if item.views.length > 1}<div class="views" role="group" aria-label="Pictures of this scene">{#each item.views as v, i (v.at)}<button class="pic" aria-pressed={view === i} aria-label="At {time(v.at)}" onclick={() => (view = i)}><img src="/api/v1/scenes/{v.scene}/frame?at={v.at}&exact=true" alt="" /></button>{/each}</div>{/if}
      {#if block.ask.picture && !need}<button class="frame2" disabled={!ready} onclick={frame}><Icon name="full" />Use on a button</button>{/if}
      {#if had.length}<p class="had">You said before: {had.map(([k, v]) => `${nameOf(k)}: ${spoken(v).toLowerCase()}`).join(', ')}</p>{/if}
    </section>
    <section class="say" aria-label="Your answer">
      {#if tally}<div class="tally1" role="group" aria-label="How far it is">{#each tally.counts as c (c.name)}<span><small>{c.name}</small> <b>{num(c.n)}{#if c.of}{' '}<small>of {num(c.of)}</small>{/if}</b>{#if c.of}<i class="meter" aria-hidden="true"><i style:width="{Math.min(100, (c.n / c.of) * 100)}%"></i></i>{/if}</span>{/each}{#if tally.say}<p>{tally.say}</p>{/if}</div>{/if}
      {#if packs.length && !quick}<div class="packs" role="group" aria-label={said.length ? 'Add to your answer' : 'Answer with one tap'}>{#each packs as p, i (i)}<button class="do" disabled={!ready} onclick={() => pack(p)}>{#if said.length}<span aria-hidden="true">+&nbsp;</span>{/if}{p.name}{#if i < 9}<kbd aria-hidden="true">{i + 1}</kbd>{/if}</button>{/each}</div>{/if}
      {#if likely.length}<h3><span id="likely1">Probably in this picture</span> <small>Hold one for others like it</small></h3>
        <div class="choices" class:cards1={shown} role="group" aria-labelledby="likely1">{#each likely as p, i (keyOf(p))}{@const f = faces.get(keyOf(p)) ?? p.pictures?.[0]}<button aria-pressed={on1[i]} use:hold={() => around(Object.keys(p.says)[0])} onclick={() => (says = pressed(likely, says, i))}>{#if shown}<span class="pic">{#if f && begun}<img src={face(f)} alt="" draggable="false" />{/if}</span>{/if}<span class="nm">{p.name}</span>{#if packs.length + i < 9}<kbd aria-hidden="true">{packs.length + i + 1}</kbd>{/if}</button>{/each}</div>
        {@render wheels()}
        {#if long}<button class="fold1" aria-expanded={unfolded} onclick={() => (unfolded = !unfolded)}>All {count} choices<Icon name="down" /></button>{:else if groups.length}<h3>Everything else</h3>{/if}{/if}
      {#if !likely.length}{@render wheels()}{/if}
      {#if groups.length && (unfolded || !long || !likely.length)}
        {#if long}<input class="seek1" type="text" bind:value={typed} aria-label="Find a choice" placeholder="Find by name" autocomplete="off" maxlength="100" />{/if}
        {#if groups.length > 1 && !found}<div class="tabs" role="group" aria-label="Kinds of choices">{#each groups as g, i (i)}{@const n = g.choices.filter(c => says[c.id]).length}<button aria-pressed={group === i} onclick={() => (group = i)}>{g.name || 'Other'}{#if n}<b>{n}</b>{/if}</button>{/each}</div>{/if}
        <div class="choices" role="group" aria-label={(!found && groups[group]?.name) || 'Choices'}>{#each found ?? groups[group]?.choices ?? [] as c (c.id)}<button class:not={!!says[c.id] && says[c.id] !== 'yes'} aria-pressed={!!says[c.id]} use:hold={() => around(c.id)} onclick={() => toggle(c.id)}>{c.name}</button>{:else}<p class="had">Nothing has that name</p>{/each}</div>
      {/if}
      {#if said.length}<div class="mine"><ul aria-label="Your answer so far">{#each said as [k, v] (k)}<li><button class="v" class:dim1={v !== 'yes'} aria-label="{nameOf(k)}: {spoken(v)}. Change" onclick={() => (says = { ...says, [k]: turned(v) })}>{nameOf(k)} <b>{spoken(v)}</b></button><button class="no" aria-label="Take out {nameOf(k)}" onclick={() => (says = without(says, k))}><Icon name="close" /></button></li>{/each}</ul>
        <button class="pin" aria-pressed={keep} onclick={() => (keep = !keep)}>Keep for the next ones</button></div>{/if}
    </section>
  </div>
{:else if loading || !ended || (unavailable && tries < AGAIN)}<div class="rv"><section class="look"><div class="pic"></div></section></div>{#if unavailable}<p class="had" role="status">Getting ready. The first pictures can take a moment.</p>{/if}
{:else}<Empty text={checking?.note ? checking.note : unavailable ? 'There is nothing to look at yet: the plugin can’t get pictures.' : 'Nothing more to look at for now.'} /><button class="do" onclick={() => { tries = 0; ended = false; wrong = '' }}>Look again</button>{/if}
{#if checking?.left && !waits}<p class="had so" role="status">Checked {checking.done}, {checking.left} to go{#if checking.note}. {checking.note}{:else if !item}. What fits shows up here{/if}</p>{/if}
{#if !waits}<div class="act" role="group" aria-label="Answer">
  {#if !(quick && said.length)}{#if block.ask.undo}<button class="do" disabled={!done.at(-1)?.receipt || !!jobs.length || undoing} onclick={undo}>Undo</button>{/if}
  <button class="do" disabled={!item} onclick={skip}>Skip</button>{/if}
  {#if quick}{#each packs as p, i (i)}<button class="do quick1" class:main={!!sure && p === sureOf} disabled={!ready} aria-label={called(p)} use:hold={() => besides(p)} onclick={() => pack(p)}>{#if said.length}<span aria-hidden="true">+&nbsp;</span>{/if}{brief(p)}<kbd aria-hidden="true">{i + 1}</kbd></button>{/each}{/if}
  {#if !round && (!quick || said.length || (sure && !sureOf))}<button class="do main" class:wide1={quick && !!sure} disabled={!ready || !(said.length || sure)} onclick={save}>{#if sure}Save: {sure.name}{:else}Save{#if said.length}&nbsp;{said.length}{/if}{/if}</button>{/if}
</div>{/if}

{#snippet wheels()}{#if kinds.length}<h3><span id="kinds1">Groups</span> <small>Hold one and slide, or tap it</small></h3>
  <div class="choices kinds1" role="group" aria-labelledby="kinds1">{#each kinds as k (k)}{@const c = every.get(k)!}{@const f = c.pictures?.[0]}<button aria-haspopup="dialog" use:hold={() => around(k)} onclick={e => (wheel = { id: k, sides: inside(k), ...middle(e.currentTarget) })}>{#if f && begun}<img src={face(f)} alt="" draggable="false" />{/if}{c.name}</button>{/each}</div>{/if}{/snippet}
{#if wheel}<Wheel all={every} {kids} root={wheel.id} sides={wheel.sides} name={wheel.with?.name} x={wheel.x} y={wheel.y} by={wheel.by} {says} pick={chosen} close={() => (wheel = undefined)} />{/if}
{#if framing}<ButtonPicture {...framing} has={wears} give={dress} close={() => (framing = undefined)} />{/if}

<style>
  .round1 { display: grid; gap: 12px; justify-items: start; max-width: 520px; } .round1 h2 { margin: 0; font-size: 20px; } .round1 label { display: grid; gap: 6px; width: 100%; font-weight: 600; font-size: 15px; } .round1 select { min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font: inherit; font-size: 16px; }
  .rv { display: grid; gap: 14px; } .look, .say { display: grid; gap: 10px; align-content: start; min-width: 0; }
  .look > .pic { position: relative; display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); place-items: center; width: 100%; height: min(40dvh, 62vw); overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); }
  .look > .pic img { grid-area: 1/1; width: 100%; height: 100%; object-fit: contain; opacity: 0; } .look > .pic.ready img { opacity: 1; } .look > .pic p { grid-area: 1/1; z-index: 1; padding: 16px; text-align: center; }
  .views { display: flex; gap: 8px; } .views .pic { flex: 0 1 112px; min-width: 0; aspect-ratio: 16 / 9; overflow: hidden; padding: 0; border-radius: calc(8px * var(--rs)); background: var(--up); } .views img { width: 100%; height: 100%; object-fit: cover; } .views [aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent); }
  .from1 { display: grid; gap: 8px; margin-bottom: 12px; } .from1 p { display: flex; flex-wrap: wrap; gap: 2px 10px; align-items: baseline; } .from1 span { color: var(--dim); font-size: 14px; }
  .from1 :global(.tpick input) { width: 100%; max-width: 420px; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .seeds1 { display: flex; flex-wrap: wrap; gap: 8px; } .seeds1 button { display: flex; align-items: center; gap: 6px; min-height: 40px; padding: 0 12px; border-radius: 20px; background: var(--up); } .seeds1 :global(svg) { width: 16px; height: 16px; } .seeds1 .adds1 { background: none; box-shadow: inset 0 0 0 1px var(--line); }
  .had { color: var(--dim); font-size: 14px; } .so { margin-top: 14px; }
  .packs { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(150px, 100%), 1fr)); gap: 8px; } .packs .do { min-height: 48px; white-space: normal; } kbd { display: none; margin-left: 8px; color: var(--dim); font: inherit; font-size: 13px; }
  .say h3 { margin-top: 4px; color: var(--dim); font-weight: 600; font-size: 14px; } .choices [aria-pressed=true] kbd { color: inherit; }
  .tally1 { display: flex; flex-wrap: wrap; gap: 6px 14px; } .tally1 > span { display: grid; flex: 1 1 64px; gap: 2px; align-content: start; } .tally1 small { color: var(--dim); font-weight: 400; font-size: 13px; } .tally1 b { font-variant-numeric: tabular-nums; white-space: nowrap; } .tally1 .meter { height: 4px; } .tally1 p { flex: 1 0 100%; margin: 0; color: var(--dim); font-size: 14px; }
  .choices.cards1 { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); } .choices.cards1 button { position: relative; display: grid; grid-template-rows: auto 1fr; gap: 0; padding: 0; overflow: hidden; font-size: 14px; line-height: 1.25; text-align: left; } .choices.cards1 .pic { display: block; width: 100%; aspect-ratio: 4 / 3; background: var(--line); } .choices.cards1 img { display: block; width: 100%; height: 100%; object-fit: cover; } .choices.cards1 .nm { align-self: center; padding: 6px 8px; overflow-wrap: anywhere; }
  .choices.cards1 [aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent); } .choices.cards1 kbd { position: absolute; top: 4px; right: 4px; min-width: 20px; margin: 0; padding: 1px 5px; border-radius: 6px; background: rgb(0 0 0 / .6); color: #fff !important; text-align: center; }
  h3 small { display: none; margin-left: 6px; font-weight: 400; font-size: 13px; } @media (pointer: coarse) { h3 small { display: inline; } }
  .choices button { user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; } .kinds1 button { display: flex; align-items: center; gap: 8px; } .kinds1 img { width: 32px; height: 32px; margin-left: -6px; border-radius: 50%; object-fit: cover; pointer-events: none; }
  .frame2 { display: flex; align-items: center; justify-self: start; gap: 8px; min-height: 44px; padding: 0 12px; border-radius: calc(12px * var(--rs)); color: var(--dim); font-size: 14px; } .frame2 :global(svg) { width: 18px; height: 18px; } .frame2:disabled { opacity: .45; }
  .fold1 { display: flex; align-items: center; justify-content: space-between; min-height: 44px; padding: 0 14px; border-radius: calc(12px * var(--rs)); box-shadow: inset 0 0 0 1px var(--line); font-weight: 600; } .fold1 :global(svg) { width: 18px; height: 18px; } .fold1[aria-expanded=true] :global(svg) { rotate: 180deg; }
  .seek1 { width: 100%; min-height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .tabs { display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; } .tabs button { flex: none; min-height: 40px; padding: 0 14px; border-radius: 20px; color: var(--dim); font-weight: 600; } .tabs [aria-pressed=true] { background: var(--up); color: var(--ink); } .tabs b { margin-left: 6px; color: var(--accent); }
  .choices { display: flex; flex-wrap: wrap; gap: 8px; } .choices button, .pin { min-height: 44px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--up); } .choices [aria-pressed=true], .pin[aria-pressed=true] { background: var(--accent); color: var(--on); font-weight: 600; }
  .choices .not[aria-pressed=true] { background: none; box-shadow: inset 0 0 0 2px var(--accent); color: var(--ink); }
  .mine { display: grid; gap: 8px; justify-items: start; } .mine ul { display: flex; flex-wrap: wrap; gap: 8px; margin: 0; padding: 0; list-style: none; } .mine li { display: flex; align-items: center; border-radius: calc(12px * var(--rs)); box-shadow: inset 0 0 0 1px var(--line); } .v { min-height: 44px; padding: 0 4px 0 12px; text-align: left; } .v b { margin-left: 4px; } .dim1 b { color: var(--dim); } .mine .no { width: 44px; height: 44px; }
  .act { position: sticky; z-index: 14; bottom: 0; display: flex; gap: 8px; margin-top: 14px; padding: 10px 0; background: var(--bg); } .act .do { min-height: 48px; } .act .main { flex: 1; }
  .act { flex-wrap: wrap; } .act .do { padding-inline: 12px; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; } .act .quick1 { flex: 1 1 60px; font-size: 16px; } .act .wide1 { flex: 1 0 100%; order: -1; }
  .do:disabled { opacity: .45; } .stuck { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .stuck span { flex: 1 1 200px; }
  /* What is judged stays in sight while choosing. */
  @media (max-width: 760px) and (min-height: 560px) { .look { display: contents; } .look > .pic { position: sticky; z-index: 13; top: calc(68px + env(safe-area-inset-top)); height: min(28dvh, 56vw); box-shadow: 0 0 0 6px var(--bg); } .rv button { scroll-margin: calc(28dvh + 90px + env(safe-area-inset-top)) 0 calc(160px + env(safe-area-inset-bottom)); } }
  @media (max-width: 760px) { .act { bottom: calc(76px + env(safe-area-inset-bottom)); } }
  @media (min-width: 1080px) { .rv { grid-template-columns: minmax(0, 1fr) 400px; gap: 24px; } .look > .pic { height: min(66dvh, 46vw); } .act { margin-left: auto; width: 400px; } }
  @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } }
</style>
