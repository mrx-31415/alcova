<script lang="ts">
  import { untrack } from 'svelte'
  import { face, type Choice, type Says } from './lib/answering'
  import { isWay, nearest } from './lib/arrows'
  import { paged, ring, under } from './lib/wheel'
  import Icon from './Icon.svelte'
  /** What is below a choice, around the finger that holds it: drag to one and let go. Resting on one that has more below it opens that.
   * After a tap, or when the finger is let go where it was, it stays open and works with taps, a mouse or the arrow keys. */
  let { all, kids, root, x, y, by, says, pick, close }: { all: Map<string, Choice>; kids: Map<string, string[]>; root: string; x: number; y: number; /** The pointer that holds it open */ by?: number; says: Says; pick: (id: string) => void; close: () => void } = $props()
  const REST = 380, MOVED = 14
  let box = $state<HTMLDialogElement>(), wide = $state(innerWidth), high = $state(innerHeight)
  // svelte-ignore state_referenced_locally
  let path = $state.raw([{ id: root, x, y, page: 0 }]), held = $state(by != null), over = $state<number | undefined>(-1)
  // svelte-ignore state_referenced_locally
  let from = { x, y }, last = from, moved = false, freed = -Infinity, rest: ReturnType<typeof setTimeout> | undefined
  const now = $derived(path[path.length - 1]), part = $derived(paged(kids.get(now.id) ?? [], now.page)), n = $derived(part.shown.length + (part.more ? 1 : 0)), at = $derived(ring(n, now, wide, high))
  const nameOf = (id: string) => all.get(id)?.name ?? id
  const told = $derived(over == null ? 'Let go to close' : over < 0 ? nameOf(now.id) : over < part.shown.length ? nameOf(part.shown[over]) : 'More')
  // A phone may send a click after the finger that held it is let go, which now is on the middle.
  // Held, the page below keeps the finger, so it isn't in the way of it. Let go, it is a window like others.
  $effect(() => { const b = box, h = held; if (!b) return; untrack(() => { if (b.open) b.close(); if (h) b.show(); else b.showModal(); b.querySelector('button')?.focus({ preventScroll: true }) }) })
  $effect(() => () => clearTimeout(rest))
  const again = () => { from = last; moved = false; over = -1; clearTimeout(rest) }
  function open(i: number) {
    if (i < part.shown.length) path = [...path, { id: part.shown[i], ...at.spots[i], page: 0 }]
    else path = [...path.slice(0, -1), { ...now, page: now.page + 1 }]
    again(); if (held) navigator.vibrate?.(8)
    else box?.querySelector<HTMLElement>('.mid')?.focus({ preventScroll: true })
  }
  const opens = (i: number) => i >= part.shown.length || !!kids.get(part.shown[i])?.length
  const take = (id: string) => { pick(id); close() }
  const press = (i: number) => (opens(i) ? open(i) : take(part.shown[i]))
  function move(e: PointerEvent) {
    if (!held || e.pointerId !== by) return
    last = { x: e.clientX, y: e.clientY }
    if (!moved && Math.hypot(last.x - from.x, last.y - from.y) < MOVED) return
    moved = true; const i = under(at, last)
    if (i === over) return
    over = i; clearTimeout(rest)
    if (i != null && i >= 0 && opens(i)) rest = setTimeout(() => open(i), REST)
  }
  function up(e: PointerEvent) {
    if (!held || e.pointerId !== by) return
    clearTimeout(rest); freed = e.timeStamp
    if (!moved) { if (path.length > 1 && !now.page) take(now.id); else held = false }
    else if (over == null) close()
    else if (over < 0) take(now.id)
    else if (over < part.shown.length) take(part.shown[over])
    else { open(over); held = false }
  }
  function back() { if (path.length > 1) { path = path.slice(0, -1); again() } else close() }
  function key(e: KeyboardEvent) {
    e.stopPropagation()
    if (!isWay(e.key) || !box) return
    e.preventDefault()
    const l = [...box.querySelectorAll<HTMLElement>('button')], a = document.activeElement as HTMLElement, o = l.filter(b => b !== a), i = nearest((l.includes(a) ? a : l[0]).getBoundingClientRect(), e.key, o.map(b => b.getBoundingClientRect()))
    if (i >= 0) o[i].focus({ preventScroll: true })
  }
