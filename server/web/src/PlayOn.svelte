<script lang="ts">
  import { ask, warm } from './lib/pages'
  import type { Schemas } from './lib/api'
  import { num } from './lib/format'
  import Picture from './Picture.svelte'
  /** At the end of a part: the next one starts by itself in a moment, unless it is stopped. */
  let { k, into, stop }: { k: Schemas['In']; /** The player, so that it also shows in full screen */ into: HTMLElement; stop: () => void } = $props()
  let left = $state(8), next = $state<Schemas['Scene'] | null>(null)
  const to = $derived(`#/scene/${k.next}/0/play`)
  // In the place of this page: going back leads to where one came from, not through every part.
  const go = () => location.replace(to)
  $effect(() => { warm(to); ask<Schemas['Scene']>('/scenes/' + k.next).then(s => (next = s)).catch(() => {}) })
  $effect(() => { const t = setInterval(() => { if (document.visibilityState === 'hidden' || document.querySelector('dialog[open]')) return; left--; if (left <= 0) { clearInterval(t); go() } }, 1000); return () => clearInterval(t) })
  const move = (e: HTMLElement) => { into.append(e); e.querySelector<HTMLElement>('.now')?.focus({ preventScroll: true }); return { destroy() { e.remove() } } }
</script>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="on2" use:move onclick={e => e.stopPropagation()}>
  <section aria-label="Next part">
    {#if next?.cover}<span class="pic"><Picture hash={next.cover} sizes="160px" /></span>{/if}
    <span class="t"><small>{k.name} · {num(k.part + 1)} of {num(k.of)}</small><b>{next?.title ?? 'The next part'}</b><small>Starts in {left} s</small></span>
    <span class="b"><button class="do main now" onclick={go}>Play now</button><button class="do" onclick={stop}>Stop</button></span>
  </section>
</div>
<style>
  .on2 { position: absolute; inset: 0; z-index: 6; display: grid; place-items: center; padding: 12px; background: #000b; color: #fff; }
  :global(.player:has(.on2) .big) { visibility: hidden; }
  section { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 12px 18px; max-width: 620px; }
  .pic { width: 150px; aspect-ratio: 16 / 9; border-radius: calc(10px * var(--rs)); overflow: hidden; background: #222; }
  .pic :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .t { display: grid; gap: 2px; min-width: 0; max-width: 300px; }
  .t b { font-size: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .t small { color: #ccc; font-variant-numeric: tabular-nums; }
  .b { display: flex; gap: 8px; }
  @media (max-width: 760px) { .pic { display: none; } }
</style>
