<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import Intro from './Intro.svelte'
  import { flip } from 'svelte/animate'
  import { colour, marks, mostly, next, on, score, type Row } from './lib/acts'
  import { api, type Schemas } from './lib/api'
  import { time } from './lib/format'
  import { follow } from './lib/jump'
  import type { Player } from './lib/player'
  /** What a plugin saw over the whole video: one line that stays with the video, and more of it wherever the page wants that,
   *  with a row for each thing in its own colour. Going over it shows that place, and letting go goes there. While the plugin looks, it fills in behind a line that carries the frame it is at. */
  let { scene, length, player, frame, exact, seek, skip, again, done = true, on: has = true, live = false, lit = null, rows = $bindable([]), children }: {
    /** Something here can make them */ on?: boolean; /** The page, which gets the line and the rest to put where they belong */ children: Snippet<[Snippet, Snippet]>
    scene: number; length: number; player: Player | null; /** A picture near a time, as a style */ frame?: (t: number) => string; /** Where the frame at a time is */ exact?: (t: number, exact: boolean, near: boolean) => string
    seek: (t: number) => void; /** Hears where the intro ends */ skip: (t: number | null) => void; /** Changes when the plugin stopped looking */ again: number; /** It got to the end then: someone may have stopped it, or it failed */ done?: boolean; /** It is looking right now */ live?: boolean
    /** A stretch to point out */ lit?: { label: string; from: number; to: number } | null; /** What there is, for whoever shows the same things */ rows?: Row[]
  } = $props()
  type Tracks = Schemas['Tracks']
  const EVERY = 1000
  let t = $state.raw<Tracks | null>(null), all = $state(localStorage.lanes === 'on'), choosing = $state(false), at = $state(0), width = $state(0), wide = $state(0), fresh = $state(false)
  const read = async () => {
    if (!has) return
    try {
      const x = await api.get<Tracks>(`/scenes/${untrack(() => scene)}/tracks`)
      // Asked before it ended, answered after.
      if (x.upto != null && watched && !live) return
      t = x
      if (x.upto != null) sweep(x.upto, 1200)
      else if (watched && !live) { watched = false; if (x.rows.length && done) sweep(length, 300 + 2400 * (1 - (edge ?? 0) / length), true); else { cancelAnimationFrame(raf); raf = 0; edge = null } }
      if (x.upto == null) skip(x.skip ?? null)
    } catch { /* the page works without them */ }
  }
  // A graphics card is done in a few seconds, so what comes in is played back: a line goes over the video, and what it
  // passes appears. It holds up nothing: a touch ends it.
  let edge = $state<number | null>(null), watched = false, raf = 0, to = 0, speed = 0, last = false
  function sweep(target: number, ms: number, end = false) {
    if (document.hidden || matchMedia('(prefers-reduced-motion:reduce)').matches) { edge = end ? null : target; return }
    edge ??= 0; to = Math.max(edge, target); speed = (to - edge) / Math.max(200, ms); last = end
    if (raf) return
    let was = performance.now()
    const step = (now: number) => {
      raf = 0
      if (edge == null) return
      edge = Math.min(to, edge + speed * (now - was)); was = now
      if (edge < to) raf = requestAnimationFrame(step)
      else if (last) { edge = null; fresh = true; setTimeout(() => (fresh = false), 1500) }
    }
    raf = requestAnimationFrame(step)
  }
  function settle() { cancelAnimationFrame(raf); raf = 0; if (last) edge = null }
  $effect(() => () => cancelAnimationFrame(raf))
  $effect(() => { if (live) watched = true })
  $effect(() => { void again; void has; untrack(read) })
  $effect(() => { if (!live) return; const i = setInterval(read, EVERY); return () => clearInterval(i) })
  // Those with something to see, in the order they come.
  const some = $derived((t?.rows ?? []).filter(r => r.blocks.length || r.first != null).sort((a, b) => (a.first ?? 1e9) - (b.first ?? 1e9)))
  // What happens makes the line. What is seen beside it, such as clothes, has lanes and names of its own below.
  const every = $derived(some.filter(r => !r.detail)), details = $derived(some.filter(r => r.detail))
  $effect(() => { rows = every })
  const upto = $derived(edge), seen = $derived(edge == null ? every : every.filter(r => (r.blocks[0]?.[0] ?? r.first ?? 0) <= edge!))
  // One line for the whole video, or a lane for each thing in it.
  const lanes = $derived(all), shown = $derived(lanes ? [...seen, ...details] : [])
  const spread = () => { all = !all; localStorage.lanes = all ? 'on' : 'off' }
  const parts = $derived(mostly(every, t?.spacing ?? 0, t?.upto ?? length))
  $effect(() => { player?.acts(parts.map(p => ({ from: p.from, to: p.to, color: every[p.row]?.color ?? '#cdb8ff' }))) })
  $effect(() => { const v = player?.video; if (!v || !seen.length) return; const go = () => (at = v.currentTime); go(); v.addEventListener('timeupdate', go); v.addEventListener('seeking', go); return () => { v.removeEventListener('timeupdate', go); v.removeEventListener('seeking', go) } })
  const name = (r: Row) => r.tag?.name ?? r.label
  const pct = (x: number) => 100 * Math.max(0, Math.min(1, x / (length || 1)))
  const now = $derived.by(() => { const step = t?.spacing ?? 0; return seen.filter(r => on(r, at)).sort((a, b) => score(b, at, step) - score(a, at, step))[0] })
  /** The scores between two times as one shape, so a stretch is a single thing to draw. */
  function shape(r: Row, step: number, from = 0, to = length) {
    let d = '', open = false, x = 0
    r.scores.forEach((s, i) => {
      const a = i * step
      if (a < from - 0.01 || a > to + 0.01 || s < 0) { if (open) d += `L${x} 100Z`; open = false; return }
      x = Math.min(to, a + step); const y = 100 - s; d += open ? `V${y}H${x}` : `M${Math.max(from, a)} 100V${y}H${x}`; open = true
    })
    return open ? d + 'V100Z' : d
  }

  // Going over it. The frame follows; the video goes there when one lets go.
  // On the line that is with the video the frame shows in the video itself, as on the player's own. So it does for a
  // finger on the lanes while the player is in sight: a picture beside the finger would be small and half covered.
  let peek = $state.raw<{ line: boolean; /** The player shows the frame */ there: boolean; t: number; x: number; y: number; below: boolean; row: Row | null } | null>(null), held = $state<number | null>(null), real = $state('')
  let ahead: ReturnType<typeof follow> | null = null
  const drop = () => { if (real) URL.revokeObjectURL(real); real = '' }
  function look(e: PointerEvent, line: boolean) {
    const pad = e.currentTarget as HTMLElement, b = pad.getBoundingClientRect(), x = Math.max(0, Math.min(b.width, e.clientX - b.left)), y = e.clientY
    const i = [...pad.parentElement!.querySelectorAll('.alane')].findIndex(l => { const r = l.getBoundingClientRect(); return y >= r.top - 2 && y <= r.bottom + 2 })
    // Above the finger, unless the bar on top or the player, which stays in sight on a phone, is there.
    const p = player?.box.getBoundingClientRect(), roof = Math.max(76, p && p.top < 40 && p.bottom < y ? p.bottom : 0)
    const was = peek?.t, there = held != null && !!p && (line || e.pointerType !== 'mouse' && p.bottom > 120 && p.top < innerHeight - 120)
    // A finger hides what is below it, so on the line with the video what is there shows above, over the video.
    peek = { line, there, t: (x / b.width) * length, x, y: y - b.top, below: line ? e.pointerType === 'mouse' : y - roof < 205, row: line ? null : shown[i] ?? null }
    if (there) { player?.look(peek.t, was != null && Math.abs(peek.t - was) < 10); return }
    if (!exact) return
    ahead ??= follow(exact, f => { drop(); real = URL.createObjectURL(f) })
    // In small steps the closest frame counts; a sweep takes the quick one.
    ahead.to(Math.round(peek.t * 10) / 10, was != null && Math.abs(peek.t - was) < 10)
  }
  function leave() { peek = null; held = null; ahead?.stop(); drop() }
  function down(e: PointerEvent, line: boolean) { if (e.button || held != null) return; e.preventDefault(); settle(); ahead?.stop(); drop(); held = e.pointerId; (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); look(e, line) }
  const other = (e: PointerEvent) => held != null && held !== e.pointerId
  function up(e: PointerEvent) { if (other(e)) return; if (held != null && peek) { const to = peek.t; at = to; if (player) player.settle(to); else seek(to) } leave() }
  function lost(e: PointerEvent) { if (other(e)) return; if (held != null && peek?.there) player?.settle(null); leave() }
  $effect(() => leave)
  function keys(e: KeyboardEvent) {
    // The middle button of a remote.
    if (e.key === 'Enter' && player) { e.preventDefault(); const v = player.video; if (v.paused) void v.play().catch(() => {}); else v.pause(); return }
    const by = { ArrowLeft: -10, ArrowRight: 10, PageDown: -60, PageUp: 60 }[e.key]
    if (!by) return
    e.preventDefault(); e.stopPropagation(); at = Math.max(0, Math.min(length - 1, at + by)); seek(at) // the next press counts from there, also before the video is there
  }
  const there = $derived.by(() => {
    if (!peek) return []
    const step = t?.spacing ?? 0, p = peek
    return [...seen, ...details].filter(r => r === p.row || on(r, p.t)).map(r => ({ r, s: score(r, p.t, step), on: on(r, p.t) })).filter(x => x.on || x.s >= 0).sort((a, b) => +(b.r === p.row) - +(a.r === p.row) || b.s - a.s).slice(0, 3)
  })
  const film = $derived(frame ? Math.max(3, Math.floor(wide / 64)) : 0)

