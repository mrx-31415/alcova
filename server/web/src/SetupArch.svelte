<script lang="ts">
  import Icon from './Icon.svelte'
  import { bytes } from './lib/format'
  import type { Then } from './lib/stash'
  /** The arch beside the guided setup: what the choices on the left do. Nothing in it has to be read or pressed. */
  let { shows, big = '', small = '', room = null }: { shows: 'wall' | 'room' | 'library' | 'link' | Then; /** Over the wall */ big?: string; small?: string; room?: { made: number; free: number; size: number } | null } = $props()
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
  {:else if shows !== 'library'}
    <div class="two"><div class="side1 stash1"><span><Icon name="collection" /></span>Stash</div><div class="side1 own1"><span><svg viewBox="0 0 24 24"><path fill="currentColor" fill-rule="evenodd" d="M4 22V11a8 8 0 0 1 16 0v11zM8.5 15.5v-4a3.5 3.5 0 0 1 7 0v4zm0 6.5v-4h7v4z" /></svg></span>Alcova</div>
      {#key shows}<div class="lane" class:once={shows === 'move'} class:left1={shows === 'both'}>{#each [3, 8, 5] as i (i)}<i style="background-image:url({spread[i]})"></i>{/each}</div>
        {#if shows === 'both'}<div class="lane back1">{#each [12, 6, 9] as i (i)}<i style="background-image:url({spread[i]})"></i>{/each}</div>{/if}{/key}</div>
  {:else}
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
  .side1 { position: absolute; left: 50%; translate: -50% 0; display: grid; justify-items: center; gap: 8px; font-weight: 680; font-size: 15px; } .stash1 { top: 18%; } .own1 { top: 65%; }
  .side1 span { width: 104px; height: 104px; display: grid; place-items: center; border-radius: 22px; background: var(--up); } .own1 span { border-radius: 52px 52px 18px 18px; background: var(--accent); color: var(--on); } .side1 span :global(svg) { width: 42px; height: 42px; color: inherit; filter: none; }
  .lane { position: absolute; top: 43.5%; left: 50%; height: 19%; width: 2px; background: var(--line); } .lane.left1 { left: 45%; } .lane.back1 { left: 55%; }
  .lane i { position: absolute; left: -17px; width: 36px; height: 23px; border-radius: 5px; background: var(--up) center/cover; animation: down 2.1s cubic-bezier(.5, 0, .5, 1) infinite; } .lane i:nth-child(2) { animation-delay: .7s; } .lane i:nth-child(3) { animation-delay: 1.4s; }
  .lane.back1 i { animation-name: up; } .lane.once i { animation-iteration-count: 1; animation-fill-mode: both; }
  @keyframes down { 0% { top: 0; opacity: 0; } 20%, 80% { opacity: 1; } 100% { top: calc(100% - 23px); opacity: 0; } } @keyframes up { 0% { top: calc(100% - 23px); opacity: 0; } 20%, 80% { opacity: 1; } 100% { top: 0; opacity: 0; } }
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
    .side1.stash1, .side1.own1 { top: auto; bottom: 22px; font-size: 14px; } .stash1 { left: 30%; } .own1 { left: 70%; } .side1 span { width: 64px; height: 64px; border-radius: 16px; } .own1 span { border-radius: 32px 32px 12px 12px; } .side1 span :global(svg) { width: 28px; height: 28px; }
    .lane, .lane.left1, .lane.back1 { left: 41%; top: auto; bottom: 92px; width: 18%; height: 2px; } .lane.left1 { bottom: 104px; } .lane.back1 { bottom: 74px; } .lane i { top: -9px; left: auto; width: 28px; height: 18px; animation-name: right; } .lane.back1 i { animation-name: left; }
    @keyframes right { 0% { left: 0; opacity: 0; } 20%, 80% { opacity: 1; } 100% { left: calc(100% - 28px); opacity: 0; } } @keyframes left { 0% { left: calc(100% - 28px); opacity: 0; } 20%, 80% { opacity: 1; } 100% { left: 0; opacity: 0; } }
    .mini { padding: 26px 24% 0; } .cards { gap: 8px; }
  }
  @media (prefers-reduced-motion: reduce) { .wall > div, .lane i { animation: none; } .lane i:not(:first-child) { display: none; } .lane i { top: 40%; } .fill { transition: none; } }
</style>
