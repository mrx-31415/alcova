<script lang="ts">
  import { untrack } from 'svelte'
  import { Tween } from 'svelte/motion'
  import { cubicOut } from 'svelte/easing'
  import { num } from './lib/format'
  import { burst, confetti, middle } from './lib/juice'
  import { filled, PLACED, placed, slots, type World } from './lib/matchups'
  import type { Kind } from './lib/versus'
  import Picture from './Picture.svelte'
  /** How far the ladder is, a slot for each of the best known ones. A slot fills with every pick, and is full when its one has a place. */
  let { world, counts, kind, everyone, asked, streak, ended, tells, climb }: { world: World; /** Picks of each */ counts: Map<number, number>; kind: Kind; /** Count all of them instead */ everyone: boolean; asked: number[]; streak: number; ended: number; tells: { name: string; text: string } | null; climb: (id: number) => void } = $props()
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches, many = $derived({ performer: 'performers', studio: 'studios', tag: 'tags' }[kind])
  const all = $derived(slots(world)), now = $derived({ ...world, picks: counts }), of = $derived(everyone ? placed(now) / (world.all.length || 1) : filled(now, all)), full = $derived(all.filter(o => (counts.get(o.id) ?? 0) >= PLACED).length)
  const shown = Tween.of(() => of * 100, { duration: still ? 0 : 700, easing: cubicOut })
  let glow = $state.raw(new Set<number>()), look = $state<{ id: number; x: number; y: number }>(), badge = $state<HTMLElement>(), before = new Map<number, number>(), had: World | undefined, off = 0
  const looked = $derived(look && world.by.get(look.id)), rung = $derived(look ? world.ladder.indexOf(look.id) + 1 : 0)
  // Those that got a pick light up when the sparks are there, and burst when that gives them a place.
  $effect(() => { const c = counts, w = world; untrack(() => {
    const up = had === w ? [...c].filter(([id, n]) => n > (before.get(id) ?? 0)).map(([id]) => id) : []; had = w; const was = before; before = c
    if (!up.length || up.length > 2) return
    clearTimeout(off); off = window.setTimeout(() => { glow = new Set(up); for (const id of up) if ((was.get(id) ?? 0) < PLACED && c.get(id)! >= PLACED) burst(middle(document.querySelector(`[data-slot="${id}"]`))); off = window.setTimeout(() => (glow = new Set()), 700) }, still ? 0 : 480)
  }) })
  $effect(() => () => clearTimeout(off))
  const BIG = [5, 10, 25, 50, 100, 200, 500], heat = $derived(streak >= 25 ? 'hot3' : streak >= 10 ? 'hot2' : streak >= 5 ? 'hot1' : '')
  $effect(() => { if (BIG.includes(streak)) untrack(() => confetti(middle(badge), 34, 130)) })
  /** Who a slot stands for: with a mouse by pointing at it, with a finger by pressing. */
  const point = (box: HTMLElement) => {
    const at = (e: Event) => { const s = (e.target as Element).closest<HTMLElement>('[data-slot]'); if (!s) return; const b = box.getBoundingClientRect(), c = s.getBoundingClientRect(); look = { id: +s.dataset.slot!, x: Math.min(Math.max(c.left - b.left + c.width / 2, 96), Math.max(b.width - 96, 96)), y: c.bottom - b.top + 6 } }
    const over = (e: PointerEvent) => { if (e.pointerType === 'mouse') at(e) }, out = (e: PointerEvent) => { if (e.pointerType === 'mouse') look = undefined }, press = (e: Event) => { const id = look?.id; if (matchMedia('(hover: hover)').matches) { const s = (e.target as Element).closest<HTMLElement>('[data-slot]'); if (s) climb(+s.dataset.slot!) } else { at(e); if (look?.id === id) look = undefined } }
    box.addEventListener('pointerover', over); box.addEventListener('pointerleave', out); box.addEventListener('click', press)
    return () => { box.removeEventListener('pointerover', over); box.removeEventListener('pointerleave', out); box.removeEventListener('click', press) }
  }
</script>

