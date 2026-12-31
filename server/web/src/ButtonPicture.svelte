<script lang="ts">
  import { picture, spanned, type Pack, type View } from './lib/answering'
  import { time } from './lib/format'
  import Icon from './Icon.svelte'
  /** Chooses the part of a picture that shows on a button. The frame keeps the shape of the buttons, so what is in it is what shows. */
  type Face = NonNullable<Pack['pictures']>[number]
  let { view, to, more, now, has, give, close }: { view: View; /** The buttons it is probably for */ to: Pack[]; /** The others, found by name */ more: Pack[]; /** Chosen already */ now?: Pack; /** What a button shows now */ has: (p: Pack) => Face | undefined; give: (p: Pack, face: Face | null) => Promise<void>; close: () => void } = $props()
  let box = $state<HTMLDialogElement>(), pic = $state<HTMLImageElement>(), wide = $state(0), x = $state(.5), y = $state(.5), size = $state(60), typed = $state(''), busy = $state(false), wrong = $state('')
  // svelte-ignore state_referenced_locally
  let one = $state.raw<Pack | undefined>(now)
  $effect(() => { box?.showModal() })
  // What the button has can be cut anew, from the whole picture that it came from.
  let again = $state(false)
  const had = $derived(one && has(one)), from = $derived(again ? had : undefined), whole = $derived(from ? { scene: from.scene, at: from.at } : view), key = $derived(JSON.stringify(from ?? null))
  $effect(() => { void key; wide = 0 })
  /** The frame starts where the button's picture was cut. */
  function start() {
    if (!pic?.naturalWidth) return
    const w = pic.naturalWidth / pic.naturalHeight, p = from?.part
    if (p?.length === 4) { size = Math.min(100, Math.max(15, Math.round(((p[2] - p[0]) / Math.min(1, 4 / 3 / w)) * 100))); x = (p[0] + p[2]) / 2; y = (p[1] + p[3]) / 2 }
    wide = w; move(x, y)
  }
  const part = $derived(spanned(x, y, size / 100, wide || 16 / 9))
  const q = $derived(typed.trim().toLowerCase()), found = $derived(q ? more.filter(p => p.name.toLowerCase().includes(q)).slice(0, 12) : []), shown = $derived(one && !to.includes(one) && !found.includes(one) ? [one, ...to] : to)
  /** Keeps the middle where the frame can be, so that it doesn't stick at the edge. */
  function move(nx: number, ny: number) { const [l, t, r, b] = spanned(nx, ny, size / 100, wide || 16 / 9); x = (l + r) / 2; y = (t + b) / 2 }
  function drag(e: PointerEvent & { currentTarget: HTMLElement }) {
    if (e.button || !wide) return
    const el = e.currentTarget, r = el.getBoundingClientRect(), at = (v: PointerEvent) => [(v.clientX - r.left) / r.width, (v.clientY - r.top) / r.height] as const
    // Taken by the frame it moves along. Elsewhere the frame comes there first.
    const [px, py] = at(e), inside = px >= part[0] && px <= part[2] && py >= part[1] && py <= part[3]
    if (!inside) move(px, py)
    const dx = inside ? x - px : 0, dy = inside ? y - py : 0
    try { el.setPointerCapture(e.pointerId) } catch { /* It still works while the pointer stays on the picture. */ }
    const on = (v: PointerEvent) => { if (v.pointerId === e.pointerId) { const [mx, my] = at(v); move(mx + dx, my + dy) } }
    const off = () => { el.removeEventListener('pointermove', on); el.removeEventListener('pointerup', off); el.removeEventListener('pointercancel', off) }
    el.addEventListener('pointermove', on); el.addEventListener('pointerup', off); el.addEventListener('pointercancel', off)
  }
  const STEP = .02
  async function run(face: Face | null) {
    if (!one) { wrong = 'Choose a button first'; return }
    busy = true; wrong = ''
    try { await give(one, face); close() } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
</script>

<dialog id="edit" class="bpic" bind:this={box} onkeydown={e => e.stopPropagation()} oncancel={e => { e.preventDefault(); if (!busy) close() }} aria-label="Picture for a button">
  <div class="ehead"><h2>Picture for a button</h2><button class="ex" aria-label="Close" disabled={busy} onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="frame1" onpointerdown={drag}>{#key key}<img bind:this={pic} src={picture(whole)} alt="The scene at {time(whole.at)}" draggable="false" onload={start} />{/key}
      {#if wide}<i style:left="{part[0] * 100}%" style:top="{part[1] * 100}%" style:width="{(part[2] - part[0]) * 100}%" style:height="{(part[3] - part[1]) * 100}%"></i>{/if}</div>
    <div class="moves1"><label><span>Size</span><input type="range" min="15" max="100" step="1" bind:value={size} oninput={() => move(x, y)} /></label>
      <div role="group" aria-label="Move the frame">{#each [['Left', -STEP, 0, 'left'], ['Up', 0, -STEP, 'up'], ['Down', 0, STEP, 'down'], ['Right', STEP, 0, 'right']] as const as [name, dx, dy, way] (name)}<button class={way} type="button" aria-label={name} onclick={() => move(x + dx, y + dy)}><Icon name="down" /></button>{/each}</div></div>
    <h3 id="bpic1">On the button</h3>
    <div class="for1" role="group" aria-labelledby="bpic1">{#each shown as p (p)}<button type="button" aria-pressed={one === p} onclick={() => { one = p; wrong = '' }}>{p.name}</button>{/each}{#each found as p (p)}{#if !shown.includes(p)}<button type="button" aria-pressed={one === p} onclick={() => { one = p; wrong = '' }}>{p.name}</button>{/if}{/each}</div>
    {#if more.length}<input class="find1" type="text" bind:value={typed} aria-label="Find another button" placeholder="Another one, by name" autocomplete="off" maxlength="100" />{/if}
    {#if had}<h3 id="bpic2" class="from1">Cut from</h3>
      <div class="for1" role="group" aria-labelledby="bpic2"><button type="button" aria-pressed={!again} onclick={() => (again = false)}>This picture</button><button type="button" aria-pressed={again} onclick={() => (again = true)}>The one it has</button></div>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><button class="do" type="button" disabled={busy || !one} onclick={() => run(null)}>Automatic</button><button class="do main" disabled={busy || !wide || !one} onclick={() => run({ scene: whole.scene, at: whole.at, part })}>Use this part</button></div>
</dialog>

<style>
  .frame1 { position: relative; width: fit-content; max-width: 100%; margin: 0 auto; overflow: hidden; border-radius: calc(12px * var(--rs)); background: #000; cursor: move; touch-action: none; user-select: none; }
  .frame1 img { display: block; max-width: 100%; max-height: 44dvh; min-height: 60px; } .frame1 i { position: absolute; box-shadow: 0 0 0 2px #fff, 0 0 0 4px #000, 0 0 0 2000px rgb(0 0 0 / .55); pointer-events: none; }
  .moves1 { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; margin: 12px 0; } .moves1 label { display: flex; flex: 1 1 200px; align-items: center; gap: 12px; } .moves1 input { flex: 1; min-width: 0; min-height: 44px; accent-color: var(--accent); }
  .moves1 div { display: flex; gap: 6px; } .moves1 button { display: grid; place-items: center; width: 44px; height: 44px; border-radius: calc(12px * var(--rs)); background: var(--up); } .left :global(svg) { rotate: 90deg; } .up :global(svg) { rotate: 180deg; } .right :global(svg) { rotate: -90deg; }
  h3 { margin: 0 0 8px; color: var(--dim); font-weight: 600; font-size: 14px; } .from1 { margin-top: 12px; }
  .for1 { display: flex; flex-wrap: wrap; gap: 8px; } .for1 button { min-height: 44px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--up); } .for1 [aria-pressed=true] { background: var(--accent); color: var(--on); font-weight: 600; }
  .find1 { width: 100%; min-height: 44px; margin-top: 8px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
  .do:disabled { opacity: .45; }
</style>
