<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { app, device } from './lib/state.svelte'
  import { only } from './lib/api'
  import { GUIDES, type Stop } from './lib/guides'
  import { tour } from './lib/tour.svelte'
  /** A quick look around for someone new, or help with one page: each stop lights up a real control and says what it is for. */
  const seen = (all: string) => [...document.querySelectorAll<HTMLElement>(all)].find(x => x.checkVisibility({ visibilityProperty: true }) && x.getBoundingClientRect().width) ?? null
  const points = matchMedia('(hover: hover)').matches, sfwBefore = device.sfw, menu = document.getElementById('menu')!
  let stops = $state.raw<Stop[]>([]), root = $state<HTMLElement>(), tip = $state<HTMLElement>(), go = $state<HTMLButtonElement>(), hole = $state.raw<{ x: number; y: number; w: number; h: number } | null>(null), put = $state.raw({ x: 0, y: 0 }), /** What it is about isn't here now, so it is only told */ loose = $state(false)
  let since = 0, slow = $state(false)
  const stop = $derived(stops[tour.at - 1]), last = $derived(tour.at === stops.length), COUNT = ['', '', '', 'Three', 'Four', 'Five']
  const help = tour.of === 'look' ? null : GUIDES[tour.of], first = help?.first ?? '#main .card .cover,#main .empty'
  async function plan(): Promise<Stop[]> {
    if (help) { const all = typeof help.stops === 'function' ? await help.stops() : help.stops; return tour.all ? all : all.filter(s => s.ready || seen(s.at)) }
    const card = seen('#main .card .cover'), bar = !!seen('#bar .sfwb'), plays = card?.matches('.can-preview')
    return [
      ...(card ? [{ id: 'card', at: '#main .card', live: true, title: !plays ? 'Open a scene to play it' : points ? 'Point at a scene to preview it' : 'Hold a scene to preview it',
        says: (plays ? 'Open it to play the whole thing.' : `Once it has a preview, ${points ? 'pointing at' : 'holding'} it shows that.`) + ' The list keeps your place for when you come back.' } as Stop] : []),
      { id: 'filter', at: '#filter,#dfilter,#side', title: 'Narrow it down', says: 'Pick tags, performers or anything else. The numbers show how many scenes each choice leaves.' },
      { id: 'search', at: '#all,#dsearch', title: 'Jump anywhere', says: 'Finds scenes, performers, tags and settings from any page.' + (points ? ' Ctrl K opens it too.' : '') },
      { id: 'sfw', at: bar ? '#bar .sfwb' : '#menu .sfwb', live: true, title: 'Someone walking in?', says: 'SFW mode covers pictures and names at once. Try it: press ' + (bar ? 'the eye.' + (points ? ' Alt S does the same.' : '') : 'SFW. You find it here, in the menu.') },
      { id: 'menu', at: '#menu .mline', title: app.me?.can_edit ? 'Library and Settings' : 'Settings', says: (app.me?.can_edit ? 'Both are in the menu. Library has new scenes that wait for a match, and tidying up. ' : 'They are in the menu. ') + 'You can take this tour again in Settings, under Account.' },
    ]
  }
  /** Whether something of the page lies over it, such as a video that stays at the top. */
  function hidden(el: HTMLElement) {
    const r = el.getBoundingClientRect()
    return [r.y + 2, r.y + r.height / 2].some(y => { const top = document.elementsFromPoint(r.x + r.width / 2, y).find(x => !root?.contains(x)); return !!top && !el.contains(top) && !top.contains(el) })
  }
  const end = () => { tour.at = -1 }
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
    let gone = false
    const late = help ? setTimeout(() => (slow = true), 700) : 0
    only.looking = !!help
    root!.showPopover()
    ;(async () => { for (const till = performance.now() + (tour.all ? 2000 : 3000); performance.now() < till && !seen(first);) await new Promise(r => setTimeout(r, 50)); const all = await plan(); if (!gone) stops = all })()
    return () => { gone = true; clearTimeout(late); only.looking = false; menus(false); help?.after?.(); if (help && app.page === tour.page) scrollTo({ top }); if (device.sfw !== sfwBefore) device.set('sfw', sfwBefore); (!help ? document.getElementById('main')?.querySelector<HTMLElement>('.card .cover') : from?.isConnected ? from : seen('.help6'))?.focus({ preventScroll: true }) }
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
      tick().then(() => { if (over) return
      // There has to be room for what is said, below it. On a phone the video stays at the top and covers what is under it.
      const el = help && s ? seen(s.at) : null, r = el?.getBoundingClientRect()
      const side = el?.closest('#side')
      // Only the filters move, not the page behind them.
      if (side && r) side.scrollBy({ top: r.top + r.height / 2 - innerHeight * .44 })
      else if (r && (r.top < innerHeight * .36 || r.bottom > innerHeight - 260)) scrollBy({ top: r.height < innerHeight * .3 ? r.top - innerHeight * .4 : r.top - 90 })
      // However large the video is, what is under it comes out all the way.
      if (el && !el.closest('#side')) for (let n = 0; n < 20 && hidden(el); n++) scrollBy({ top: -40, behavior: 'instant' })
      go?.focus({ preventScroll: true }) })
    })
    const follow = () => { frame = requestAnimationFrame(follow); if (s) place(s); else if (hole) hole = null }
    follow()
    return () => { over = true; cancelAnimationFrame(frame) }
  })
  function place(s: Stop) {
    const el = seen(s.at)
    // What it is about may still be on its way.
    if (!el && s.ready && performance.now() - since < 700) return
    if (!el && (tour.all || s.ready) && tip) { hole = null; loose = true; put = { x: (innerWidth - tip.offsetWidth) / 2, y: (innerHeight - tip.offsetHeight) / 2 }; return }
    if (!el && help) end()
    if (!el || !tip) return
    loose = false
    const r = el.getBoundingClientRect(), g = 6, h = { x: r.left - g, y: r.top - g, w: r.width + 2 * g, h: Math.min(r.bottom, innerHeight - 12) - r.top + 2 * g }, W = tip.offsetWidth, H = tip.offsetHeight, m = el.closest('#menu')?.getBoundingClientRect()
    // Beside a card or the menu if there is room, else below, else above.
    let x = r.left, y = r.bottom + 20
    const side = m ?? (r.height > 120 ? r : null)
    if (side && side.right + 22 + W < innerWidth - 16) { x = side.right + 22; y = r.top }
    else if (y + H > innerHeight - 16) y = (m?.top ?? r.top) - H - 20
    if (y < 16 && y + H > r.top) y = r.top - H - 20 >= 16 ? r.top - H - 20 : 16
    const p = { x: Math.max(16, Math.min(x, innerWidth - W - 16)), y: Math.max(16, Math.min(y, innerHeight - H - 16)) }
    if (!hole || Object.entries(h).some(([k, v]) => Math.abs(hole![k as 'x'] - v) > .5)) hole = h
    if (Math.abs(p.x - put.x) + Math.abs(p.y - put.y) > .5) put = p
  }
  /** Keys stay in the tour. What is lit joins in where it can be tried. */
  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); end(); return }
    if (e.altKey || e.ctrlKey || e.metaKey || !['Tab', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) return
    const lit = stop?.live ? seen(stop.at) : null, all = [...(lit ? [lit.matches('button') ? lit : lit.querySelector<HTMLElement>('a,input')!] : []), ...(root?.querySelectorAll<HTMLElement>('button') ?? [])]
    if (!all.length) return
    e.preventDefault(); e.stopImmediatePropagation()
    const back = e.key === 'ArrowLeft' || e.key === 'ArrowUp' || e.key === 'Tab' && e.shiftKey, i = all.indexOf(document.activeElement as HTMLElement)
    all[(i < 0 ? all.length - 1 : i + (back ? -1 : 1) + all.length) % all.length].focus({ preventScroll: true })
  }
  const shut = $derived(hole && stop?.live ? `path(evenodd,"M0 0H9999V9999H0ZM${hole.x} ${hole.y}h${hole.w}v${hole.h}h${-hole.w}z")` : 'none')
