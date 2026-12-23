<script lang="ts">
  import { onDestroy } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { did } from './lib/collections.svelte'
  import { num, time } from './lib/format'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** The scenes of a collection as rows, to put in another order: dragged by the handle, moved with the arrow keys on it, or given a number. */
  type Card = Schemas['Card']
  let { collection, items, total, put, hold, done }: { collection: number; items: Card[]; total: number; /** Shows them in this order */ put: (l: Card[]) => void; /** The order here is newer than what the server has: nothing else may take its place */ hold: () => void; /** After it was saved, or wasn't */ done: () => void } = $props()
  let dragging = $state(0), wrong = $state(''), list = $state<HTMLElement>(), from = 0, y = 0, frame = 0
  const at = (id: number) => items.findIndex(s => s.id === id)
  function place(id: number, to: number) { const i = at(id); if (to < 0 || to >= items.length || to === i) return false; const l = [...items]; l.splice(to, 0, ...l.splice(i, 1)); put(l); return true }
  // One at a time, in the order they were made: a later one counts on the one before it.
  let last: Promise<unknown> = Promise.resolve(), waiting = 0
  const save = (id: number, to: number) => { wrong = ''; waiting++; hold(); last = last.then(async () => {
    try { const r = await api.post<Schemas['CollectionChanged']>(`/collections/${collection}/move`, { scene: id, to: to + 1 }); if (r.run) did(r.run, `Moved to ${num(to + 1)}`) } catch (e) { wrong = (e as Error).message }
    if (!--waiting && !dragging) done()
  }) }
  // The row moves while it is dragged, which would lose a pointer captured by its handle, so the window follows it.
  function grab(e: PointerEvent, id: number) { if (e.button) return; e.preventDefault(); hold(); dragging = id; from = at(id); y = e.clientY; addEventListener('pointermove', drag); addEventListener('pointerup', drop); addEventListener('pointercancel', drop); frame = requestAnimationFrame(creep) }
  function drag(e: PointerEvent) { y = e.clientY; follow() }
  function follow() {
    if (!dragging || !list) return
    const rows = [...list.children], to = rows.findIndex(r => { const b = r.getBoundingClientRect(); return y >= b.top && y < b.bottom })
    if (to >= 0) place(dragging, to)
  }
  /** Near an edge of the screen the page moves along. */
  function creep() { const up = 110 - y, down = y - (innerHeight - 110); if (up > 0 || down > 0) { scrollBy(0, up > 0 ? -Math.min(16, up / 4) : Math.min(16, down / 4)); follow() } frame = requestAnimationFrame(creep) }
  function drop() { removeEventListener('pointermove', drag); removeEventListener('pointerup', drop); removeEventListener('pointercancel', drop); cancelAnimationFrame(frame); const id = dragging; dragging = 0; if (!id) return; if (at(id) !== from) save(id, at(id)); else if (!waiting) done() }
  onDestroy(drop)
  function arrow(e: KeyboardEvent, id: number) {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!d) return
    e.preventDefault(); e.stopPropagation()
    if (place(id, at(id) + d)) { save(id, at(id)); requestAnimationFrame(() => list?.querySelector<HTMLElement>(`[data-row="${id}"] .grip`)?.focus()) }
  }
  function number(e: Event & { currentTarget: HTMLInputElement }, id: number) {
    const n = Math.round(+e.currentTarget.value), to = Math.min(Math.max(n, 1), total) - 1
    if (!n || to === at(id)) { e.currentTarget.value = String(at(id) + 1); return }
    // Further down than what is loaded, it goes out of sight until those are.
    if (!place(id, to)) put(items.filter(s => s.id !== id))
    save(id, to)
  }
</script>
<p class="hint2">Drag a scene by its handle, or type the number it should have.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<ol bind:this={list}>
  {#each items as s, i (s.id)}<li data-row={s.id} class:lifted={dragging === s.id}>
    <button class="grip" aria-label="Move {s.title}" title="Drag to change the order" onpointerdown={e => grab(e, s.id)} onkeydown={e => arrow(e, s.id)}><Icon name="grip" /></button>
    <input type="number" inputmode="numeric" min="1" max={total} aria-label="Number of {s.title}" value={i + 1} onchange={e => number(e, s.id)} />
    <span class="pic">{#if s.cover}<Picture hash={s.cover} sizes="96px" />{/if}</span>
    <span class="t"><b>{s.title}</b><small>{time(s.duration)}</small></span></li>{/each}
</ol>
<style>
  ol { list-style: none; margin: 10px 0 0; padding: 0; display: grid; gap: 4px; max-width: 760px; }
  li { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 4px 10px; border-radius: calc(12px * var(--rs)); }
  li.lifted { background: var(--up); }
  .grip { margin: 0; width: 40px; height: 52px; }
  input { flex: none; width: 60px; height: 44px; padding: 0; border: 0; border-radius: calc(10px * var(--rs)); background: var(--up); color: inherit; font: inherit; text-align: center; font-variant-numeric: tabular-nums; appearance: textfield; }
  input::-webkit-inner-spin-button { display: none; }
  .lifted input { background: var(--bg); }
  .pic { flex: none; width: 88px; aspect-ratio: 16 / 9; border-radius: calc(8px * var(--rs)); overflow: hidden; background: var(--up); }
  .pic :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .t { flex: 1; min-width: 0; display: grid; }
  .t b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .t small { color: var(--dim); }
  @media (max-width: 760px) { li { gap: 8px; padding: 4px 0; } .pic { width: 72px; } input { width: 52px; } }
</style>
