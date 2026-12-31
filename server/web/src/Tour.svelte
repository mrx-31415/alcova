<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { app, device } from './lib/state.svelte'
  import { only } from './lib/api'
  import { example, steps } from './lib/example'
  import { blank } from './lib/filter'
  import { num } from './lib/format'
  import { choosing, GUIDES, unfilter, type Stop } from './lib/guides'
  import { tour } from './lib/tour.svelte'
  import { fill, found, over as hover, pinned, seen, type Act } from './lib/way'
  /** A quick look around for someone new, or help with one page: each stop lights up a real control and says what it is for. */
  const points = matchMedia('(hover: hover)').matches, sfwBefore = device.sfw, menu = document.getElementById('menu')!
  let stops = $state.raw<Stop[]>([]), root = $state<HTMLElement>(), tip = $state<HTMLElement>(), go = $state<HTMLButtonElement>(), hole = $state.raw<{ x: number; y: number; w: number; h: number } | null>(null), put = $state.raw({ x: 0, y: 0 }), /** What it is about isn't here now, so it is only told */ loose = $state(false)
  let since = 0, slow = $state(false), gone = false, hurry = false
  // What lies in the page is lit there, so that it stays lit however the page moves. The rest stays where it is on the screen.
  let base = $state<number | null>(null)
  /** Where the light is on the screen, for what may be pressed through the shield. */
  let open = $state.raw({ x: 0, y: 0 })
  /** Something is being pressed. All stays where it is until it is let go: a button that moves away from under the finger does nothing. */
  let held = false
  /** What is about to be pressed, and where the finger is. */
  let aim: HTMLElement | null = null, hand = $state.raw<{ x: number; y: number; down: boolean } | null>(null)
  const stop = $derived(stops[tour.at - 1]), last = $derived(tour.at === stops.length), COUNT = ['', '', '', 'Three', 'Four', 'Five']
  const help = tour.of === 'look' ? null : GUIDES[tour.of], first = help?.first ?? '#main .card .cover,#main .empty'
  async function plan(): Promise<Stop[]> {
    if (help) { const all = typeof help.stops === 'function' ? await help.stops() : help.stops; return tour.all ? all : all.filter(s => s.ready || seen(s.at)) }
    const card = seen('#main .card .cover'), bar = !!seen('#bar .sfwb'), plays = card?.matches('.can-preview')
    // Something of one's own to choose and to look for, if the library has enough.
    const own = await Promise.race([example('scenes'), wait(2500).then(() => null)]), v = own && steps(own, app.view.sort), text = seen('#main .card .who button')?.textContent || own?.a.name || 'theme', wide = () => matchMedia('(min-width:1080px)').matches, eye = (bar ? '#bar' : '#menu') + ' .sfwb'
    return [
      ...(card ? [{ id: 'card', at: '#main .card', live: true, ready: () => hover(seen('#main .card .cover')), way: [{ tap: '#main .card .cover', hold: true }], title: !plays ? 'Open a scene to play it' : points ? 'Point at a scene to preview it' : 'Hold a scene to preview it',
        says: (plays ? 'Open it to play the whole thing.' : `Once it has a preview, ${points ? 'pointing at' : 'holding'} it shows that.`) + ' The list keeps your place for when you come back.' } as Stop] : []),
      { id: 'filter', at: v ? '#side .picked' : '#filter,#dfilter,#side', title: 'Narrow it down', says: v ? `This is an example: ${num(own.one)} ${own.one === 1 ? 'scene has' : 'scenes have'} this tag. Add performers or anything else, and each choice leaves fewer.` : 'Pick tags, performers or anything else. The numbers show how many scenes each choice leaves.',
        ready: () => { hover(seen('#main .card .cover'), false); if (v) { app.example(v.one); if (!wide()) app.panel = true } },
        way: v ? [{ run: () => { hover(seen('#main .card .cover'), false); app.example(blank(app.view.sort)) } }, { tap: () => (wide() || app.panel ? null : seen('#filter,#dfilter')), maybe: true }, ...choosing('scenes', own.a)] : undefined },
      { id: 'search', at: '#found section', title: 'Jump anywhere', says: 'Search finds scenes, performers, tags and settings from any page. Press what you want to go there.' + (points ? ' Ctrl K opens it too.' : ''),
        ready: () => { app.panel = false; unfilter(); app.finding = true; tick().then(() => fill('#fq', text)) },
        way: [{ tap: () => (app.panel && !wide() ? seen('#side .top .x') : null), maybe: true }, { run: () => { app.panel = false; unfilter() } }, { tap: '#all,#dsearch' }, { tap: '#fq', type: text }] },
      { id: 'sfw', at: bar ? '#bar .sfwb' : '#menu .sfwb', live: true, title: 'Someone walking in?', ready: () => { app.finding = false; device.set('sfw', true) }, way: [{ tap: '#fx', maybe: true }, ...(bar ? [] : menuWay), { tap: () => (device.sfw ? null : seen(eye)), maybe: true }],
        says: 'SFW mode covers pictures and names at once, as it does now. Try it: press ' + (bar ? 'the eye to see them again.' + (points ? ' Alt S does the same.' : '') : 'SFW, here in the menu, to see them again.') },
      { id: 'menu', at: '#menu .mline', way: [{ tap: () => (device.sfw !== sfwBefore ? seen(eye) : null), maybe: true }, ...menuWay], title: app.me?.can_edit ? 'Library and Settings' : 'Settings', says: (app.me?.can_edit ? 'Both are in the menu. Library has new scenes that wait for a match, and tidying up. ' : 'They are in the menu. ') + 'The ? at the bottom of the menu is Help, where you can take this tour again.' },
    ]
  }
  /** Whether something of the page lies over it, such as a video that stays at the top. */
  function hidden(el: HTMLElement) {
    const r = el.getBoundingClientRect()
    return [r.y + 2, r.y + r.height / 2].some(y => { const top = document.elementsFromPoint(r.x + r.width / 2, y).find(x => !root?.contains(x)); return !!top && !el.contains(top) && !top.contains(el) })
  }
  const end = () => { tour.at = -1 }
  const menuWay: Act[] = [{ tap: () => (menu.matches(':popover-open') ? null : seen('[popovertarget=menu]')), maybe: true, show: true }]
  const from = document.activeElement as HTMLElement | null, top = scrollY
  /** An open menu closes at any press outside it, so during its stops it only listens to the tour. */
  function menus(open: boolean) {
    if (open === (menu.popover === 'manual')) return
    if (menu.matches(':popover-open')) menu.hidePopover()
    menu.popover = open ? 'manual' : 'auto'
    // What opens last is on top.
    if (open) { menu.showPopover(); root?.hidePopover(); root?.showPopover() }
  }
  onMount(() => {
    const late = setTimeout(() => (slow = true), 700)
    only.looking = !!help
    // An example can be shorter than what was there. With room below, the page doesn't have to jump back, and anything can be brought up to where there is space.
    const main = document.getElementById('main'); if (help && main) main.style.paddingBottom = '70vh'
    root!.showPopover()
    ;(async () => { for (const till = performance.now() + (tour.all ? 2000 : 3000); performance.now() < till && !seen(first);) await new Promise(r => setTimeout(r, 50)); const all = await plan(); if (!gone) stops = all })()
    return () => { gone = true; clearTimeout(late); only.looking = tour.busy = false; if (main) main.style.paddingBottom = ''; menus(false); if (!help) { hover(seen('#main .card .cover'), false); app.finding = app.panel = false; unfilter() } help?.after?.(); if (help && app.page === tour.page) scrollTo({ top }); if (device.sfw !== sfwBefore) device.set('sfw', sfwBefore); (!help ? document.getElementById('main')?.querySelector<HTMLElement>('.card .cover') : from?.isConnected ? from : seen('.help6'))?.focus({ preventScroll: true }) }
  })
  $effect(() => { if (app.page !== tour.page || tour.at > stops.length && stops.length) untrack(end) })
  // Each stop: get it into view, light it, and follow it if it moves, such as when pictures arrive.
  $effect(() => {
    const s = stop; void tour.at
    if (!stops.length) return
    let frame = 0, over = false
    since = performance.now()
    untrack(() => {
      if (s?.id !== 'sfw' && device.sfw !== sfwBefore) device.set('sfw', sfwBefore)
      menus(!!s && s.at.startsWith('#menu'))
      if (s?.id === 'card') { const r = seen(s.at)?.getBoundingClientRect(); if (r && (r.top < 70 || r.bottom > innerHeight - 70)) seen(s.at)!.scrollIntoView({ block: 'center' }) }
      s?.ready?.()
      tick().then(() => { if (!over) go?.focus({ preventScroll: true }) })
    })
    let settled = 0
    const follow = () => {
      frame = requestAnimationFrame(follow)
      if (held) return
      raise()
      if (!s) { if (hole) hole = null; return }
      let el = s.id !== 'card' && !tour.busy ? seen(s.at) : null
      if (el && coming(el)) el = null
      // Once when it is there, and once more if what came above it has moved it away.
      if (el && !settled) { settled = 1; settle(el) }
      else if (el && settled === 1 && performance.now() - since > 900) { settled = 2; const r = el.getBoundingClientRect(); if (r.top < 50 || r.top > innerHeight - 60 || hidden(el)) settle(el) }
      place(s)
    }
    untrack(follow)
    return () => { over = true; cancelAnimationFrame(frame) }
  })
  /** What opens last is on top, so this goes on top of a window that opened. */
  let under: Element | null = null
  function raise() {
    const it = document.querySelector('dialog:popover-open')
    if (it && it !== under) { root?.hidePopover(); root?.showPopover(); go?.focus({ preventScroll: true }) }
    under = it
  }
  /** A panel that is still sliding in. */
  const coming = (el: HTMLElement) => { const r = el.getBoundingClientRect(); return performance.now() - since < 3000 && !!el.closest('#side,#menu') && (r.top >= innerHeight || r.bottom <= 0 || r.left >= innerWidth || r.right <= 0) }
  /** There has to be room for what is said, below it. On a phone the video stays at the top and covers what is under it. */
  function settle(el: HTMLElement) {
    const r = el.getBoundingClientRect(), side = el.closest('#side')
    // Only the filters move, not the page behind them.
    if (side) {
      // What was chosen stays at the top of them.
      const bar = side.querySelector('.top'), below = bar && !bar.contains(el) ? bar.getBoundingClientRect().bottom + 14 : 0
      side.scrollBy({ top: Math.min(r.top + r.height / 2 - innerHeight * .44, r.top - below) }); return
    }
    if (el.closest('dialog')) { if (el.closest('.ebody')) el.scrollIntoView({ block: 'center' }); return }
    if (pinned(el)) return
    if (r.top < innerHeight * .36 || r.bottom > innerHeight - 260) scrollBy({ top: r.height < innerHeight * .3 ? r.top - innerHeight * .4 : r.top - 90 })
    // However large the video is, what is under it comes out all the way.
    for (let n = 0; n < 20 && hidden(el); n++) scrollBy({ top: -40, behavior: 'instant' })
  }
  const wait = (ms: number) => new Promise(r => setTimeout(r, ms)), over = () => gone || hurry
  async function until<T>(what: () => T | null | false | undefined, ms: number) { for (const till = performance.now() + ms; ;) { const it = what(); if (it || over() || performance.now() > till) return it || null; await wait(30) } }
  async function act(a: Act) {
    if ('run' in a) { a.run(); await tick(); return }
    const el = await until(() => found(a.tap), a.maybe ? 250 : 3000)
    if (!el || over()) return
    aim = el; settle(el)
    let last = NaN
    await wait(60); await until(() => { const y = el.getBoundingClientRect().top, still = y === last; last = y; return still }, 900)
    if (over()) return
    const r = el.getBoundingClientRect(), y = base == null ? 0 : scrollY - base
    hand = { x: r.left + Math.min(r.width / 2, 120), y: r.top + r.height / 2 + y, down: false }
    await wait(950); if (over()) return
    hand = { ...hand, down: true }
    await wait(220); if (over()) return
    if (a.type != null) {
      const box = el as HTMLInputElement
      for (let n = 1; n <= a.type.length; n++) { box.value = a.type.slice(0, n); box.dispatchEvent(new Event('input', { bubbles: true })); if (n < 14) await wait(75); if (over()) return }
    } else if (a.hold) { hover(el); await wait(900) } else if (!a.show) el.click()
    hand = { ...hand, down: false }
    await tick(); await wait(a.type != null ? 700 : 500)
  }
  /** On to the next stop. What leads there is done the way one would do it oneself. Another press doesn't wait for that. */
  async function next() {
    if (tour.busy) { hurry = true; return }
    if (last) { end(); return }
    const to = tour.at + 1, way = stops[to - 1]?.way
    if (!way || matchMedia('(prefers-reduced-motion: reduce)').matches) { tour.at = to; return }
    const r = go?.getBoundingClientRect()
    tour.busy = true; hurry = false
    if (r) hand = { x: r.left + r.width / 2, y: r.top + r.height / 2 + (base == null ? 0 : scrollY - base), down: false }
    try { await tick(); await wait(30); for (const a of way) { if (over()) break; await act(a) } } finally { aim = null; hand = null; if (!gone) { tour.busy = false; tour.at = to } }
  }
  function place(s: Stop) {
    // Between two presses the light stays where it was.
    const el = tour.busy ? (aim?.isConnected ? aim : null) : seen(s.at)
    if (!el && tour.busy) return
    if (el && coming(el)) return
    // What it is about may still be on its way.
    if (!el && s.ready && performance.now() - since < 1500) return
    if (!el && (tour.all || s.ready) && tip) { hole = null; loose = true; base = null; put = { x: (innerWidth - tip.offsetWidth) / 2, y: (innerHeight - tip.offsetHeight) / 2 }; return }
    if (!el && help) end()
    if (!el || !tip) return
    loose = false
    const stays = pinned(el)
    if (stays !== (base == null)) base = stays ? null : scrollY
    const r = el.getBoundingClientRect(), off = base == null ? 0 : scrollY - base, g = 6, h = { x: r.left - g, y: r.top - g + off, w: r.width + 2 * g, h: Math.min(r.bottom, innerHeight - 12) - r.top + 2 * g }, W = tip.offsetWidth, H = tip.offsetHeight, m = el.closest('#menu')?.getBoundingClientRect()
    // Beside a card or the menu if there is room, else below, else above.
    let x = r.left, y = r.bottom + 20
    const side = m ?? (r.height > 120 ? r : null)
    if (side && side.right + 22 + W < innerWidth - 16) { x = side.right + 22; y = r.top }
    else if (y + H > innerHeight - 16) y = (m?.top ?? r.top) - H - 20
    if (s.above && r.top - H - 20 >= 16) y = r.top - H - 20
    if (y < 16 && y + H > r.top) y = r.top - H - 20 >= 16 ? r.top - H - 20 : 16
    const p = { x: Math.max(16, Math.min(x, innerWidth - W - 16)), y: Math.max(16, Math.min(y, innerHeight - H - 16)) + off }
    if (Math.abs(open.x - h.x) + Math.abs(open.y - (h.y - off)) > .5) open = { x: h.x, y: h.y - off }
    if (!hole || Object.entries(h).some(([k, v]) => Math.abs(hole![k as 'x'] - v) > .5)) hole = h
    if (Math.abs(p.x - put.x) + Math.abs(p.y - put.y) > .5) put = p
  }
  /** Keys stay in the tour. What is lit joins in where it can be tried. */
  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); end(); return }
    // Safari on a Mac leaves the focus nowhere after a click on a button, and Enter would do nothing.
    if ((e.key === 'Enter' || e.key === ' ') && !e.repeat && go && (document.activeElement ?? document.body) === document.body) { e.preventDefault(); e.stopImmediatePropagation(); go.click(); return }
    if (e.altKey || e.ctrlKey || e.metaKey || !['Tab', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) return
    const lit = stop?.live ? seen(stop.at) : null, all = [...(lit ? [lit.matches('button') ? lit : lit.querySelector<HTMLElement>('a,input')!] : []), ...(root?.querySelectorAll<HTMLElement>('button') ?? [])]
    if (!all.length) return
    e.preventDefault(); e.stopImmediatePropagation()
    const back = e.key === 'ArrowLeft' || e.key === 'ArrowUp' || e.key === 'Tab' && e.shiftKey, i = all.indexOf(document.activeElement as HTMLElement)
    all[(i < 0 ? all.length - 1 : i + (back ? -1 : 1) + all.length) % all.length].focus({ preventScroll: true })
  }
  const shut = $derived(hole && stop?.live && !tour.busy ? `path(evenodd,"M0 0H9999V9999H0ZM${open.x} ${open.y}h${hole.w}v${hole.h}h${-hole.w}z")` : 'none')