<section class="vsfill" class:vstold={!!tells} class:vslit={glow.size > 0} aria-label="How far you are">
  <div class="vstop"><strong class="vspct">{shown.current.toFixed(1)}%</strong><span class="vsof">{everyone ? `of all ${num(world.all.length)} ${many} placed` : `of top ${num(all.length)} placed`}</span>
    <span class="vsrow" bind:this={badge}>{#key streak}{#if streak > 1}<b class="vsstreak {heat}" class:vsbig={BIG.includes(streak)}>{BIG.includes(streak) ? `${streak} in a row!` : `×${streak}`}</b>{:else if !streak && ended > 2}<b class="vsstreak vsover">Row ended at {ended}</b>{/if}{/key}</span></div>
  {#if everyone}<div class="vsmeter"><span style:width="{of * 100}%"></span></div>
  {:else}<div class="vsslots" role="img" aria-label="{full} of {all.length} have a place" style:--wide={Math.min(10, all.length)} style:--mid={Math.min(20, all.length)} style:--long={Math.min(50, all.length)} {@attach point}>
    {#each all as o (o.id)}{@const n = Math.min(PLACED, counts.get(o.id) ?? 0)}<span data-slot={o.id} class:vsfull={n >= PLACED} class:vsnowin={asked.includes(o.id)} class:vsflash={glow.has(o.id)}><i style:height="{(n / PLACED) * 100}%"></i></span>{/each}
    {#if look && looked}<div class="vscard" style:left="{look.x}px" style:top="{look.y}px"><span class="vsface">{#if looked.picture}<Picture hash={looked.picture} sizes="40px" />{/if}</span><span><b>{looked.name}</b><small>{rung ? `#${rung} · ` : ''}{Math.min(PLACED, counts.get(look.id) ?? 0)} of {PLACED} picks to a place</small></span></div>{/if}
  </div>{/if}
  <p class="vstell" role="status">{#if tells}{#key tells}<span><b>{tells.name}</b>{` ${tells.text}`}</span>{/key}{:else}<span class="vshow">{everyone ? `${num(placed(now))} ${placed(now) === 1 ? 'has' : 'have'} ${PLACED} picks or more` : 'Every pick fills two slots a little'}</span>{/if}</p>
</section>

<style>
  .vsfill { display: grid; flex: none; gap: 8px; min-width: 0; padding: 12px 14px; border-radius: calc(18px * var(--rs)); background: var(--pane); transition: box-shadow .4s; } .vslit { box-shadow: 0 0 0 1px var(--good), 0 0 26px color-mix(in srgb, var(--good) 35%, transparent); }
  .vstop { display: flex; align-items: center; gap: 8px; min-height: 32px; } .vspct { font-size: 28px; font-weight: 780; line-height: 1.1; font-variant-numeric: tabular-nums; } .vsof { min-width: 0; color: var(--dim); font-size: 13px; line-height: 1.2; } .vsrow { flex: none; margin-left: auto; }
  .vsslots { position: relative; display: grid; grid-template-columns: repeat(var(--wide), minmax(0, 1fr)); gap: 3px; } [data-slot] { position: relative; height: 13px; overflow: hidden; border-radius: 3px; background: color-mix(in srgb, var(--ink) 9%, transparent); cursor: pointer; } [data-slot] i { position: absolute; inset: auto 0 0; background: color-mix(in srgb, var(--good) 55%, transparent); transition: height .5s cubic-bezier(.2,.8,.2,1) .45s; }
  .vsfull i { background: var(--good); } .vsfull { box-shadow: 0 0 6px color-mix(in srgb, var(--good) 60%, transparent); } .vsnowin { box-shadow: 0 0 0 2px var(--accent); } .vsflash { z-index: 1; animation: vsflash .65s ease-out; }
  @keyframes vsflash { 30% { transform: scale(1.8); filter: brightness(1.7); box-shadow: 0 0 14px 3px var(--good); } }
  .vsmeter { height: 14px; overflow: hidden; border-radius: 7px; background: color-mix(in srgb, var(--ink) 9%, transparent); } .vsmeter span { display: block; height: 100%; min-width: 3px; border-radius: 7px; background: var(--good); box-shadow: 0 0 10px var(--good); transition: width .7s cubic-bezier(.2,.8,.2,1); }
  .vscard { position: absolute; z-index: 20; display: flex; align-items: center; gap: 8px; width: 192px; padding: 6px; border-radius: 10px; background: var(--up); box-shadow: 0 8px 24px #0008; transform: translateX(-50%); pointer-events: none; } .vscard > span:last-child { min-width: 0; } .vscard b { display: block; overflow: hidden; font-size: 14px; text-overflow: ellipsis; white-space: nowrap; } .vscard small { display: block; color: var(--dim); font-size: 12px; line-height: 1.25; } .vsface { position: relative; flex: none; width: 34px; height: 44px; overflow: hidden; border-radius: 6px; background: var(--bg2); } .vsface :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: 50% 15%; }
  .vstell { min-height: 36px; margin: 0; font-size: 14px; line-height: 18px; } .vstell span { display: block; animation: vsin .35s cubic-bezier(.2,1.4,.4,1); } .vstell b { color: var(--accent); } .vstell .vshow { color: var(--dim); font-size: 13px; animation: none; } @keyframes vsin { from { opacity: 0; transform: translateY(8px); } }
  .vsstreak { display: inline-block; padding: 2px 10px; border-radius: 99px; background: color-mix(in srgb, var(--accent3) 20%, transparent); color: var(--accent3); font-size: 13px; font-weight: 780; white-space: nowrap; font-variant-numeric: tabular-nums; animation: vsbump .42s cubic-bezier(.2,1.8,.4,1); }
  .hot1 { background: #ff8c2e40; box-shadow: 0 0 10px #ff8c2e70; } .hot2 { background: linear-gradient(90deg, #ff5a36, #ff9a3d); color: #1a0d06; box-shadow: 0 0 14px #ff5a36b0; } .hot3 { background: linear-gradient(90deg, #7a4cf0, #d92fb4, #7a4cf0) 0 / 200% 100%; color: #fff; box-shadow: 0 0 18px #ad5cffcc; animation: vsbump .42s cubic-bezier(.2,1.8,.4,1), vsshine 1.6s linear infinite; } .vsbig { animation: vsbigger .9s cubic-bezier(.2,1.6,.4,1); }
  .vsover { background: none; color: var(--dim); box-shadow: none; animation: vsgone 2.4s ease-in forwards; } @keyframes vsbump { 0% { transform: scale(.8); } 50% { transform: scale(1.25); } } @keyframes vsbigger { 0% { transform: scale(.5) rotate(-6deg); } 40% { transform: scale(1.45) rotate(4deg); } 70% { transform: scale(.95) rotate(-2deg); } } @keyframes vsshine { to { background-position: -200% 0; } } @keyframes vsgone { 60% { opacity: .8; } to { opacity: 0; } }
  :global([data-sfw][data-words]) :is(.vscard b, .vstell b) { filter: blur(.5em); }
  @media (max-width: 1079px) { .vsfill { gap: 6px; padding: 8px 10px; } .vspct { font-size: 20px; } .vsslots { grid-template-columns: repeat(var(--long), minmax(0, 1fr)); gap: 2px; } [data-slot] { height: 9px; border-radius: 2px; } .vsmeter { height: 10px; } .vstop { grid-area: 1 / 1; min-height: 26px; } .vstold .vsof { visibility: hidden; } .vstell { grid-area: 1 / 1; align-self: center; min-height: 0; margin: 0 64px 0 72px; pointer-events: none; } .vstell span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; } .vstell .vshow { display: none; } .vsnowin { box-shadow: 0 0 0 1.5px var(--accent); } }
  /* A low window: flatter, so that the ladder below it keeps its rows. */
  @media (min-width: 1080px) and (max-height: 960px) { .vsfill { gap: 6px; padding: 8px 12px; } .vspct { font-size: 22px; } .vstop { grid-area: 1 / 1; } .vsslots { grid-template-columns: repeat(var(--mid), minmax(0, 1fr)); gap: 2px; } [data-slot] { height: 11px; border-radius: 2px; } .vstold .vsof { visibility: hidden; } .vstell { grid-area: 1 / 1; align-self: center; min-height: 0; margin: 0 62px 0 80px; font-size: 13px; line-height: 15px; pointer-events: none; } .vstell .vshow { display: none; } .vsnowin { box-shadow: 0 0 0 1.5px var(--accent); } }
  @media (prefers-reduced-motion: reduce) { .vsfill *, .vsfill { animation: none !important; transition: none !important; } }
</style>
