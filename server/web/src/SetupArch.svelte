<script lang="ts">
  import Icon from './Icon.svelte'
  import { bytes } from './lib/format'
  /** The arch beside the guided setup: what the choices on the left do. Nothing in it has to be read or pressed. */
  let { shows, big = '', small = '', room = null }: { shows: 'wall' | 'room' | 'library'; /** Over the wall */ big?: string; small?: string; room?: { made: number; free: number; size: number } | null } = $props()
  const covers = Object.entries(import.meta.glob<string>('./covers/*.webp', { eager: true, query: '?url', import: 'default' })).filter(([f]) => !f.includes('concert')).map(([, url]) => url)
  // Spread out by name, so those that look alike aren't together. Each column goes round, so it holds everything twice.
  const spread = covers.map((_, i) => covers[(i * 11) % covers.length])
  const narrow = matchMedia('(max-width:900px)').matches, columns = narrow ? 4 : 3, each = Math.floor(covers.length / columns)
  const wall = Array.from({ length: columns }, (_, c) => { const own = spread.slice(c * each, (c + 1) * each); return [...own, ...own] })
  // How full the disk is, and what Alcova adds on top. Even a little is worth a line.
  const HIGH = narrow ? 46 : 62
  const used = $derived(room ? (1 - room.free / room.size) * HIGH : 0), added = $derived(room ? Math.min(HIGH - used, Math.max(room.made ? 1.2 : 0, (room.made / room.size) * HIGH)) : 0)
</script>
<div class="arch" aria-hidden="true">
  {#if shows === 'wall'}
    <div class="wall">{#each wall as column, c (c)}<div>{#each column as url, i (i)}<i style="background-image:url({url})"></i>{/each}</div>{/each}</div><div class="veil"></div>
    {#if big || small}<div class="cap">{#if big}<b>{big}</b>{/if}{small}</div>{/if}
  {:else if shows === 'room' && room}
    <div class="fill" style="height:{used}%"></div><div class="fill own" style="bottom:{used}%;height:{added}%"></div>
    <div class="says"><span>About</span><b>{bytes(room.made)}</b><span>of {bytes(room.free)} free</span></div>
    <div class="means"><span><i class="own"></i>Alcova's files</span><span><i></i>In use already</span></div>
  {:else if shows === 'library'}
    <div class="mini"><div class="bar1"><i></i><i></i><i></i><Icon name="search" /></div><div class="cards">{#each spread.slice(3, 9) as url (url)}<div><i style="background-image:url({url})"></i><b></b><small></small></div>{/each}</div></div>
  {/if}
</div>
<style>
  .arch { position: relative; width: min(100%, 470px, 58dvh); aspect-ratio: 3/4.1; border-radius: 999px 999px 26px 26px; overflow: hidden; background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line), 0 40px 90px #0005; isolation: isolate; }
  .arch::after { content: ''; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 0 0 1px var(--line); z-index: 9; }
  .wall { position: absolute; inset: -10% -14%; rotate: -7deg; display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
  .wall > div { display: grid; gap: 10px; align-content: start; will-change: transform; animation: drift 70s linear infinite; }
  .wall > div:nth-child(2) { animation-duration: 88s; animation-direction: reverse; }
  .wall i { aspect-ratio: 16/10; border-radius: 10px; background: var(--up) center/cover; }
  @keyframes drift { to { transform: translateY(calc(-50% - 5px)); } }
  .veil { position: absolute; inset: 0; background: linear-gradient(#0002 30%, color-mix(in srgb, var(--bg2) 92%, transparent)); }
  .cap { position: absolute; inset: auto 0 0; padding: 0 34px 30px; text-align: center; font-weight: 600; text-wrap: balance; }
  .cap b, .says b { display: block; font-stretch: var(--tight); font-weight: 800; font-size: 34px; line-height: 1.1; font-variant-numeric: tabular-nums; }
  .fill { position: absolute; inset: auto 0 0; background: color-mix(in srgb, var(--accent) 30%, var(--bg2)); transition: height .7s cubic-bezier(.2, .8, .2, 1); }
  .fill.own, .means .own { background: var(--accent); }
  .says { position: absolute; top: 25%; left: 0; right: 0; text-align: center; color: var(--dim); }
  .says b { font-size: 60px; line-height: 1; color: var(--ink); }
  .means { position: absolute; bottom: 40px; left: 0; right: 0; display: grid; justify-content: center; gap: 4px; font-size: 14px; font-weight: 600; }
  .means span { display: flex; align-items: center; gap: 8px; padding: 4px 12px; border-radius: 14px; background: var(--bg2); }
  .means i { width: 11px; height: 11px; border-radius: 3px; background: color-mix(in srgb, var(--accent) 30%, var(--bg2)); }
  .mini { position: absolute; inset: 0; padding: 31% 26px 0; background: var(--bg); }
  .bar1 { display: flex; align-items: center; gap: 8px; height: 38px; padding: 0 12px 0 14px; margin-bottom: 16px; border-radius: calc(19px * var(--rs)); background: var(--bg2); box-shadow: inset 0 0 0 1px var(--line); }
  .bar1 i { width: 34px; height: 9px; border-radius: 5px; background: var(--up); } .bar1 i:first-child { background: var(--accent); }
  .bar1 :global(svg) { width: 18px; height: 18px; margin-left: auto; color: var(--dim); }
  .cards { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .cards > div { border-radius: var(--r); overflow: hidden; background: var(--bg2); padding-bottom: 12px; }
  .cards i { display: block; aspect-ratio: 16/10; background: var(--up) center/cover; margin-bottom: 10px; }
  .cards b, .cards small { display: block; height: 8px; margin: 0 10px; border-radius: 4px; background: var(--ink); width: 70%; opacity: .8; } .cards small { margin-top: 7px; width: 40%; background: var(--accent); opacity: 1; }
  @media (max-width: 900px) {
    .arch { width: 100%; max-width: 560px; height: 212px; aspect-ratio: auto; margin: auto; border-radius: 212px 212px 20px 20px; box-shadow: none; }
    .wall { inset: -30% -5%; grid-template-columns: repeat(4, 1fr); }
    .cap { padding-bottom: 14px; } .cap b { font-size: 26px; }
    .says { top: 20%; } .says b { font-size: 42px; } .means { bottom: 12px; grid-auto-flow: column; gap: 6px; font-size: 13px; } .means span { padding: 3px 8px; }
    .mini { padding: 26px 24% 0; } .cards { gap: 8px; }
  }
  @media (prefers-reduced-motion: reduce) { .wall > div { animation: none; } .fill { transition: none; } }
</style>