</script>
<svelte:window onkeydowncapture={keys} onpointerdowncapture={() => (held = true)} onpointerupcapture={() => (held = false)} onpointercancelcapture={() => (held = false)} onblur={() => (held = false)} />
<div class="tour" class:page={base != null} class:busy={tour.busy} style:top={base == null ? null : base + 'px'} popover="manual" bind:this={root}>
  {#if stops.length}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions --><div class="shield" class:dark={!stop && !tour.busy || loose} style:clip-path={shut} onclick={() => { if (tour.busy) hurry = true }}></div>
    {#if stop}{#if hole}<div class="hole" style="left:{hole.x}px;top:{hole.y}px;width:{hole.w}px;height:{hole.h}px"></div>{/if}
      <div class="tip3" role="dialog" aria-labelledby="tour-title" aria-describedby="tour-says" bind:this={tip} style="left:{put.x}px;top:{put.y}px" style:visibility={hole || loose ? null : 'hidden'}>
        <div aria-live="polite"><h2 id="tour-title">{stop.title}</h2><p id="tour-says">{stop.says}</p></div>
        <div class="tnav">{#if !last}<button class="quiet" onclick={end}>Skip</button>{/if}<small>{tour.at} of {stops.length}</small><button class="go" bind:this={go} onclick={next}>{last ? 'Done' : 'Next'}</button></div></div>
    {:else if !tour.busy}<div class="offer3"><div class="tip3" role="dialog" aria-labelledby="tour-title" aria-describedby="tour-says">
        <h2 id="tour-title">Take a quick look around?</h2><p id="tour-says">{COUNT[stops.length]} stops, about a minute. You can stop at any point.</p>
        <div class="tnav"><button class="quiet" onclick={end}>Skip</button><button class="go" bind:this={go} onclick={next}>Show me</button></div></div></div>{/if}
    {#if hand}<i class="hand" class:down={hand.down} style="left:{hand.x}px;top:{hand.y}px" aria-hidden="true"></i>{/if}
    {#if tour.busy}<small class="hurry" aria-hidden="true">{points ? 'Click' : 'Tap'} anywhere to skip ahead</small>{/if}
  {:else if slow}<div class="shield dark"></div><div class="offer3"><p class="tip3 soon" role="status">Getting an example ready…</p></div>
  {/if}
</div>
<style>
  .tour { position: fixed; inset: 0; width: 100%; height: 100%; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; overflow: hidden; background: none; color: var(--ink); pointer-events: none; } .tour > :global(*) { pointer-events: auto; }
  /* In the page, so that it can't come apart from what it lights, also while a phone moves its own bars. */
  .tour.page { position: absolute; inset: auto; left: 0; height: 0; overflow: visible; }
  .busy .hole { transition: all .7s cubic-bezier(.4, .1, .2, 1); }
  .hurry { position: fixed; left: 50%; bottom: calc(24px + env(safe-area-inset-bottom)); translate: -50%; padding: 9px 16px; border-radius: 20px; background: var(--bg2); color: var(--dim); box-shadow: inset 0 0 0 1px var(--line), 0 8px 24px #0008; font-size: 14px; white-space: nowrap; pointer-events: none !important; animation: comes .3s .6s both; }
  @media (max-width: 760px) { .hurry { bottom: calc(108px + env(safe-area-inset-bottom)); } }
  .busy .tip3 { opacity: 0; pointer-events: none; }
  .hand { position: absolute; width: 38px; height: 38px; margin: -19px 0 0 -19px; border-radius: 50%; background: color-mix(in srgb, #fff 78%, transparent); box-shadow: 0 0 0 2px #fff, 0 0 0 4px #0009, 0 6px 20px #000a; pointer-events: none !important; transition: left .7s cubic-bezier(.4, .1, .2, 1), top .7s cubic-bezier(.4, .1, .2, 1), scale .15s; animation: comes .2s both; }
  .hand.down { scale: .72; } .hand.down::after { content: ''; position: absolute; inset: 0; border-radius: 50%; box-shadow: 0 0 0 3px var(--accent); animation: rings .45s ease-out both; }
  @keyframes rings { to { scale: 2.4; opacity: 0; } }
  .shield { position: fixed; inset: 0; } .dark { background: #000a; animation: comes .3s both; }
  .hole { position: absolute; border-radius: 18px; box-shadow: 0 0 0 200vmax #000a, 0 0 0 2px var(--accent); transition: all .7s cubic-bezier(.3, .3, .2, 1); pointer-events: none !important; }
  .tip3 { position: absolute; width: min(340px, calc(100vw - 32px)); padding: 20px; border-radius: calc(20px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line), 0 24px 60px #0008; transition: left .7s cubic-bezier(.3, .3, .2, 1), top .7s cubic-bezier(.3, .3, .2, 1), opacity .3s; }
  h2 { font-stretch: var(--tight); font-weight: 800; font-size: 25px; line-height: 1.1; margin: 0 0 8px; text-wrap: balance; } p { margin: 0; color: var(--dim); text-wrap: pretty; }
  .tnav { display: flex; align-items: center; gap: 6px; margin-top: 16px; } small { color: var(--dim); font-variant-numeric: tabular-nums; }
  .go { min-height: 44px; margin-left: auto; padding: 0 22px; border-radius: calc(22px * var(--rs)); background: var(--accent); color: var(--on); font-weight: 700; } .quiet { min-height: 44px; margin-left: -12px; padding: 0 12px; border-radius: calc(22px * var(--rs)); color: var(--dim); font-weight: 600; } .quiet:hover { color: var(--ink); background: var(--up); }
  .offer3 { position: fixed; inset: 0; display: grid; place-items: center; padding: 20px; } .offer3 .tip3 { position: static; width: min(420px, 100%); padding: 28px; animation: comes .4s both; } .offer3 h2 { font-size: 34px; }
  .offer3 .soon { width: auto; padding: 18px 26px; color: var(--ink); font-weight: 600; }
  @keyframes comes { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .hole, .tip3 { transition: none; } }
</style>