</script>
{#snippet pad(line: boolean)}
  {@const w = line ? wide : width}{@const p = peek && (peek.line === line || (line && peek.there)) ? peek : null}{@const x = p ? (p.line === line ? p.x : (w * pct(p.t)) / 100) : 0}{@const below = !!p?.below && p.line === line}
  {#if upto == null}<i class="tnow" style="transform:translateX({(w * pct(at)) / 100}px)"></i>
  {:else}<div class="tscan" style="transform:translateX({(w * pct(upto)) / 100}px)">{#if frame && line}<span class="pic" style="{frame(upto)};translate:{-pct(upto)}% 0"></span>{/if}</div>{/if}
  {#if p}<i class="tcross" style="transform:translateX({x}px)"></i>
    <!-- With the frame in the player what is there shows over it, away from the finger. -->
    {#if line || !p.there}<div class="tpeek" class:below aria-hidden="true" style="left:{Math.max(92, Math.min(w - 92, x))}px;top:{line && !below ? -24 : p.y + (below ? 34 : -26)}px">{#if !p.there}<span class="pic" style={frame?.(p.t)}>{#if real}<img src={real} alt="" />{/if}</span>{/if}<b>{time(p.t)}</b>{#each there as x (x.r.label)}<small class:off={!x.on} style="--c:{colour(x.r)}"><i></i>{name(x.r)}{x.s >= 0 ? ` ${x.s}%` : ''}</small>{/each}</div>{/if}{/if}
{/snippet}
{#snippet key(r: Row)}<button class={{ is: upto == null && on(r, at), lit: lit?.label === r.label }} style="--c:{colour(r)}" aria-label="Play {name(r)} at {time(next(r, at))}" onclick={() => { settle(); seek(next(r, at)) }}><i></i><span>{name(r)}</span>{#if r.blocks.length > 1}<small>{r.blocks.length}×</small>{/if}</button>{/snippet}
{#snippet also()}<p class="talso">Also seen<small>It may be there at other times too</small></p>{/snippet}
{#snippet line()}{#if t && (every.length || upto != null)}
  <div class="tracks vline" class:live={upto != null} class:fresh style="--upto:{pct(upto ?? length)}%">
    <div class="tband">{#if film}<div class="tfilm" aria-hidden="true">{#each { length: film } as _, i (i)}{@const mid = ((i + 0.5) / film) * length}<span class="pic" class:later={upto != null && mid > upto} style={frame!(mid)}></span>{/each}</div>{/if}
    <div class="tmost">{#each parts as p (p.from)}<span class:is={at >= p.from && at < p.to} style="left:{pct(p.from)}%;width:{pct(p.to - p.from)}%;--c:{colour(every[p.row])}">{#if (wide * (p.to - p.from)) / length > 58}<b>{name(every[p.row])}</b>{/if}</span>{/each}{#if lit}<i class="tlit" style="left:{pct(lit.from)}%;width:{Math.max(1.2, pct(lit.to - lit.from))}%"></i>{/if}</div></div>
    <div class="tpad" class:held={held != null} bind:clientWidth={wide} role="slider" tabindex="0" aria-label="What is in the video" aria-valuemin="0" aria-valuemax={Math.round(length)} aria-valuenow={Math.round(at)} aria-valuetext={time(at) + (now ? `, ${name(now)}` : '')}
      onpointermove={e => { if (!other(e) && (held != null || e.pointerType === 'mouse')) look(e, true) }} onpointerdown={e => down(e, true)} onpointerup={up} onpointercancel={lost} onpointerleave={() => { if (held == null) leave() }} onkeydown={keys}>{@render pad(true)}</div>
  </div>
{/if}{/snippet}
{#snippet more()}{#if t && (every.length || upto != null)}
  <div class="tracks vmore" class:live={upto != null} class:lanes style="--upto:{pct(upto ?? length)}%">
    <div class="ahead">
      <p class="tnowis" style="--c:{colour(now)}">{#if upto != null}<b>{seen.length || 'Nothing'}</b> found so far{:else if now}{#key now.label}<i></i><b>{name(now)}</b>{/key}{:else}<span>{seen.length} found</span>{/if}</p>
      {#if upto == null}<button class="do slim" aria-haspopup="dialog" onclick={() => (choosing = true)}>Intro…</button>{/if}
      <button class="do slim" aria-expanded={lanes} onclick={spread}>{lanes ? 'Hide lanes' : 'All lanes'}<span class="tcaret" class:up={lanes}><Icon name="down" /></span></button>
    </div>
    {#if lanes}<div class="tgrid">
      <div class="trows">
        {#each shown as r (r.label)}
          <div class="tone" animate:flip={{ duration: 260 }}>{#if r === details[0]}{@render also()}{/if}
          <div class="arow" class:is={upto == null && on(r, at)} class:lit={lit?.label === r.label} style="--c:{colour(r)}">
            <button class="aname" aria-label="Play {name(r)} at {time(next(r, at))}" onclick={() => { settle(); seek(next(r, at)) }}><i></i><span>{name(r)}</span><small>{time(r.first ?? r.blocks[0][0])}</small></button>
            <div class="alane"><svg viewBox="0 0 {length} 100" preserveAspectRatio="none" aria-hidden="true">{#if r.scores.length}<path class="low" d={shape(r, t.spacing)} />{/if}{#each r.blocks as [a, b] (a)}<rect x={a} width={b - a} height="100" />{#if r.scores.length}<path d={shape(r, t.spacing, a, b)} />{/if}{/each}</svg>{#if lit?.label === r.label}<i class="tlit" style="left:{pct(lit.from)}%;width:{Math.max(1.2, pct(lit.to - lit.from))}%"></i>{/if}</div>
          </div></div>
        {/each}
      </div>
      <div class="tside"></div>
      <div class="ruler" aria-hidden="true">{#each marks(length, width) as m (m)}<span style="left:{pct(m)}%">{time(m)}</span>{/each}</div>
      <div class="tpad" class:held={held != null} bind:clientWidth={width} role="slider" tabindex="0" aria-label="Go through what is in the video" aria-valuemin="0" aria-valuemax={Math.round(length)} aria-valuenow={Math.round(at)} aria-valuetext={time(at) + (now ? `, ${name(now)}` : '')}
        onpointermove={e => { if (!other(e) && (held != null || e.pointerType === 'mouse')) look(e, false) }} onpointerdown={e => down(e, false)} onpointerup={up} onpointercancel={lost} onpointerleave={() => { if (held == null) leave() }} onkeydown={keys}>{@render pad(false)}</div>
    </div>{/if}
    {#if !lanes && seen.length}<div class="tkeys" role="group" aria-label="What is in it">{#each seen as r (r.label)}{@render key(r)}{/each}</div>{/if}
    {#if !lanes && details.length}{@render also()}<div class="tkeys" role="group" aria-label="Also seen">{#each details as r (r.label)}{@render key(r)}{/each}</div>{/if}
    {#if choosing}<Intro {scene} plugin={t.plugin ?? ''} {at} skip={t.skip ?? null} hand={t.by_hand} mine={t.rows.filter(r => r.skip_to).map(r => r.label)} changed={read} close={() => (choosing = false)} />{/if}
  </div>
{/if}{/snippet}
{@render children(line, more)}
<style>
  .ahead { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 36px; }
  .slim { flex: none; display: inline-flex; align-items: center; gap: 5px; min-height: 34px; padding-block: 0; font-size: 14px; } .ahead .tnowis { flex: 1; }
  .tcaret { display: grid; transition: transform .2s; } .tcaret.up { transform: rotate(180deg); } .tcaret :global(svg) { width: 15px; height: 15px; }
  .tnowis { display: flex; align-items: center; gap: 8px; min-width: 0; margin: 0; color: var(--dim); font-size: 14.5px; }
  .tnowis b { overflow: hidden; color: var(--ink); font-weight: 650; text-overflow: ellipsis; white-space: nowrap; animation: swap .25s ease-out; }
  .tnowis i { flex: none; width: 10px; height: 10px; border-radius: 50%; background: var(--c); box-shadow: 0 0 10px var(--c); }
  .vline { position: relative; margin-top: 8px; }
  .tgrid { position: relative; display: grid; align-items: center; margin-top: 4px; --names: clamp(112px, 24%, 190px); --gap: 12px; grid-template-columns: var(--names) minmax(0, 1fr); gap: 4px var(--gap); }
  .talso { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 10px; margin: 10px 0 2px; font-size: 14px; font-weight: 620; } .talso small { color: var(--dim); font-size: 12.5px; font-weight: 450; }
  .trows { grid-column: 1 / -1; display: grid; gap: 2px; } .arow { display: grid; grid-template-columns: var(--names) minmax(0, 1fr); gap: var(--gap); align-items: center; }
  .tside { overflow: hidden; color: var(--dim); font-size: 12.5px; white-space: nowrap; }
  /* The pictures and what there is most of are one band. */
  .tband { overflow: hidden; border-radius: calc(9px * var(--rs)); }
  .tfilm { display: flex; height: 40px; overflow: hidden; } .tfilm .pic { flex: 1; width: auto; height: 100%; min-width: 0; aspect-ratio: auto; border-radius: 0; transition: opacity .6s; } .tfilm .later { opacity: .22; }
  .tmost { position: relative; height: 22px; overflow: hidden; background: var(--up); }
  .tmost span { position: absolute; top: 0; bottom: 0; display: flex; align-items: center; overflow: hidden; border-right: 1px solid var(--bg2); background: color-mix(in srgb, var(--c) 72%, var(--bg)); transition: background .2s; }
  .tmost span.is { background: var(--c); }
  .tmost b { padding: 0 7px; overflow: hidden; color: #10141a; font-size: 12px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }
  .aname { display: flex; align-items: center; gap: 8px; min-width: 0; width: 100%; min-height: 24px; padding: 0; border: 0; background: none; color: inherit; font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
  .aname > i { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--c); transition: box-shadow .2s; }
  .aname > span { position: relative; flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .aname small { flex: none; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  .arow.is .aname > i { box-shadow: 0 0 0 3px color-mix(in srgb, var(--c) 30%, transparent), 0 0 10px var(--c); } .arow.is .aname > span { font-weight: 650; }
  .alane { position: relative; height: 16px; overflow: hidden; border-radius: calc(4px * var(--rs)); background: color-mix(in srgb, var(--up) 55%, transparent); transition: background .2s; }
  .arow.is .alane { background: color-mix(in srgb, var(--c) 16%, var(--up)); }
  .alane svg { display: block; width: 100%; height: 100%; clip-path: inset(0 calc(100% - var(--upto)) 0 0); }
  .tlit { position: absolute; top: 0; bottom: 0; border-radius: 4px; box-shadow: inset 0 0 0 2px var(--ink), 0 0 12px var(--c); }
  /* Icons everywhere else are drawn with lines; these are shapes. */
  path, rect { fill: var(--c); stroke: none; } rect { opacity: .42; } path.low { fill: var(--dim); opacity: .28; }
  .ruler { position: relative; height: 16px; color: var(--dim); font-size: 11.5px; font-variant-numeric: tabular-nums; } .ruler span { position: absolute; transform: translateX(-50%); }
  .tpad { position: absolute; top: 0; right: 0; bottom: 0; left: calc(var(--names) + var(--gap)); cursor: pointer; touch-action: pan-y; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  .vline .tpad { left: 0; } .vline :is(.tnow, .tcross, .tscan) { bottom: 0; }
  .tnow, .tcross { position: absolute; top: 0; bottom: 18px; left: -1px; width: 2px; border-radius: 1px; background: var(--ink); pointer-events: none; } .tnow { transition: transform .25s linear; } .tcross { background: var(--accent3); }
  .held .tnow { opacity: .35; }
  .tpeek { position: absolute; z-index: 5; display: grid; gap: 1px; width: 184px; padding: 5px 5px 7px; border-radius: calc(12px * var(--rs)); background: var(--glass); box-shadow: 0 10px 34px #000a, inset 0 0 0 1px var(--line); backdrop-filter: blur(14px); transform: translate(-50%, -100%); pointer-events: none; } .tpeek.below { transform: translate(-50%, 0); }
  .tpeek .pic { width: 100%; margin-bottom: 4px; border-radius: calc(8px * var(--rs)); } .tpeek b, .tpeek small { padding: 0 5px; font-variant-numeric: tabular-nums; }
  .tpeek small { display: flex; align-items: center; gap: 6px; overflow: hidden; font-size: 13px; white-space: nowrap; } .tpeek small.off { color: var(--dim); } .tpeek small i { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--c); }
  .tscan { position: absolute; top: 0; bottom: 18px; left: -1px; width: 2px; background: var(--accent2); box-shadow: 0 0 12px var(--accent2); pointer-events: none; }
  .tscan .pic { position: absolute; top: -4px; left: 0; width: 116px; border-radius: calc(8px * var(--rs)); box-shadow: 0 0 0 2px var(--accent2), 0 8px 24px #000a; }
  /* What the colours are. A tap goes to the next place it is at. */
  .tkeys { display: flex; gap: 6px; margin: 6px -4px 0; padding: 0 4px 4px; overflow-x: auto; scrollbar-width: none; }
  .tkeys button { flex: none; display: flex; align-items: center; gap: 7px; min-height: 30px; padding: 0 11px; border-radius: 99px; background: var(--up); font-size: 13.5px; font-weight: 550; white-space: nowrap; }
  .tkeys button:hover, .tkeys .lit { background: color-mix(in srgb, var(--c) 26%, var(--up)); } .tkeys .is { background: color-mix(in srgb, var(--c) 32%, var(--up)); }
  .tkeys i { width: 9px; height: 9px; border-radius: 50%; background: var(--c); } .tkeys .is i { box-shadow: 0 0 8px var(--c); } .tkeys small { color: var(--dim); font-size: 12px; }
  .tmost { clip-path: inset(0 calc(100% - var(--upto)) 0 0); }
  .live :is(.arow, .tkeys button) { animation: come .5s ease-out both; } .live .arow .aname > i { animation: ring 1.1s ease-out; }
  .fresh .tmost::after { content: ""; position: absolute; inset: 0; background: linear-gradient(100deg, transparent 35%, #fff9 50%, transparent 65%); animation: sheen 1.1s .2s ease-out both; }
  @keyframes come { from { opacity: 0; transform: translateY(-8px); } }
  @keyframes ring { from { box-shadow: 0 0 0 0 var(--c); } to { box-shadow: 0 0 0 14px transparent; } }
  @keyframes sheen { from { transform: translateX(-100%); } to { transform: translateX(100%); } }
  @keyframes swap { from { opacity: 0; transform: translateY(5px); } }
  @media (prefers-reduced-motion: reduce) { .tracks :global(*), .tracks :global(*)::after { animation: none !important; } .fresh .tmost::after { display: none; } }
  @media (pointer: coarse) { .aname { min-height: 34px; } .alane { height: 22px; } .tmost { height: 28px; } .tkeys button { min-height: 40px; } .slim { min-height: 42px; } }
  @media (max-width: 520px) {   .tgrid { --names: 104px; --gap: 8px; } .aname { font-size: 13.5px; gap: 6px; } .aname small { display: none; } }
  /* On a phone it stays with the video while the page scrolls, so it is as low as a finger allows. */
  @media (max-width: 760px) { .vline { margin: 0; background: var(--bg); } .vline .tband { border-radius: 0; } .vline .tfilm { height: 28px; } .vline .tmost { height: 20px; } }
</style>