</script>

<svelte:window bind:innerWidth={wide} bind:innerHeight={high} onpointermove={move} onpointerup={up} onpointercancel={e => { if (held && e.pointerId === by) close() }} />
<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<dialog class="wheel1" class:held bind:this={box} aria-label="What is below {nameOf(now.id)}" onkeydown={key} onclickcapture={e => { if (e.detail && e.timeStamp - freed < 350) e.stopPropagation() }} oncancel={e => { e.preventDefault(); back() }} onclick={e => { if (e.target === box) close() }}>
  {#if held}<p class="over1" aria-hidden="true" style:left="{at.x}px" style:top="{Math.min(...at.spots.map(s => s.y)) - at.size / 2 - 8}px">{told}</p>{/if}
  {#snippet inside(id: string)}{@const p = all.get(id)?.pictures?.[0]}{#if p}<img src={face(p)} alt="" draggable="false" />{/if}<span class:over={!!p}>{nameOf(id)}</span>{/snippet}
  <button class="mid" class:on={held && over === -1} aria-pressed={says[now.id] === 'yes'} style:left="{at.x}px" style:top="{at.y}px" style:width="{at.size}px" onclick={() => take(now.id)}>{@render inside(now.id)}</button>
  {#each at.spots as s, i (part.shown[i] ?? '')}{@const id = part.shown[i]}
    <button class:on={held && over === i} aria-pressed={id ? says[id] === 'yes' : undefined} aria-haspopup={opens(i) ? 'dialog' : undefined} style:left="{s.x}px" style:top="{s.y}px" style:width="{at.size}px" onclick={() => press(i)}>{#if id}{@render inside(id)}{#if opens(i)}<i aria-hidden="true"><Icon name="down" /></i>{/if}{:else}<span>More</span>{/if}</button>{/each}
</dialog>

<style>
  dialog { position: fixed; z-index: 60; inset: 0; width: 100%; max-width: none; height: 100%; max-height: none; margin: 0; padding: 0; overflow: hidden; border: 0; background: rgb(0 0 0 / .62); touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; } dialog::backdrop { background: none; }
  button { position: absolute; display: grid; place-items: center; aspect-ratio: 1; padding: 0; overflow: hidden; translate: -50% -50%; border-radius: calc(18px * var(--rs)); background: var(--up); color: var(--ink); font-weight: 600; font-size: 13px; line-height: 1.15; }
  .mid { border-radius: 50%; box-shadow: 0 0 0 2px var(--line); }
  img { grid-area: 1/1; width: 100%; height: 100%; object-fit: cover; pointer-events: none; }
  span { grid-area: 1/1; max-width: 100%; padding: 6px; text-align: center; overflow-wrap: anywhere; hyphens: auto; } .over { place-self: end stretch; padding: 14px 4px 5px; background: linear-gradient(transparent, rgb(0 0 0 / .8) 45%); color: #fff; font-size: 12px; } .mid .over { padding-bottom: 14px; }
  [aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent); } .on, button:focus-visible { z-index: 1; box-shadow: 0 0 0 4px var(--accent); scale: 1.08; } .held button:focus-visible:not(.on) { box-shadow: none; scale: none; }
  i { position: absolute; top: 4px; right: 4px; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; background: rgb(0 0 0 / .6); color: #fff; } i :global(svg) { width: 14px; height: 14px; }
  .over1 { position: absolute; margin: 0; padding: 6px 14px; translate: -50% -100%; border-radius: 20px; background: var(--ink); color: var(--bg); font-weight: 700; white-space: nowrap; }
  @media (min-width: 1080px) { button, .over { font-size: 15px; } }
</style>