</script>
<svelte:window onkeydowncapture={keys} />
<div class="tour" popover="manual" bind:this={root}>
  {#if stops.length}
    <div class="shield" class:dark={!stop || loose} style:clip-path={shut}></div>
    {#if stop}{#if hole}<div class="hole" style="left:{hole.x}px;top:{hole.y}px;width:{hole.w}px;height:{hole.h}px"></div>{/if}
      <div class="tip3" role="dialog" aria-labelledby="tour-title" aria-describedby="tour-says" bind:this={tip} style="left:{put.x}px;top:{put.y}px" style:visibility={hole || loose ? null : 'hidden'}>
        <div aria-live="polite"><h2 id="tour-title">{stop.title}</h2><p id="tour-says">{stop.says}</p></div>
        <div class="tnav">{#if !last}<button class="quiet" onclick={end}>Skip</button>{/if}<small>{tour.at} of {stops.length}</small><button class="go" bind:this={go} onclick={() => last ? end() : tour.at++}>{last ? 'Done' : 'Next'}</button></div></div>
    {:else}<div class="offer3"><div class="tip3" role="dialog" aria-labelledby="tour-title" aria-describedby="tour-says">
        <h2 id="tour-title">Take a quick look around?</h2><p id="tour-says">{COUNT[stops.length]} stops, less than a minute. You can stop at any point.</p>
        <div class="tnav"><button class="quiet" onclick={end}>Skip</button><button class="go" bind:this={go} onclick={() => tour.at++}>Show me</button></div></div></div>{/if}
  {:else if slow}<div class="shield dark"></div><div class="offer3"><p class="tip3 soon" role="status">Getting an example ready…</p></div>
  {/if}
</div>
<style>
  .tour { position: fixed; inset: 0; width: 100%; height: 100%; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; overflow: hidden; background: none; color: var(--ink); pointer-events: none; } .tour > :global(*) { pointer-events: auto; }
  .shield { position: absolute; inset: 0; } .dark { background: #000a; animation: comes .3s both; }
  .hole { position: absolute; border-radius: 18px; box-shadow: 0 0 0 200vmax #000a, 0 0 0 2px var(--accent); transition: all .45s cubic-bezier(.2, .8, .2, 1); pointer-events: none !important; }
  .tip3 { position: absolute; width: min(340px, calc(100vw - 32px)); padding: 20px; border-radius: calc(20px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line), 0 24px 60px #0008; transition: left .45s cubic-bezier(.2, .8, .2, 1), top .45s cubic-bezier(.2, .8, .2, 1); }
  h2 { font-stretch: var(--tight); font-weight: 800; font-size: 25px; line-height: 1.1; margin: 0 0 8px; text-wrap: balance; } p { margin: 0; color: var(--dim); text-wrap: pretty; }
  .tnav { display: flex; align-items: center; gap: 6px; margin-top: 16px; } small { color: var(--dim); font-variant-numeric: tabular-nums; }
  .go { min-height: 44px; margin-left: auto; padding: 0 22px; border-radius: calc(22px * var(--rs)); background: var(--accent); color: var(--on); font-weight: 700; } .quiet { min-height: 44px; margin-left: -12px; padding: 0 12px; border-radius: calc(22px * var(--rs)); color: var(--dim); font-weight: 600; } .quiet:hover { color: var(--ink); background: var(--up); }
  .offer3 { position: absolute; inset: 0; display: grid; place-items: center; padding: 20px; } .offer3 .tip3 { position: static; width: min(420px, 100%); padding: 28px; animation: comes .4s both; } .offer3 h2 { font-size: 34px; }
  .offer3 .soon { width: auto; padding: 18px 26px; color: var(--ink); font-weight: 600; }
  @keyframes comes { from { opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .hole, .tip3 { transition: none; } }
</style>
